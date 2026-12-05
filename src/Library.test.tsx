import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { LanguageContext, type AppLanguage } from "./i18n";
import Library from "./Library";

const { invokeMock, isTauriMock } = vi.hoisted(() => ({
  invokeMock: vi.fn(),
  isTauriMock: vi.fn(() => true),
}));

vi.mock("@tauri-apps/api/core", () => ({ invoke: invokeMock, isTauri: isTauriMock }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ save: vi.fn() }));

function renderLibrary(language: AppLanguage = "en") {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <LanguageContext.Provider value={{ language, changeLanguage: vi.fn() }}>
        <Library theme="dark" onThemeChange={vi.fn()} />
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
});
