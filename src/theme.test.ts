import { describe, expect, it } from "vitest";
import { isAppearanceTheme, resolveTheme } from "./theme";

describe("appearance preference", () => {
  it("accepts only the supported persisted values", () => {
    expect(isAppearanceTheme("dark")).toBe(true);
    expect(isAppearanceTheme("light")).toBe(true);
    expect(isAppearanceTheme("system")).toBe(true);
    expect(isAppearanceTheme("sepia")).toBe(false);
  });

  it("resolves system preference while preserving explicit choices", () => {
    expect(resolveTheme("system", true)).toBe("light");
    expect(resolveTheme("system", false)).toBe("dark");
    expect(resolveTheme("dark", true)).toBe("dark");
    expect(resolveTheme("light", false)).toBe("light");
  });
});
