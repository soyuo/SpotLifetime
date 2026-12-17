import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import TrayPanel from "./Tray";

const { invokeMock } = vi.hoisted(() => ({ invokeMock: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: invokeMock, isTauri: () => true }));
vi.mock("@tauri-apps/api/webviewWindow", () => ({ getCurrentWebviewWindow: () => ({ onFocusChanged: () => Promise.resolve(() => undefined) }) }));

beforeEach(() => {
  Object.defineProperty(window, "matchMedia", { configurable: true, value: vi.fn().mockReturnValue({ matches: false, addEventListener: vi.fn(), removeEventListener: vi.fn() }) });
});

afterEach(() => { cleanup(); localStorage.clear(); invokeMock.mockReset(); });

describe("tray panel", () => {
  it("shows lifetime and today totals and sends menu actions to the tray command", async () => {
    localStorage.setItem("spotify-live-tracking", "true");
    invokeMock.mockImplementation((command: string) => {
      if (command === "get_listening_statistics") return Promise.resolve({ totalMs: 284_392 * 60_000 });
      if (command === "get_overview_daily_activity") return Promise.resolve({ days: [{ period: "2026-12-17", listeningMs: 134 * 60_000 }] });
      return Promise.resolve();
    });
    render(<TrayPanel />);
    expect(await screen.findByText("284,392 min")).toBeTruthy();
    await waitFor(() => expect(screen.getByText("2h 14m")).toBeTruthy());
    expect(screen.getByText("Live tracking active")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Pause Tracking" }));
    expect(invokeMock).toHaveBeenCalledWith("tray_action", { id: "toggle" });
    fireEvent.click(screen.getByRole("button", { name: "Quit SpotLifetime" }));
    expect(invokeMock).toHaveBeenCalledWith("tray_action", { id: "quit" });
  });

  it("offers to start tracking while paused", async () => {
    invokeMock.mockResolvedValue({ totalMs: 0, days: [] });
    render(<TrayPanel />);
    expect(await screen.findByRole("button", { name: "Start Tracking" })).toBeTruthy();
    expect(screen.getByText("Live tracking paused")).toBeTruthy();
  });
});
