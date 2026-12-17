import { useCallback, useEffect, useLayoutEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { BrandLogo } from "./NavIcon";
import { translate, type AppLanguage } from "./i18n";
import { readAppearance } from "./appearance";
import { isAppearanceTheme, resolveTheme } from "./theme";
import dashboard from "./assets/tray/dashboard.svg";
import dot from "./assets/tray/dot.svg";
import importData from "./assets/tray/import.svg";
import pause from "./assets/tray/pause.svg";
import quit from "./assets/tray/quit.svg";
import settings from "./assets/tray/settings.svg";
import "./tray.css";

type Statistics = { totalMs: number };
type DailyActivity = { days: { period: string; listeningMs: number }[] };

function utcDay(date: Date) {
  return date.toISOString().slice(0, 10);
}

export function formatTrayDuration(ms: number, language: AppLanguage) {
  const minutes = Math.round(ms / 60_000);
  const hours = Math.floor(minutes / 60);
  const rest = minutes % 60;
  if (language === "ko") return hours > 0 ? `${hours}시간 ${rest}분` : `${rest}분`;
  return hours > 0 ? `${hours}h ${rest}m` : `${rest}m`;
}

function readSettings() {
  const savedTheme = localStorage.getItem("appearance");
  const theme = savedTheme && isAppearanceTheme(savedTheme) ? savedTheme : "dark";
  return {
    language: (localStorage.getItem("language") === "ko" ? "ko" : "en") as AppLanguage,
    theme: resolveTheme(theme, window.matchMedia("(prefers-color-scheme: light)").matches),
    accent: readAppearance().accent,
    tracking: localStorage.getItem("spotify-live-tracking") === "true",
    profileId: localStorage.getItem("active-profile-id") ?? "default",
  };
}

export default function TrayPanel() {
  const [settingsState, setSettingsState] = useState(readSettings);
  const [lifetimeMs, setLifetimeMs] = useState(0);
  const [todayMs, setTodayMs] = useState(0);
  const { language, theme, accent, tracking } = settingsState;
  const t = (text: string) => translate(language, text);

  useLayoutEffect(() => {
    const root = document.documentElement;
    root.classList.add("tray-root");
    root.dataset.theme = theme;
    root.dataset.accent = accent;
    root.style.colorScheme = theme;
  }, [theme, accent]);

  const refresh = useCallback(async () => {
    const next = readSettings();
    setSettingsState(next);
    const today = new Date();
    const tomorrow = new Date(today.getTime() + 86_400_000);
    try {
      const [statistics, activity] = await Promise.all([
        invoke<Statistics>("get_listening_statistics", { profileId: next.profileId, minimumValidMs: 30_000 }),
        invoke<DailyActivity>("get_overview_daily_activity", { profileId: next.profileId, startInclusive: `${utcDay(today)}T00:00:00Z`, endExclusive: `${utcDay(tomorrow)}T00:00:00Z` }),
      ]);
      setLifetimeMs(statistics.totalMs);
      setTodayMs(activity.days.reduce((sum, day) => sum + day.listeningMs, 0));
    } catch {
      setLifetimeMs(0);
      setTodayMs(0);
    }
  }, []);

  useEffect(() => {
    void refresh();
    const unlisten = getCurrentWebviewWindow().onFocusChanged(({ payload: focused }) => { if (focused) void refresh(); });
    return () => { void unlisten.then(stop => stop()); };
  }, [refresh]);

  const act = (id: string) => void invoke("tray_action", { id });
  const items = [
    { id: "open", label: t("Open Dashboard"), icon: dashboard },
    { id: "toggle", label: tracking ? t("Pause Tracking") : t("Start Tracking"), icon: pause },
    { id: "import", label: t("Import Data"), icon: importData },
    { id: "settings", label: t("Settings"), icon: settings },
  ];

  return (
    <main className="tray-panel" aria-label="SpotLifetime">
      <header className="tray-header">
        <BrandLogo />
        <strong>SpotLifetime</strong>
      </header>
      <div className="tray-stats">
        <div><span>{t("Lifetime listening")}</span><strong className="tray-accent">{language === "ko" ? `${Math.round(lifetimeMs / 60_000).toLocaleString("ko-KR")}분` : `${Math.round(lifetimeMs / 60_000).toLocaleString("en-US")} min`}</strong></div>
        <div><span>{t("Today")}</span><strong>{formatTrayDuration(todayMs, language)}</strong></div>
      </div>
      <p className="tray-live" data-active={tracking}>
        <span className="tray-dot" aria-hidden="true" style={{ maskImage: `url("${dot}")` }} />
        {tracking ? t("Live tracking active") : t("Live tracking paused")}
      </p>
      <div className="tray-group">
        {items.map(item => (
          <button type="button" key={item.id} onClick={() => act(item.id)}>
            <span className="tray-icon" aria-hidden="true" style={{ maskImage: `url("${item.icon}")` }} />
            {item.label}
          </button>
        ))}
      </div>
      <div className="tray-group">
        <button type="button" className="tray-quit" onClick={() => act("quit")}>
          <span className="tray-icon" aria-hidden="true" style={{ maskImage: `url("${quit}")` }} />
          {t("Quit SpotLifetime")}
        </button>
      </div>
    </main>
  );
}
