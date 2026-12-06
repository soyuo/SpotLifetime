import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import axe from "axe-core";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { LanguageContext } from "./i18n";
import { useState } from "react";
import Analytics, { type View } from "./Analytics";

const { invokeMock, isTauriMock } = vi.hoisted(() => ({ invokeMock: vi.fn(), isTauriMock: vi.fn(() => true) }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: invokeMock, isTauri: isTauriMock }));

function AnalyticsHost({ profileId }: { profileId: string }) {
  const [view, setView] = useState<View>("Listening Time");
  return <Analytics profileId={profileId} view={view} onViewChange={setView} />;
}

afterEach(() => { cleanup(); vi.clearAllMocks(); });

describe("analytics accessibility", () => {
  it("has no automated axe violations with populated local analytics", async () => {
    invokeMock.mockImplementation(async (command: string) => {
      if (command === "get_advanced_analytics") return {
        totalMs: 3_600_000, averageDailyMs: 120_000, previousPeriodMs: 0, skipRatePercent: 0,
        byHour: [], byWeekday: [], byPlatform: [], byWeekdayHour: [], trackRankTrends: [],
      };
      if (command === "get_overview_daily_activity") return { listeningDays: 1, days: [{ period: `${new Date().getUTCFullYear()}-01-01`, plays: 1, listeningMs: 60_000 }] };
      if (command === "get_top_tracks") return [{ title: "Night Drive", plays: 1, listeningMs: 60_000 }];
      throw new Error(`Unexpected command: ${command}`);
    });
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(<QueryClientProvider client={client}><LanguageContext.Provider value={{ language: "en", changeLanguage: vi.fn() }}><AnalyticsHost profileId="profile-a" /></LanguageContext.Provider></QueryClientProvider>);
    await screen.findByText("Listening Analytics");
    await waitFor(() => expect(screen.queryByText("Loading analytics…")).toBeNull());
    const tabs = screen.getAllByRole("tab");
    for (const tab of tabs) {
      await userEvent.click(tab);
      const results = await axe.run(document.body, { rules: { "color-contrast": { enabled: false } } });
      expect(results.violations.map(violation => ({ id: violation.id, nodes: violation.nodes.map(node => node.html) })), `Axe violations in ${tab.textContent}`).toEqual([]);
    }
  });
});
