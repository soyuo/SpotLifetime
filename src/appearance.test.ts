import { beforeEach, describe, expect, it } from "vitest";
import { defaultAppearance, readAppearance } from "./appearance";

describe("appearance preferences", () => {
  beforeEach(() => localStorage.clear());

  it("restores a valid saved configuration", () => {
    const saved = { ...defaultAppearance, accent: "purple", scale: 115, density: "compact", albumCovers: false, dashboard: ["recent", "activity"] };
    localStorage.setItem("appearance-options", JSON.stringify(saved));
    expect(readAppearance()).toEqual(saved);
  });

  it("falls back to defaults for malformed values", () => {
    localStorage.setItem("appearance-options", "not-json");
    expect(readAppearance()).toEqual(defaultAppearance);
  });
});
