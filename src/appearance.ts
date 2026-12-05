export const accentColors = ["green", "blue", "purple", "orange"] as const;
export type AccentColor = typeof accentColors[number];
export const dashboardCards = ["activity", "rankings", "heatmap", "highlights", "recent"] as const;
export type DashboardCard = typeof dashboardCards[number];
export type AppearancePreferences = {
  accent: AccentColor;
  scale: number;
  reducedMotion: boolean;
  density: "comfortable" | "compact";
  albumCovers: boolean;
  dashboard: DashboardCard[];
};
export const defaultAppearance: AppearancePreferences = {
  accent: "green", scale: 100, reducedMotion: false, density: "comfortable", albumCovers: true,
  dashboard: [...dashboardCards],
};

export function readAppearance(): AppearancePreferences {
  try {
    const value: unknown = JSON.parse(localStorage.getItem("appearance-options") ?? "null");
    if (typeof value !== "object" || value === null) return defaultAppearance;
    const record = value as Record<string, unknown>;
    const savedDashboard = Array.isArray(record.dashboard) ? record.dashboard.filter((card): card is DashboardCard => dashboardCards.some(known => known === card)) : [...dashboardCards];
    return {
      accent: typeof record.accent === "string" ? accentColors.find(color => color === record.accent) ?? defaultAppearance.accent : defaultAppearance.accent,
      scale: typeof record.scale === "number" && record.scale >= 80 && record.scale <= 125 ? record.scale : 100,
      reducedMotion: typeof record.reducedMotion === "boolean" ? record.reducedMotion : false,
      density: record.density === "compact" ? "compact" : "comfortable",
      albumCovers: typeof record.albumCovers === "boolean" ? record.albumCovers : true,
      dashboard: savedDashboard,
    };
  } catch { return defaultAppearance; }
}
