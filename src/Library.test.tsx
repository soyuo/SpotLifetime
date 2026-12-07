import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import axe from "axe-core";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { LanguageContext, type AppLanguage } from "./i18n";
import Library from "./Library";
import { defaultAppearance } from "./appearance";
import { PreferencesContext } from "./preferences";
import { SpotifyContext } from "./spotify";

const { invokeMock, isTauriMock } = vi.hoisted(() => ({
  invokeMock: vi.fn(),
  isTauriMock: vi.fn(() => true),
}));

vi.mock("@tauri-apps/api/core", () => ({ invoke: invokeMock, isTauri: isTauriMock }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ save: vi.fn(), open: vi.fn() }));
vi.mock("@tauri-apps/api/app", () => ({ getVersion: () => Promise.resolve("9.9.9") }));
vi.mock("./UpdaterSettings", () => ({ UpdaterSettings: () => null }));

function renderLibrary(language: AppLanguage = "en", playback: { trackerState?: string; nowPlaying?: string } = {}, setPreference = vi.fn()) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <LanguageContext.Provider value={{ language, changeLanguage: vi.fn() }}>
        <PreferencesContext.Provider value={{ timeFormat: "24h", listeningUnit: "minutes", setPreference }}>
          <Library {...playback} theme="dark" appearanceOptions={defaultAppearance} onAppearanceChange={vi.fn()} onThemeChange={vi.fn()} />
        </PreferencesContext.Provider>
      </LanguageContext.Provider>
    </QueryClientProvider>,
  );
}

