import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { useI18n } from "./i18n";
import { NavIcon } from "./NavIcon";
import { usePreferences } from "./preferences";
import type { AppearancePreferences } from "./appearance";
import "./overview.css";

type Statistics = {
  totalMs: number;
  totalRecords: number;
  validStreams: number;
  uniqueTracks: number;
  uniqueArtists: number;
  uniqueAlbums: number;
};
type PeriodTotal = { period: string; plays: number; listeningMs: number };
type RankedMedia = { mediaId: number; title: string; plays: number; listeningMs: number; imageUrl?: string | null };
type Analytics = {
  byHour: { label: string; plays: number; listeningMs: number }[];
  byWeekday: { label: string; plays: number; listeningMs: number }[];
};
type HistoryEntry = {
  streamId: number;
  endedAt: string;
  title: string;
  artist: string | null;
  msPlayed: number;
  imageUrl: string | null;
};
type DataStatus = {
  firstListened: string | null;
  lastListened: string | null;
  confirmedRecords: number;
  estimatedRecords: number;
  lastImported: string | null;
  listeningDays: number;
};
type DailyActivity = { listeningDays: number; days: PeriodTotal[] };

type OverviewData = {
  statistics: Statistics;
  years: PeriodTotal[];
  days: PeriodTotal[];
  analytics: Analytics;
  tracks: RankedMedia[];
  artists: RankedMedia[];
  albums: RankedMedia[];
  recent: HistoryEntry[];
  status: DataStatus;
};

function dateKey(date: Date) {
  return `${date.getUTCFullYear()}-${String(date.getUTCMonth() + 1).padStart(2, "0")}-${String(date.getUTCDate()).padStart(2, "0")}`;
}

function startOfUtcYear(year: number) {
  return `${year}-01-01T00:00:00Z`;
}

async function loadOverview(profileId: string, selectedYear: number): Promise<OverviewData> {
  if (!isTauri()) throw new Error("Open SpotLifetime to view your listening overview.");
  const today = new Date();
  const currentYear = today.getUTCFullYear();
  const startDate = "0001-01-01T00:00:00Z";
  const endDate = startOfUtcYear(currentYear + 1);
  const [statistics, activity, analytics, tracks, artists, albums, recent, status] = await Promise.all([
    invoke<Statistics>("get_listening_statistics", { profileId, minimumValidMs: 30_000 }),
    invoke<DailyActivity>("get_overview_daily_activity", { profileId, startInclusive: startDate, endExclusive: endDate }),
    invoke<Analytics>("get_advanced_analytics", { profileId, startInclusive: startOfUtcYear(selectedYear), endExclusive: startOfUtcYear(selectedYear + 1) }),
    invoke<RankedMedia[]>("get_top_tracks", { profileId, startInclusive: "0001-01-01T00:00:00Z", endExclusive: "9999-12-31T23:59:59Z", limit: 5 }),
    invoke<RankedMedia[]>("get_top_artists", { profileId, startInclusive: "0001-01-01T00:00:00Z", endExclusive: "9999-12-31T23:59:59Z", limit: 5 }),
    invoke<RankedMedia[]>("get_top_albums", { profileId, startInclusive: "0001-01-01T00:00:00Z", endExclusive: "9999-12-31T23:59:59Z", limit: 5 }),
    invoke<HistoryEntry[]>("get_history_page", { profileId, search: "", platform: null, startInclusive: null, endExclusive: null, newestFirst: true, limit: 5, offset: 0 }),
    invoke<DataStatus>("get_overview_data_status", { profileId }),
  ]);
  const years = new Map<string, PeriodTotal>();
  for (const day of activity.days) {
    const year = day.period.slice(0, 4);
    const current = years.get(year) ?? { period: year, plays: 0, listeningMs: 0 };
    current.plays += day.plays;
    current.listeningMs += day.listeningMs;
    years.set(year, current);
  }
  return { statistics, years: [...years.values()], days: activity.days, analytics, tracks, artists, albums, recent, status };
}

export function formatClock(ms: number) {
  const seconds = Math.floor(ms / 1000);
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
}

