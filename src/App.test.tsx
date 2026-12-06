import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import axe from "axe-core";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import App from "./App";

const { invokeMock, openMock } = vi.hoisted(() => ({ invokeMock: vi.fn(), openMock: vi.fn() }));
const auditDom = () => axe.run(document.body, { rules: { "color-contrast": { enabled: false } } });
vi.mock("@tauri-apps/api/core", () => ({ invoke: invokeMock, isTauri: () => true }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(() => Promise.resolve(() => {})) }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: openMock }));

describe("onboarding appearance", () => {
  beforeEach(() => {
    localStorage.clear();
    invokeMock.mockReset();
    invokeMock.mockImplementation((command: string) => {
      if (command === "get_app_settings") return Promise.resolve({ theme: "dark", timeFormat: "24h", listeningUnit: "hours", language: "en", spotifyClientId: "", spotifyLiveTracking: false });
      if (command === "import_history_file") return Promise.resolve({ total: 2, inserted: 2, errors: 0, skipped: false });
      if (command === "get_profile_integrity_summary") return Promise.resolve({ confirmedRecords: 2, estimatedRecords: 0, reconciledRecords: 0, conflictedRecords: 0, suspectedDuplicateRecords: 0, missingTitleRecords: 0, unknownMediaRecords: 0, firstListened: null, lastListened: null, databaseSizeBytes: 0, integrityResult: "ok", lastIntegrityCheck: null });
      if (command === "get_automatic_backup_status") return Promise.resolve({ enabled: false, cadence: "daily", directory: "", lastSuccessAt: null, nextRunAt: null, lastError: null, activeJobId: null });
      if (command === "get_desktop_settings") return Promise.resolve({ closeToTray: false, launchOnStartup: false });
      if (command === "list_local_profiles") return Promise.resolve([{ id: "default", name: "My listening history" }]);
      if (command === "get_listening_statistics") return Promise.resolve({ totalMs: 3_600_000, totalRecords: 2, validStreams: 2, uniqueTracks: 1, uniqueArtists: 1, uniqueAlbums: 1 });
      if (command === "get_overview_daily_activity") return Promise.resolve({ listeningDays: 1, days: [] });
      if (command === "get_advanced_analytics") return Promise.resolve({ byHour: [], byWeekday: [] });
      if (command === "get_overview_data_status") return Promise.resolve({ firstListened: null, lastListened: null, confirmedRecords: 2, estimatedRecords: 0, lastImported: null, listeningDays: 1 });
      return Promise.resolve([]);
    });
    openMock.mockReset().mockResolvedValue("synthetic-history.json");
    Object.defineProperty(window, "matchMedia", {
      configurable: true,
      value: vi.fn().mockReturnValue({ matches: false, addEventListener: vi.fn(), removeEventListener: vi.fn() }),
    });
  });
  afterEach(cleanup);

  it("starts at welcome, opens appearance, and persists the selected light theme by keyboard", async () => {
    const user = userEvent.setup();
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: "Get Started" }));

    const lightTheme = screen.getByRole("button", { name: /Light/ });
    lightTheme.focus();
    await user.keyboard(" ");

    expect(lightTheme.getAttribute("aria-pressed")).toBe("true");
    expect(localStorage.getItem("appearance")).toBe("light");
    expect(document.documentElement.dataset.theme).toBe("light");
    expect(invokeMock).toHaveBeenCalledWith("set_app_setting", { key: "theme", value: "light" });
  });

  it("shows the current language and changes it only after an option is selected", async () => {
    const user = userEvent.setup();
    render(<App />);

    const language = await screen.findByRole("combobox", { name: "Language" });
    if (!(language instanceof HTMLSelectElement)) throw new Error("Language control must be a select element");
    expect(language.value).toBe("en");
    await user.click(language);
    expect(language.value).toBe("en");
    await user.selectOptions(language, "ko");

    expect(language.value).toBe("ko");
    expect(localStorage.getItem("language")).toBe("ko");
    expect(invokeMock).toHaveBeenCalledWith("set_app_setting", { key: "language", value: "ko" });
  });

  it("has no automated axe violations on the welcome screen", async () => {
    render(<App />);
    const results = await auditDom();
    expect(results.violations.map(violation => ({ id: violation.id, html: violation.nodes.map(node => node.html), summary: violation.nodes.map(node => node.failureSummary) }))).toEqual([]);
  });

  it("completes first-run import and reaches the library and settings", async () => {
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(<QueryClientProvider client={client}><App /></QueryClientProvider>);
    fireEvent.click(screen.getByRole("button", { name: "Get Started" }));
    fireEvent.click(screen.getByRole("button", { name: "Continue" }));
    fireEvent.click(screen.getByRole("button", { name: "Choose history file" }));

    expect(await screen.findByText("2 records saved · 0 invalid rows skipped")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Continue" }));
    fireEvent.click(screen.getByRole("button", { name: "Skip for now" }));
    fireEvent.click(screen.getByRole("button", { name: "Open SpotLifetime" }));

    expect(await screen.findByText("TOTAL LISTENING TIME")).toBeTruthy();
    fireEvent.click(await screen.findByRole("button", { name: /History/ }));
    expect(await screen.findByRole("heading", { name: "Listening History" })).toBeTruthy();
    fireEvent.click(await screen.findByRole("button", { name: /Data Management/ }));
    expect(await screen.findByRole("heading", { name: "Profiles & privacy" })).toBeTruthy();
    const settingsAudit = await auditDom();
    expect(settingsAudit.violations.map(violation => ({ id: violation.id, html: violation.nodes.map(node => node.html), summary: violation.nodes.map(node => node.failureSummary) }))).toEqual([]);
    expect(invokeMock).toHaveBeenCalledWith("import_history_file", expect.objectContaining({ profileId: "default", path: "synthetic-history.json" }));
  });
});