describe("library workflows", () => {
  beforeEach(() => {
    localStorage.clear();
    invokeMock.mockReset();
    isTauriMock.mockReturnValue(true);
  });
  afterEach(cleanup);

  it("shows the current Spotify playback state in the status bar", () => {
    invokeMock.mockResolvedValue([]);
    renderLibrary("en", { trackerState: "PLAYING", nowPlaying: "Song — Artist" });
    expect(screen.getByText("Song — Artist")).toBeTruthy();
    expect(screen.getByText("Playing")).toBeTruthy();
  });

  it("has no automated axe violations on the Overview screen", async () => {
    invokeMock.mockImplementation((command: string) => {
      if (command === "get_profile_integrity_summary") return Promise.resolve({ confirmedRecords: 0, estimatedRecords: 0, reconciledRecords: 0, conflictedRecords: 0, suspectedDuplicateRecords: 0, missingTitleRecords: 0, unknownMediaRecords: 0, firstListened: null, lastListened: null, databaseSizeBytes: 0, integrityResult: "ok", lastIntegrityCheck: null });
      if (command === "get_automatic_backup_status") return Promise.resolve({ enabled: false, cadence: "daily", directory: "", lastSuccessAt: null, nextRunAt: null, lastError: null, activeJobId: null });
      if (command === "get_desktop_settings") return Promise.resolve({ closeToTray: false, launchOnStartup: false });
      if (command === "get_listening_statistics") return Promise.resolve({ totalMs: 0, totalRecords: 0, validStreams: 0, uniqueTracks: 0, uniqueArtists: 0, uniqueAlbums: 0 });
      if (command === "get_overview_daily_activity") return Promise.resolve({ listeningDays: 0, days: [] });
      if (command === "get_advanced_analytics") return Promise.resolve({ byHour: [], byWeekday: [] });
      if (command === "get_overview_data_status") return Promise.resolve({ firstListened: null, lastListened: null, confirmedRecords: 0, estimatedRecords: 0, lastImported: null, listeningDays: 0 });
      return Promise.resolve([]);
    });
    renderLibrary();
    await screen.findByText("TOTAL LISTENING TIME");
    const results = await axe.run(document.body, { rules: { "color-contrast": { enabled: false } } });
    expect(results.violations.map(violation => ({ id: violation.id, html: violation.nodes.map(node => node.html), summary: violation.nodes.map(node => node.failureSummary) }))).toEqual([]);
  });

  it("has no automated axe violations on the History screen", async () => {
    invokeMock.mockResolvedValue([]);
    renderLibrary();
    await userEvent.setup().click(screen.getByRole("button", { name: /History/ }));
    await screen.findByText("No history yet");
    const results = await axe.run(document.body, { rules: { "color-contrast": { enabled: false } } });
    expect(results.violations.map(violation => ({ id: violation.id, nodes: violation.nodes.map(node => node.html) }))).toEqual([]);
  });

  it("navigates to history and applies search and status filters to the local query", async () => {
    const user = userEvent.setup();
    invokeMock.mockResolvedValue([]);
    renderLibrary();

    await user.click(screen.getByRole("button", { name: /History/ }));
    const search = screen.getByRole("textbox", { name: /Search History/ });
    await user.type(search, "Night Drive");
    await user.selectOptions(screen.getByRole("combobox", { name: "Filter by status" }), "CONFIRMED");

    await waitFor(() => {
      const historyCalls = invokeMock.mock.calls.filter(([command]) => command === "get_history_page");
      expect(historyCalls[historyCalls.length - 1]?.[1]).toMatchObject({ search: "Night Drive", status: "CONFIRMED", profileId: "default" });
    });
  });

  it("announces an empty history result", async () => {
    invokeMock.mockResolvedValue([]);
    renderLibrary();
    await userEvent.setup().click(screen.getByRole("button", { name: /History/ }));
    await waitFor(() => expect(screen.getByText("No history yet")).toBeTruthy());
  });

  it("passes the selected catalog sort to the local query", async () => {
    const user = userEvent.setup();
    invokeMock.mockResolvedValue([]);
    renderLibrary();

    await user.click(screen.getByRole("button", { name: /^Tracks$/ }));
    await user.selectOptions(screen.getByRole("combobox", { name: "Sort library" }), "plays");

    await waitFor(() => {
      const catalogCalls = invokeMock.mock.calls.filter(([command]) => command === "get_catalog_page");
      expect(catalogCalls[catalogCalls.length - 1]?.[1]).toMatchObject({ kind: "tracks", orderBy: "plays", profileId: "default" });
    });
  });

  it("shows the album type on album cards", async () => {
    invokeMock.mockImplementation((command: string, args?: { kind?: string }) =>
      Promise.resolve(command === "get_catalog_page" && args?.kind === "albums" ? [{ mediaId: 1, title: "Album One", plays: 3, listeningMs: 600000, albumType: "single" }] : []));
    renderLibrary();
    await userEvent.setup().click(screen.getByRole("button", { name: /^Albums$/ }));
    expect(await screen.findByText("Single")).toBeTruthy();
  });

  it("shows the album cover image on album cards", async () => {
    invokeMock.mockImplementation((command: string, args?: { kind?: string }) =>
      Promise.resolve(command === "get_catalog_page" && args?.kind === "albums" ? [{ mediaId: 1, title: "Album One", plays: 3, listeningMs: 600000, imageUrl: "https://i.scdn.co/image/a" }] : []));
    const { container } = renderLibrary();
    await userEvent.setup().click(screen.getByRole("button", { name: /^Albums$/ }));
    await screen.findByText("Album One");
    expect(container.querySelector(".media-cover img")?.getAttribute("src")).toBe("https://i.scdn.co/image/a");
  });

  it("shows the artist image on artist cards", async () => {
    invokeMock.mockImplementation((command: string, args?: { kind?: string }) =>
      Promise.resolve(command === "get_catalog_page" && args?.kind === "artists" ? [{ mediaId: 1, title: "Artist One", plays: 3, listeningMs: 600000, imageUrl: "https://i.scdn.co/image/a" }] : []));
    const { container } = renderLibrary();
    await userEvent.setup().click(screen.getByRole("button", { name: /^Artists$/ }));
    await screen.findByText("Artist One");
    expect(container.querySelector(".media-cover img")?.getAttribute("src")).toBe("https://i.scdn.co/image/a");
  });

  it("opens the history export dialog from a global search action", async () => {
    const user = userEvent.setup();
    invokeMock.mockImplementation((command: string) => {
      if (command === "get_profile_integrity_summary") return Promise.resolve({ confirmedRecords: 0, estimatedRecords: 0, reconciledRecords: 0, conflictedRecords: 0, suspectedDuplicateRecords: 0, missingTitleRecords: 0, unknownMediaRecords: 0, firstListened: null, lastListened: null, databaseSizeBytes: 0, integrityResult: "ok", lastIntegrityCheck: null });
      if (command === "get_automatic_backup_status") return Promise.resolve({ enabled: false, cadence: "daily", directory: "", lastSuccessAt: null, nextRunAt: null, lastError: null, activeJobId: null });
      if (command === "get_desktop_settings") return Promise.resolve({ closeToTray: false, launchOnStartup: false });
      if (command === "list_local_profiles" || command === "list_profile_imports" || command === "get_reconciliation_review" || command === "get_suspected_duplicate_clusters") return Promise.resolve([]);
      return Promise.resolve([]);
    });
    renderLibrary();
    fireEvent.keyDown(window, { key: "k", ctrlKey: true });
    await user.type(screen.getByRole("combobox", { name: "Search everything" }), "Export listening history");
    await user.click(await screen.findByText("Configure history export"));
    expect(await screen.findByRole("dialog", { name: "Configure history export" })).toBeTruthy();
    const results = await axe.run(document.body, { rules: { "color-contrast": { enabled: false } } });
    expect(results.violations.map(violation => ({ id: violation.id, nodes: violation.nodes.map(node => node.html) }))).toEqual([]);
  });

  it("has no automated axe violations in the reconciliation preview", async () => {
    const user = userEvent.setup();
    invokeMock.mockImplementation((command: string) => {
      if (command === "get_profile_integrity_summary") return Promise.resolve({ confirmedRecords: 2, estimatedRecords: 1, reconciledRecords: 0, conflictedRecords: 0, suspectedDuplicateRecords: 0, missingTitleRecords: 0, unknownMediaRecords: 0, firstListened: null, lastListened: null, databaseSizeBytes: 0, integrityResult: "ok", lastIntegrityCheck: null });
      if (command === "get_automatic_backup_status") return Promise.resolve({ enabled: false, cadence: "daily", directory: "", lastSuccessAt: null, nextRunAt: null, lastError: null, activeJobId: null });
      if (command === "get_desktop_settings") return Promise.resolve({ closeToTray: false, launchOnStartup: false });
      if (command === "get_reconciliation_review") return Promise.resolve([{ outcome: "POSSIBLE_MATCH", officialStreamId: 12, estimatedStreamId: 24, officialTitle: "Night Drive", estimatedTitle: "Night Drive", officialEndedAt: "2026-01-01T12:00:00Z", estimatedEndedAt: "2026-01-01T12:00:00Z", officialDurationMs: 180000, estimatedDurationMs: 180000, officialSource: "import", estimatedSource: "tracker" }]);
      if (command === "preview_reconciliation") return Promise.resolve({ profileId: "default", officialStreamId: 12, estimatedStreamId: 24, outcome: "POSSIBLE_MATCH", confirmedBefore: 2, estimatedBefore: 1, reconciledBefore: 0, confirmedAfter: 3, estimatedAfter: 0, reconciledAfter: 1 });
      if (command === "list_local_profiles" || command === "list_profile_imports" || command === "get_suspected_duplicate_clusters") return Promise.resolve([]);
      return Promise.resolve([]);
    });
    renderLibrary();
    await user.click(screen.getByRole("button", { name: "Data Management" }));
    await user.click(await screen.findByRole("button", { name: "Preview reconciliation" }));
    const dialog = await screen.findByRole("dialog", { name: "Confirm reconciliation" });
    const results = await axe.run(dialog, { rules: { "color-contrast": { enabled: false } } });
    expect(results.violations.map(violation => ({ id: violation.id, nodes: violation.nodes.map(node => node.html) }))).toEqual([]);
  });

  it("opens the selected settings section from global search", async () => {
    const user = userEvent.setup();
    invokeMock.mockImplementation((command: string) => {
      if (command === "get_profile_integrity_summary") return Promise.resolve({ confirmedRecords: 0, estimatedRecords: 0, reconciledRecords: 0, conflictedRecords: 0, suspectedDuplicateRecords: 0, missingTitleRecords: 0, unknownMediaRecords: 0, firstListened: null, lastListened: null, databaseSizeBytes: 0, integrityResult: "ok", lastIntegrityCheck: null });
      if (command === "get_automatic_backup_status") return Promise.resolve({ enabled: false, cadence: "daily", directory: "", lastSuccessAt: null, nextRunAt: null, lastError: null, activeJobId: null });
      if (command === "get_desktop_settings") return Promise.resolve({ closeToTray: false, launchOnStartup: false });
      if (command === "list_local_profiles" || command === "list_profile_imports" || command === "get_reconciliation_review" || command === "get_suspected_duplicate_clusters") return Promise.resolve([]);
      return Promise.resolve([]);
    });
    renderLibrary();
    fireEvent.keyDown(window, { key: "k", ctrlKey: true });
    await user.type(screen.getByRole("combobox", { name: "Search everything" }), "Appearance");
    await user.click(await screen.findByRole("option"));
    expect(await screen.findByRole("heading", { name: "Appearance", level: 2 })).toBeTruthy();
    expect(document.querySelector('[data-settings-section="appearance"]')).toBeTruthy();
  });

  it("saves time format and listening unit from the Statistics settings", async () => {
    const user = userEvent.setup();
    isTauriMock.mockReturnValue(true);
    invokeMock.mockImplementation((command: string) => Promise.resolve(command === "get_desktop_settings" ? { closeToTray: false, launchOnStartup: false } : []));
    const setPreference = vi.fn();
    renderLibrary("en", {}, setPreference);
    fireEvent.keyDown(window, { key: "k", ctrlKey: true });
    await user.type(screen.getByRole("combobox", { name: "Search everything" }), "Appearance");
    await user.click(await screen.findByRole("option"));
    await user.click(await screen.findByRole("button", { name: "Statistics" }));
    await user.click(screen.getByRole("button", { name: "12h" }));
    await user.click(screen.getByRole("button", { name: "days" }));
    expect(setPreference).toHaveBeenCalledWith("time-format", "12h");
    expect(setPreference).toHaveBeenCalledWith("listening-unit", "days");
  });

  it("manages the Spotify connection from Settings", async () => {
    const user = userEvent.setup();
    isTauriMock.mockReturnValue(true);
    invokeMock.mockImplementation((command: string) => Promise.resolve(command === "get_desktop_settings" ? { closeToTray: false, launchOnStartup: false } : []));
    const spotify = { clientId: "abc", setClientId: vi.fn(), trackingEnabled: false, setTrackingEnabled: vi.fn(), busy: false, message: "", connect: vi.fn(), disconnect: vi.fn(), request: vi.fn() };
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(<QueryClientProvider client={client}><LanguageContext.Provider value={{ language: "en", changeLanguage: vi.fn() }}><SpotifyContext.Provider value={spotify}><Library theme="dark" appearanceOptions={defaultAppearance} onAppearanceChange={vi.fn()} onThemeChange={vi.fn()} /></SpotifyContext.Provider></LanguageContext.Provider></QueryClientProvider>);
    fireEvent.keyDown(window, { key: "k", ctrlKey: true });
    await user.type(screen.getByRole("combobox", { name: "Search everything" }), "Appearance");
    await user.click(await screen.findByRole("option"));
    await user.click(await screen.findByRole("button", { name: "Spotify Connection" }));
    expect((screen.getByLabelText("Spotify app client ID") as HTMLInputElement).value).toBe("abc");
    await user.click(screen.getByRole("checkbox"));
    await user.click(within(document.querySelector('[data-settings-section="spotify"]') as HTMLElement).getByRole("button", { name: "Connect Spotify" }));
    expect(spotify.setTrackingEnabled).toHaveBeenCalledWith(true);
    expect(spotify.connect).toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "Request" }));
    expect(spotify.request).toHaveBeenCalled();
  });

  it("shows the database location and app version in Settings", async () => {
    const user = userEvent.setup();
    isTauriMock.mockReturnValue(true);
    invokeMock.mockImplementation((command: string) => Promise.resolve(command === "get_desktop_settings" ? { closeToTray: false, launchOnStartup: false } : command === "get_database_location" ? "C:\data\spotlifetime.sqlite" : []));
    renderLibrary();
    fireEvent.keyDown(window, { key: "k", ctrlKey: true });
    await user.type(screen.getByRole("combobox", { name: "Search everything" }), "Appearance");
    await user.click(await screen.findByRole("option"));
    await user.click(await screen.findByRole("button", { name: "Privacy & Storage" }));
    expect(await screen.findByText("C:\data\spotlifetime.sqlite")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "About" }));
    expect(await screen.findByText("Version 9.9.9")).toBeTruthy();
  });

  it.each([
    ["en", "Close"],
    ["ko", "닫기"],
  ] as const)("traps catalog detail focus and restores it on Escape in %s", async (language, closeLabel) => {
    const user = userEvent.setup();
    invokeMock.mockResolvedValue([{ mediaId: 1, title: "Fixture Track", artist: "Fixture Artist", album: "Fixture Album", plays: 1, listeningMs: 60_000 }]);
    const view = renderLibrary(language);

    await user.click(screen.getByRole("button", { name: language === "ko" ? "트랙" : /^Tracks$/ }));
    const opener = await screen.findByRole("button", { name: "Fixture Track" });
    await user.click(opener);

    expect(screen.getByRole("dialog", { name: "Fixture Track" })).toBeTruthy();
    const close = screen.getByRole("button", { name: closeLabel });
    expect(document.activeElement).toBe(close);
    const results = await axe.run(document.body, { rules: { "color-contrast": { enabled: false } } });
    expect(results.violations.map(violation => ({ id: violation.id, nodes: violation.nodes.map(node => node.html) }))).toEqual([]);
    fireEvent.keyDown(close, { key: "Escape" });
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(document.activeElement).toBe(opener);
    view.unmount();
  });

  it("shows a local query failure instead of a blank page", async () => {
    invokeMock.mockRejectedValue(new Error("fixture database failure"));
    renderLibrary();
    fireEvent.click(screen.getByRole("button", { name: /History/ }));
    await waitFor(() => expect(screen.getByText(/fixture database failure/)).toBeTruthy());
  });

  it("marks the current page in the main navigation", () => {
    renderLibrary();
    const main = screen.getByRole("navigation", { name: "Main" });
    fireEvent.click(within(main).getByRole("button", { name: /History/ }));
    expect(within(main).getByRole("button", { name: /History/ }).getAttribute("aria-current")).toBe("page");
    expect(within(main).getByRole("button", { name: /Overview/ }).getAttribute("aria-current")).toBeNull();
  });
});