function formatDuration(ms: number) {
  const minutes = Math.floor(ms / 60_000);
  const hours = Math.floor(minutes / 60);
  const days = hours / 24;
  const years = days / 365.2425;
  return { minutes, hours, days, years };
}

export default function Overview({ profileId, preferences, nowPlaying = "", nowPlayingProgress = null }: { profileId: string; preferences: AppearancePreferences; nowPlaying?: string; nowPlayingProgress?: [number, number] | null }) {
  const { t } = useI18n();
  const { listeningUnit } = usePreferences();
  const currentYear = new Date().getUTCFullYear();
  const [selectedYear, setSelectedYear] = useState(currentYear);
  const query = useQuery({ queryKey: ["overview", profileId, selectedYear], queryFn: () => loadOverview(profileId, selectedYear), staleTime: 60_000 });
  const [unit, setUnit] = useState<"minutes" | "hours" | "days" | "years">(listeningUnit);
  if (query.isPending) return <section className="overview-state" role="status">{t("Loading your overview")}</section>;
  if (query.isError) return <section className="overview-state" role="alert"><strong>{t("Couldn’t load your overview")}</strong><span>{query.error.message}</span><button onClick={() => query.refetch()}>{t("Try again")}</button></section>;
  const data = query.data;
  const duration = formatDuration(data.statistics.totalMs);
  const dayCount = Math.max(1, Math.floor((Date.UTC(selectedYear + 1, 0, 1) - Date.UTC(selectedYear, 0, 1)) / 86_400_000));
  const byDate = new Map(data.days.map(row => [row.period, row]));
  const selectedDays = data.days.filter(row => row.period.startsWith(`${selectedYear}-`));
  const selectedMaxDay = Math.max(1, ...selectedDays.map(row => row.listeningMs));
  const days = Array.from({ length: dayCount }, (_, offset) => {
    const date = new Date(Date.UTC(selectedYear, 0, 1 + offset));
    return { date, row: byDate.get(dateKey(date)) };
  });
  const months = Array.from({ length: 12 }, (_, month) => {
    const prefix = `${selectedYear}-${String(month + 1).padStart(2, "0")}-`;
    const rows = data.days.filter(row => row.period.startsWith(prefix));
    return { period: new Date(Date.UTC(selectedYear, month, 1)).toLocaleDateString(undefined, { month: "short", timeZone: "UTC" }), listeningMs: rows.reduce((sum, row) => sum + row.listeningMs, 0), plays: rows.reduce((sum, row) => sum + row.plays, 0) };
  });
  const maxMonthMs = Math.max(1, ...months.map(row => row.listeningMs));
  const weekdayTotals = data.analytics.byWeekday;
  const activeWeekday = [...weekdayTotals].sort((a, b) => b.listeningMs - a.listeningMs)[0];
  const activeHour = [...data.analytics.byHour].sort((a, b) => b.listeningMs - a.listeningMs)[0];
  const longestDay = [...data.days].sort((a, b) => b.listeningMs - a.listeningMs)[0];
  const dayStreak = data.days.reduce((state, row) => {
    const current = new Date(`${row.period}T00:00:00Z`).getTime();
    return { previous: current, length: state.previous !== null && current - state.previous === 86_400_000 ? state.length + 1 : 1, best: Math.max(state.best, state.previous !== null && current - state.previous === 86_400_000 ? state.length + 1 : 1) };
  }, { previous: null as number | null, length: 0, best: 0 });
  const dailyAverage = data.statistics.totalMs / Math.max(1, data.status.listeningDays);
  const labels = ["minutes", "hours", "days", "years"] as const;

  const sections: Record<string, React.ReactNode> = {
    activity: <article className="overview-card overview-activity"><header><h2>{t("Listening Activity")}</h2><div className="overview-period-control"><label>{t("Activity year")}<select aria-label={t("Activity year")} value={selectedYear} onChange={event => setSelectedYear(Number(event.target.value))}>{Array.from({ length: Math.max(10, currentYear - (data.years[0] ? Number(data.years[0].period) : currentYear) + 1) }, (_, index) => currentYear - index).map(year => <option key={year} value={year}>{year}</option>)}</select></label><strong>{t("Year total")}: {Math.round((data.years.find(row => row.period === String(selectedYear))?.listeningMs ?? 0) / 3_600_000).toLocaleString()} {t("hours")}</strong></div></header><div className="overview-chart" role="img" aria-label={t("Monthly listening activity")}>{months.map(row => <div key={row.period} title={`${row.period}: ${Math.round(row.listeningMs / 3_600_000)} ${t("hours")}`}><i aria-hidden="true" style={{ height: `${Math.max(4, Math.round(row.listeningMs / maxMonthMs * 100))}%` }} /><span>{row.period}</span><small>{Math.round(row.listeningMs / 3_600_000).toLocaleString()}</small></div>)}</div><details className="chart-data"><summary>{t("View chart data")}</summary><table><caption>{t("Monthly listening activity")}</caption><thead><tr><th scope="col">{t("Month")}</th><th scope="col">{t("Listening time")}</th><th scope="col">{t("Plays")}</th></tr></thead><tbody>{months.map(row => <tr key={row.period}><th scope="row">{row.period}</th><td>{Math.round(row.listeningMs / 3_600_000).toLocaleString()} {t("hours")}</td><td>{row.plays.toLocaleString()}</td></tr>)}</tbody></table></details></article>,
    rankings: <div className="overview-rankings">{([[t("Top Tracks"), data.tracks], [t("Top Artists"), data.artists], [t("Top Albums"), data.albums]] as const).map(([title, rows]) => <article className="overview-card overview-ranking" key={title}><h2>{title}</h2>{rows.map((row, index) => <div className="overview-rank" key={row.mediaId}><b>{index + 1}</b><span className="overview-cover">{row.imageUrl ? <img src={row.imageUrl} alt="" /> : "?"}</span><div><strong title={row.title}>{row.title}</strong><small>{row.plays.toLocaleString()} {t("plays")}</small></div><span>{Math.round(row.listeningMs / 60_000).toLocaleString()} {t("min")}</span></div>)}</article>)}</div>,
    heatmap: <article className="overview-card overview-heatmap"><header><h2>{t("Activity Heatmap")}</h2><span>{selectedYear} {t("Less")} <i aria-hidden="true"/> <i aria-hidden="true"/> <i aria-hidden="true"/> <i aria-hidden="true"/> {t("More")}</span></header><div className="overview-days" role="list" aria-label={`${t("Activity Heatmap")} ${selectedYear}`}>{days.map(({ date, row }) => <i role="listitem" aria-label={`${dateKey(date)}: ${row ? Math.round(row.listeningMs / 60_000) : 0} ${t("min")}`} key={date.toISOString()} title={`${dateKey(date)}: ${row ? Math.round(row.listeningMs / 60_000) : 0} ${t("min")}`} data-level={row ? Math.min(4, Math.ceil(row.listeningMs / selectedMaxDay * 4)) : 0} />)}</div><details className="chart-data"><summary>{t("View chart data")}</summary><table><caption>{t("Daily listening activity")}</caption><thead><tr><th scope="col">{t("Date")}</th><th scope="col">{t("Listening time")}</th><th scope="col">{t("Plays")}</th></tr></thead><tbody>{days.map(({ date, row }) => <tr key={date.toISOString()}><th scope="row">{dateKey(date)}</th><td>{Math.round((row?.listeningMs ?? 0) / 60_000)} {t("min")}</td><td>{row?.plays ?? 0}</td></tr>)}</tbody></table></details></article>,
    highlights: <div className="overview-highlights">{[[t("Longest listening day"), longestDay ? `${(longestDay.listeningMs / 3_600_000).toFixed(1)} hr` : "?", longestDay?.period], [t("Longest streak"), `${dayStreak.best} ${t("days")}`, null], [t("Most active hour"), activeHour?.label ?? "?", null], [t("Most active weekday"), activeWeekday?.label ?? "?", null]].map(([label, value, note]) => <article className="overview-stat" key={String(label)}><span>{label}</span><strong>{value}</strong>{note && <small>{note}</small>}</article>)}</div>,
    recent: <article className="overview-card overview-recent"><header><h2>{t("Recent History")}</h2><button onClick={() => window.dispatchEvent(new CustomEvent("spotlifetime:navigate", { detail: "history" }))}>{t("View all")}</button></header>{nowPlaying && nowPlayingProgress && <div className="overview-now"><strong>{nowPlaying}</strong><progress value={nowPlayingProgress[0]} max={nowPlayingProgress[1]} aria-label={t("Playback progress")} /><small>{formatClock(nowPlayingProgress[0])} / {formatClock(nowPlayingProgress[1])}</small></div>}{data.recent.map(row => <div className="overview-recent-row" key={row.streamId}><time>{new Date(row.endedAt).toLocaleString()}</time><span className="overview-cover">{row.imageUrl ? <img src={row.imageUrl} alt="" loading="lazy" /> : <NavIcon name="music" />}</span><div><strong>{row.title}</strong><small>{row.artist ?? t("Unknown artist")}</small></div><span>{Math.floor(row.msPlayed / 60_000)}m {Math.floor(row.msPlayed % 60_000 / 1000)}s</span></div>)}</article>,
  };
  return <section className="overview-content">
    <header className="overview-heading"><div><h1>{t("Listening Overview")}</h1><p>{t("Your entire listening journey.")}</p></div><button className="overview-export" title={t("Export is available in Data Management")} onClick={() => window.dispatchEvent(new CustomEvent("spotlifetime:navigate", { detail: "settings" }))}>{t("Export")}</button></header>
    <article className="overview-hero"><div><span className="overview-eyebrow">{t("TOTAL LISTENING TIME")}</span><div className="overview-total"><strong>{duration[unit].toLocaleString()}</strong><span>{t(unit)}</span></div><p>{duration.hours.toLocaleString()} {t("hours")} · {duration.days.toFixed(1)} {t("days")} · {t("Equivalent to continuous listening")}</p><div className="overview-units" role="group" aria-label={t("Listening time unit")}>{labels.map(value => <button key={value} aria-pressed={unit === value} onClick={() => setUnit(value)}>{t(value)}</button>)}</div></div><div className="overview-dates"><span>{t("First listened")}</span><strong>{data.status.firstListened ? new Date(data.status.firstListened).toLocaleDateString() : "—"}</strong><span>{t("Last listened")}</span><strong>{data.status.lastListened ? new Date(data.status.lastListened).toLocaleDateString() : "—"}</strong></div></article>
    <div className="overview-stats">{[[t("Total streams"), data.statistics.totalRecords], [t("Unique tracks"), data.statistics.uniqueTracks], [t("Artists"), data.statistics.uniqueArtists], [t("Albums"), data.statistics.uniqueAlbums], [t("Listening days"), data.status.listeningDays], [t("Daily average"), `${Math.round(dailyAverage / 60_000)} ${t("min")}`]].map(([label, value]) => <article className="overview-stat" key={String(label)}><span>{label}</span><strong>{typeof value === "number" ? value.toLocaleString() : value}</strong></article>)}</div>
    {data.statistics.totalRecords === 0 && <article className="overview-empty"><strong>{t("No listening history yet")}</strong><p>{t("Import your Spotify history to see your activity here.")}</p><button onClick={() => window.dispatchEvent(new CustomEvent("spotlifetime:navigate", { detail: "settings" }))}>{t("Import More Data")}</button></article>}
    <div className="overview-dashboard">{preferences.dashboard.map(card => sections[card])}</div>
    <footer className="overview-status"><strong>{t("Data Status")}</strong><span>{t("Range")} {data.status.firstListened ? new Date(data.status.firstListened).toLocaleDateString() : "—"} – {data.status.lastListened ? new Date(data.status.lastListened).toLocaleDateString() : "—"}</span><span>{t("Confirmed")} {data.status.confirmedRecords.toLocaleString()}</span><span>{t("Estimated live")} {data.status.estimatedRecords.toLocaleString()}</span><span>{t("Last imported")} {data.status.lastImported ? new Date(data.status.lastImported).toLocaleDateString() : "—"}</span><button onClick={() => window.dispatchEvent(new CustomEvent("spotlifetime:navigate", { detail: "settings" }))}>{t("Import More Data")}</button></footer>
  </section>;
}
