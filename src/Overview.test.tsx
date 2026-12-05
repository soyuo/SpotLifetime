import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { LanguageContext } from "./i18n";
import Overview from "./Overview";
import { defaultAppearance } from "./appearance";

const { invokeMock, isTauriMock } = vi.hoisted(() => ({ invokeMock: vi.fn(), isTauriMock: vi.fn(() => true) }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: invokeMock, isTauri: isTauriMock }));

afterEach(cleanup);

describe("overview chart alternatives", () => {
  it("exposes yearly and daily listening values in expandable tables and heatmap labels", async () => {
    const day = { period: "2026-01-02", plays: 2, listeningMs: 60_000 };
    invokeMock.mockImplementation((command: string) => {
      if (command === "get_listening_statistics") return Promise.resolve({ totalMs: 60_000, totalRecords: 2, validStreams: 2, uniqueTracks: 1, uniqueArtists: 1, uniqueAlbums: 1 });
      if (command === "get_overview_daily_activity") return Promise.resolve({ listeningDays: 1, days: [day] });
      if (command === "get_advanced_analytics") return Promise.resolve({ byHour: [], byWeekday: [] });
      if (["get_top_tracks", "get_top_artists", "get_top_albums", "get_history_page"].includes(command)) return Promise.resolve([]);
      if (command === "get_overview_data_status") return Promise.resolve({ firstListened: null, lastListened: null, confirmedRecords: 2, estimatedRecords: 0, lastImported: null, listeningDays: 1 });
      throw new Error(`Unexpected command: ${command}`);
    });
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(<QueryClientProvider client={client}><LanguageContext.Provider value={{ language: "en", changeLanguage: vi.fn() }}><Overview profileId="profile-1" preferences={defaultAppearance} /></LanguageContext.Provider></QueryClientProvider>);
    await screen.findByRole("heading", { name: "Listening Overview" });
    expect(screen.getAllByText("View chart data")).toHaveLength(2);
    expect(screen.getByRole("listitem", { name: "2026-01-02: 1 min" })).toBeTruthy();
    const yearDetails = screen.getAllByText("View chart data")[0].closest("details");
    yearDetails?.querySelector("summary")?.click();
    await waitFor(() => expect(yearDetails?.querySelector("tbody")?.textContent).toContain("2"));
    expect(yearDetails?.querySelector("tbody")?.textContent).toContain("2026");
  });
});
