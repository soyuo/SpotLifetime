import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import axe from "axe-core";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { LanguageContext } from "./i18n";
import { GlobalSearch, type GlobalSearchResult } from "./GlobalSearch";

const { invokeMock, isTauriMock } = vi.hoisted(() => ({ invokeMock: vi.fn(), isTauriMock: vi.fn(() => true) }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: invokeMock, isTauri: isTauriMock }));

function renderSearch(onSelect: (result: GlobalSearchResult, query: string) => void = vi.fn(), language: "en" | "ko" = "en") {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(<QueryClientProvider client={client}><LanguageContext.Provider value={{ language, changeLanguage: vi.fn() }}><GlobalSearch profileId="profile-a" onSelect={onSelect} /></LanguageContext.Provider></QueryClientProvider>);
}

describe("global search command palette", () => {
  beforeEach(() => {
    localStorage.clear();
    invokeMock.mockReset();
    isTauriMock.mockReturnValue(true);
    invokeMock.mockResolvedValue([]);
  });
  afterEach(cleanup);

  it("opens with Ctrl+K, queries each catalog within the active profile, and selects a track", async () => {
    const onSelect = vi.fn();
    invokeMock.mockImplementation((command: string, args: { kind?: string }) => {
      if (command !== "get_catalog_page") return Promise.resolve([]);
      if (args.kind === "tracks") return Promise.resolve([{ mediaId: 42, title: "Night Drive", artist: "Mira", album: "Afterglow", plays: 7 }]);
      return Promise.resolve([]);
    });
    renderSearch(onSelect);

    fireEvent.keyDown(window, { key: "k", ctrlKey: true });
    const input = screen.getByRole("combobox", { name: "Search everything" });
    await userEvent.type(input, "Night Drive");
    const result = await screen.findByRole("option");
    await userEvent.click(result);

    expect(onSelect).toHaveBeenCalledWith(expect.objectContaining({ type: "catalog", kind: "tracks", id: 42 }), "Night Drive");
    const requests = invokeMock.mock.calls.filter(([command]) => command === "get_catalog_page");
    expect(requests).toHaveLength(3);
    for (const [, args] of requests) expect(args).toMatchObject({ profileId: "profile-a", search: "Night Drive", limit: 5, offset: 0 });
  });

  it("has no automated axe violations while the search palette is open", async () => {
    renderSearch();
    fireEvent.keyDown(window, { key: "k", ctrlKey: true });
    await screen.findByRole("dialog", { name: "Global search" });
    const results = await axe.run(document.body, { rules: { "color-contrast": { enabled: false } } });
    expect(results.violations.map(violation => ({ id: violation.id, nodes: violation.nodes.map(node => node.html) }))).toEqual([]);
  });

  it("selects a page with Enter and keeps recent searches clearable", async () => {
    const onSelect = vi.fn();
    renderSearch(onSelect);
    fireEvent.keyDown(window, { key: "k", ctrlKey: true });
    await userEvent.type(screen.getByRole("combobox", { name: "Search everything" }), "Overview");
    await userEvent.keyboard("{Enter}");
    expect(onSelect).toHaveBeenCalledWith(expect.objectContaining({ type: "page", kind: "overview" }), "Overview");

    fireEvent.keyDown(window, { key: "k", ctrlKey: true });
    expect(await screen.findByText("Overview", { selector: ".global-search-recent span:last-child" })).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Clear" }));
    expect(localStorage.getItem("global-search-history:profile-a")).toBeNull();
  });

  it("moves the active option with arrows and announces an empty result", async () => {
    const onSelect = vi.fn();
    renderSearch(onSelect);
    fireEvent.keyDown(window, { key: "k", ctrlKey: true });
    await userEvent.type(screen.getByRole("combobox", { name: "Search everything" }), "listening");
    const options = await screen.findAllByRole("option");
    expect(options[0].getAttribute("aria-selected")).toBe("true");
    await userEvent.keyboard("{ArrowDown}");
    expect(options[1].getAttribute("aria-selected")).toBe("true");
    await userEvent.keyboard("{Enter}");
    expect(onSelect).toHaveBeenCalledWith(expect.objectContaining({ type: "page", kind: "history" }), "listening");

    fireEvent.keyDown(window, { key: "k", ctrlKey: true });
    await userEvent.type(screen.getByRole("combobox", { name: "Search everything" }), "no-such-result");
    const empty = await screen.findByText("No results found.");
    expect(empty.getAttribute("role")).toBe("status");
  });

  it("debounces catalog requests and restores focus after Escape", async () => {
    vi.useFakeTimers();
    try {
      renderSearch();
      const trigger = screen.getByRole("button", { name: "Search everything (Ctrl+K)" });
      trigger.focus();
      fireEvent.click(trigger);
      const input = screen.getByRole("combobox", { name: "Search everything" });
      fireEvent.change(input, { target: { value: "Mira" } });

      await act(async () => { await vi.advanceTimersByTimeAsync(179); });
      expect(invokeMock).not.toHaveBeenCalled();
      await act(async () => { await vi.advanceTimersByTimeAsync(1); });
      vi.useRealTimers();
      await waitFor(() => expect(invokeMock.mock.calls.filter(([command]) => command === "get_catalog_page")).toHaveLength(3));

      fireEvent.keyDown(input, { key: "Escape" });
      expect(screen.queryByRole("dialog", { name: "Global search" })).toBeNull();
      expect(document.activeElement).toBe(trigger);
    } finally {
      vi.useRealTimers();
    }
  });

  it("announces local search failures and shows Korean labels", async () => {
    invokeMock.mockRejectedValue(new Error("offline"));
    renderSearch(vi.fn(), "ko");
    fireEvent.keyDown(window, { key: "k", ctrlKey: true });
    await userEvent.type(screen.getByRole("combobox", { name: "모든 항목 검색" }), "Night Drive");
    await waitFor(() => expect(screen.getByRole("alert").textContent).toContain("로컬 라이브러리를 검색하지 못했습니다."));
  });
});
