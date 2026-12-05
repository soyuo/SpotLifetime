export const appearanceThemes = ["dark", "light", "system"] as const;
export type AppearanceTheme = typeof appearanceThemes[number];
export type ResolvedTheme = Exclude<AppearanceTheme, "system">;

export function isAppearanceTheme(value: string): value is AppearanceTheme {
  return appearanceThemes.some(theme => theme === value);
}

export function resolveTheme(theme: AppearanceTheme, prefersLight: boolean): ResolvedTheme {
  return theme === "system" ? (prefersLight ? "light" : "dark") : theme;
}
