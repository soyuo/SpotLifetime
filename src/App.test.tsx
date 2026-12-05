import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import App from "./App";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(), isTauri: () => false }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));

describe("onboarding appearance", () => {
  beforeEach(() => {
    localStorage.clear();
    Object.defineProperty(window, "matchMedia", {
      configurable: true,
      value: vi.fn().mockReturnValue({ matches: false, addEventListener: vi.fn(), removeEventListener: vi.fn() }),
    });
  });
  afterEach(cleanup);

  it("starts at welcome, opens appearance, and persists the selected light theme", () => {
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: "Get Started" }));

    const lightTheme = screen.getByRole("button", { name: /Light/ });
    fireEvent.click(lightTheme);

    expect(lightTheme.getAttribute("aria-pressed")).toBe("true");
    expect(localStorage.getItem("appearance")).toBe("light");
    expect(document.documentElement.dataset.theme).toBe("light");
  });
});
