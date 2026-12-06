import { useMemo, useState } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { useQuery } from "@tanstack/react-query";
import { useI18n } from "./i18n";
import "./analytics.css";

type Bucket = { label: string; plays: number; listeningMs: number };
type Advanced = {
  totalMs: number;
  averageDailyMs: number;
  previousPeriodMs: number;
  skipRatePercent: number;
  byHour: Bucket[];
  byWeekday: Bucket[];
  byPlatform: Bucket[];
  byWeekdayHour: Bucket[];
  trackRankTrends: { title: string; currentRank: number | null; previousRank: number | null }[];
};
type Daily = { period: string; plays: number; listeningMs: number };
type OverviewDaily = { listeningDays: number; days: Daily[] };
type Track = { title: string; plays: number; listeningMs: number };
type AnalyticsData = { summary: Advanced; days: Daily[]; allDays: Daily[]; tracks: Track[] };
type TimeScale = "Yearly" | "Monthly" | "Weekly" | "Daily";
type Compared = Pick<Advanced, "totalMs" | "averageDailyMs">;

export const views = ["Listening Time", "Listening Patterns", "Listening Trends", "Playback Behavior", "Devices & Platforms", "Period Comparison"] as const;
export type View = (typeof views)[number];

function yearRange(year: number, currentYear: number) {
  const start = `${year}-01-01T00:00:00Z`;
  const end = year === currentYear
    ? new Date(Date.UTC(currentYear, new Date().getUTCMonth(), new Date().getUTCDate() + 1)).toISOString()
    : `${year + 1}-01-01T00:00:00Z`;
  return [start, end] as const;
}

function dayRange(start: string, end: string) {
  const startMs = Date.parse(`${start}T00:00:00Z`);
  const endMs = Date.parse(`${end}T00:00:00Z`) + 86_400_000;
  return { startInclusive: new Date(startMs).toISOString(), endExclusive: new Date(endMs).toISOString(), days: (endMs - startMs) / 86_400_000 };
}

function monthTotals(days: Daily[]) {
  const totals = new Map<string, number>();
  for (const day of days) {
    const month = day.period.slice(0, 7);
    totals.set(month, (totals.get(month) ?? 0) + day.listeningMs);
  }
  return [...totals.entries()].sort(([a], [b]) => a.localeCompare(b)).map(([month, listeningMs]) => ({ month, listeningMs }));
}

function chartTotals(days: Daily[], scale: TimeScale) {
  if (scale === "Yearly") {
    const totals = new Map<string, number>();
    for (const day of days) totals.set(day.period.slice(0, 4), (totals.get(day.period.slice(0, 4)) ?? 0) + day.listeningMs);
    return [...totals].sort(([a], [b]) => a.localeCompare(b)).map(([label, value]) => ({ label, value: Math.round(value / 60_000) }));
  }
  if (scale === "Monthly") return monthTotals(days).map(row => ({ label: row.month, value: Math.round(row.listeningMs / 60_000) }));
  if (scale === "Daily") return days.map(day => ({ label: day.period, value: Math.round(day.listeningMs / 60_000) }));
  const weekly = new Map<string, number>();
  for (const day of days) {
    const date = new Date(`${day.period}T00:00:00Z`);
    date.setUTCDate(date.getUTCDate() - ((date.getUTCDay() + 6) % 7));
    const monday = date.toISOString().slice(0, 10);
    weekly.set(monday, (weekly.get(monday) ?? 0) + day.listeningMs);
  }
  return [...weekly].sort(([a], [b]) => a.localeCompare(b)).map(([label, value]) => ({ label, value: Math.round(value / 60_000) }));
}

function compareTrackRanks(first: Track[], second: Track[]) {
  const titles = [...new Set([...first, ...second].map(track => track.title))];
  return titles.map(title => ({
    title,
    firstRank: first.findIndex(track => track.title === title) + 1 || null,
    secondRank: second.findIndex(track => track.title === title) + 1 || null,
  }));
}

function longestActiveStreak(days: Daily[]) {
  const dates = days.map(day => Date.parse(`${day.period}T00:00:00Z`)).sort((a, b) => a - b);
  let current = 0;
  let longest = 0;
  let previous = Number.NaN;
  for (const date of dates) {
    current = date === previous + 86_400_000 ? current + 1 : 1;
    longest = Math.max(longest, current);
    previous = date;
  }
  return longest;
}

function DailyActivityCalendar({ days, year, t }: { days: Daily[]; year: number; t: (key: string) => string }) {
  const values = new Map(days.map(day => [day.period, day.listeningMs]));
  const first = Date.UTC(year, 0, 1);
  const end = Date.UTC(year + 1, 0, 1);
  const today = new Date();
  const lastAllowed = year === today.getUTCFullYear()
    ? Date.UTC(year, today.getUTCMonth(), today.getUTCDate()) + 86_400_000
    : end;
  const weeks: { date: string; value: number }[][] = [];
  for (let time = first; time < Math.min(end, lastAllowed); time += 86_400_000) {
    const date = new Date(time);
    const week = Math.floor((Math.floor((time - first) / 86_400_000) + new Date(first).getUTCDay()) / 7);
    weeks[week] ??= [];
    weeks[week][date.getUTCDay()] = { date: date.toISOString().slice(0, 10), value: values.get(date.toISOString().slice(0, 10)) ?? 0 };
  }
  const max = Math.max(1, ...values.values());
  return <div className="analytics-calendar-scroll"><div className="analytics-calendar" role="list" aria-label={`${t("Daily activity")} ${year}`} style={{ gridTemplateColumns: `repeat(${weeks.length}, 10px)` }}>
    {weeks.flatMap((week, index) => Array.from({ length: 7 }, (_, weekday) => {
      const cell = week?.[weekday];
      return <span key={`${index}-${weekday}`} role="listitem" aria-label={cell ? `${cell.date}: ${Math.round(cell.value / 60_000)} ${t("min")}` : t("No date")} title={cell ? `${cell.date}: ${Math.round(cell.value / 60_000)} ${t("min")}` : undefined} style={{ opacity: cell?.value ? 0.2 + 0.8 * cell.value / max : 0.08 }} />;
    }))}
  </div></div>;
}

function exportCsv(data: AnalyticsData, year: number) {
  const quote = (value: string | number) => `"${String(value).replace(/"/g, '""')}"`;
  const rows = [
    ["year", year],
    ["listening_time_ms", data.summary.totalMs],
    ["daily_average_ms", data.summary.averageDailyMs],
    ["previous_period_ms", data.summary.previousPeriodMs],
    ["skipped_percent", data.summary.skipRatePercent],
    ["month", "listening_time_ms"],
    ...monthTotals(data.days).map(({ month, listeningMs }) => [month, listeningMs] as const),
  ];
  const csv = rows.map(row => row.map(value => quote(value)).join(",")).join("\r\n");
  const url = URL.createObjectURL(new Blob([csv], { type: "text/csv;charset=utf-8" }));
  const anchor = document.createElement("a");
  anchor.href = url;
  anchor.download = `spotlifetime-analytics-${year}.csv`;
  anchor.click();
  URL.revokeObjectURL(url);
}

function Bars({ rows, label }: { rows: { label: string; value: number }[]; label: string }) {
  const maximum = Math.max(1, ...rows.map(row => row.value));
  return <div className="detailed-bars" role="list" aria-label={label}>{rows.map(row => <div className="detailed-bar-row" role="listitem" key={row.label}>
    <span>{row.label}</span><i aria-hidden="true"><b style={{ width: `${Math.max(row.value > 0 ? 2 : 0, row.value / maximum * 100)}%` }} /></i><strong>{row.value.toLocaleString()}</strong>
  </div>)}</div>;
}

function Heatmap({ rows, t }: { rows: Bucket[]; t: (key: string) => string }) {
  const values = new Map(rows.map(row => [row.label, row.listeningMs]));
  const maximum = Math.max(1, ...values.values());
  const days = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
  return <div className="analytics-heatmap" role="grid" aria-label={t("Listening by weekday and hour")}>{days.map((day, weekday) => <div className="analytics-heatmap-row" role="row" key={day}>
    <span role="rowheader">{t(day)}</span>{Array.from({ length: 24 }, (_, hour) => {
      const value = values.get(`${weekday}-${String(hour).padStart(2, "0")}`) ?? 0;
      return <span role="gridcell" key={hour} title={`${day} ${hour}:00 — ${Math.round(value / 60_000)} min`} aria-label={`${t(day)} ${hour}:00, ${Math.round(value / 60_000)} ${t("min")}`} style={{ opacity: value ? 0.2 + 0.8 * value / maximum : 0.08 }} />;
    })}</div>)}</div>;
}

export default function Analytics({ profileId, view, onViewChange: setView }: { profileId: string; view: View; onViewChange: (view: View) => void }) {
  const { t } = useI18n();
  const currentYear = new Date().getUTCFullYear();
  const [year, setYear] = useState(currentYear);
  const [scale, setScale] = useState<TimeScale>("Monthly");
  const today = new Date().toISOString().slice(0, 10);
  const [rangeA, setRangeA] = useState({ start: `${currentYear - 1}-01-01`, end: `${currentYear - 1}-12-31` });
  const [rangeB, setRangeB] = useState({ start: `${currentYear}-01-01`, end: today });
  const [startInclusive, endExclusive] = yearRange(year, currentYear);
  const query = useQuery({
    queryKey: ["detailed-analytics", profileId, year],
    queryFn: async (): Promise<AnalyticsData> => {
      if (!isTauri()) throw new Error("Open SpotLifetime to view local analytics.");
      const [summary, daily, tracks] = await Promise.all([
        invoke<Advanced>("get_advanced_analytics", { profileId, startInclusive, endExclusive }),
        invoke<OverviewDaily>("get_overview_daily_activity", { profileId, startInclusive: "0001-01-01T00:00:00Z", endExclusive: `${currentYear + 1}-01-01T00:00:00Z` }),
        invoke<Track[]>("get_top_tracks", { profileId, startInclusive, endExclusive, limit: 10 }),
      ]);
      const days = daily.days.filter(day => day.period >= `${year}-01-01` && day.period < `${year + 1}-01-01`);
      return { summary, days, allDays: daily.days, tracks };
    },
  });
  const validA = Number.isFinite(Date.parse(`${rangeA.start}T00:00:00Z`)) && Number.isFinite(Date.parse(`${rangeA.end}T00:00:00Z`)) && rangeA.start <= rangeA.end;
  const validB = Number.isFinite(Date.parse(`${rangeB.start}T00:00:00Z`)) && Number.isFinite(Date.parse(`${rangeB.end}T00:00:00Z`)) && rangeB.start <= rangeB.end;
  const comparison = useQuery({
    queryKey: ["analytics-period-comparison", profileId, rangeA.start, rangeA.end, rangeB.start, rangeB.end],
    enabled: view === "Period Comparison" && validA && validB,
    queryFn: async () => {
      if (!isTauri()) throw new Error("Open SpotLifetime to compare local periods.");
      const a = dayRange(rangeA.start, rangeA.end);
      const b = dayRange(rangeB.start, rangeB.end);
      const [first, second] = await Promise.all([
        invoke<Compared>("get_advanced_analytics", { profileId, startInclusive: a.startInclusive, endExclusive: a.endExclusive }),
        invoke<Compared>("get_advanced_analytics", { profileId, startInclusive: b.startInclusive, endExclusive: b.endExclusive }),
      ]);
      const [firstTracks, secondTracks] = await Promise.all([
        invoke<Track[]>("get_top_tracks", { profileId, startInclusive: a.startInclusive, endExclusive: a.endExclusive, limit: 10 }),
        invoke<Track[]>("get_top_tracks", { profileId, startInclusive: b.startInclusive, endExclusive: b.endExclusive, limit: 10 }),
      ]);
      return { first, second, firstTracks, secondTracks, a, b };
    },
  });
  const months = useMemo(() => query.data ? monthTotals(query.data.days) : [], [query.data]);
  const timeRows = useMemo(() => query.data ? chartTotals(scale === "Yearly" ? query.data.allDays : query.data.days, scale) : [], [query.data, scale]);
  const comparisonRanks = comparison.data ? compareTrackRanks(comparison.data.firstTracks, comparison.data.secondTracks) : [];
  const labels: Record<View, string> = {
    "Listening Time": t("Listening Time"), "Listening Patterns": t("Listening Patterns"), "Listening Trends": t("Listening Trends"),
    "Playback Behavior": t("Playback Behavior"), "Devices & Platforms": t("Devices & Platforms"), "Period Comparison": t("Period Comparison"),
  };

  return <section className="library-content detailed-analytics" aria-label={t("Listening Analytics")}>
    <header className="library-heading"><div><h1>{t("Listening Analytics")}</h1><p>{t("Explore six views of your confirmed listening history")}</p></div>
      <div className="analytics-controls"><label>{t("Year")}<select aria-label={t("Analytics year")} value={year} onChange={event => setYear(Number(event.target.value))}>{Array.from({ length: 12 }, (_, index) => currentYear - index).map(value => <option key={value} value={value}>{value}</option>)}</select></label>
        <button disabled={!query.data} onClick={() => query.data && exportCsv(query.data, year)}>{t("Export CSV")}</button></div>
    </header>
    <div className="analytics-tabs" role="tablist" aria-label={t("Analytics views")}>{views.map((item, index) => <button id={`analytics-tab-${index}`} role="tab" aria-controls="analytics-panel" aria-selected={view === item} tabIndex={view === item ? 0 : -1} key={item} onClick={() => setView(item)} onKeyDown={event => {
      const next = event.key === "ArrowRight" ? (index + 1) % views.length : event.key === "ArrowLeft" ? (index + views.length - 1) % views.length : event.key === "Home" ? 0 : event.key === "End" ? views.length - 1 : -1;
      if (next >= 0) { event.preventDefault(); setView(views[next]); document.getElementById(`analytics-tab-${next}`)?.focus(); }
    }}>{labels[item]}</button>)}</div>
    <div id="analytics-panel" role="tabpanel" aria-labelledby={`analytics-tab-${views.indexOf(view)}`} tabIndex={0}>
    {query.isPending ? <div className="library-state" role="status">{t("Loading analytics…")}</div> : query.isError ? <div className="library-state error-state" role="alert"><strong>{t("Couldn’t load your library")}</strong><span>{query.error.message}</span><button onClick={() => query.refetch()}>{t("Try again")}</button></div> : query.data && <>
      <div className="analytics-summary"><article><span>{t("Listening time")}</span><strong>{(query.data.summary.totalMs / 3_600_000).toFixed(1)} {t("hr")}</strong></article><article><span>{t("Daily average")}</span><strong>{Math.round(query.data.summary.averageDailyMs / 60_000)} {t("min")}</strong></article><article><span>{t("Previous period")}</span><strong>{(query.data.summary.previousPeriodMs / 3_600_000).toFixed(1)} {t("hr")}</strong></article><article><span>{t("Skipped")}</span><strong>{query.data.summary.skipRatePercent}%</strong></article></div>
      {view !== "Period Comparison" && query.data.summary.totalMs === 0 && <p className="library-state" role="status">{t("No listening data for this year")}</p>}
      {view === "Listening Time" && <div className="analytics-page-grid"><article className="analytics-card"><h2>{t("Listening time by period")}</h2><div className="analytics-scale" role="group" aria-label={t("Aggregation")}>{(["Yearly", "Monthly", "Weekly", "Daily"] as const).map(item => <button type="button" aria-pressed={scale === item} key={item} onClick={() => setScale(item)}>{t(item)}</button>)}</div>{timeRows.length ? <Bars label={t("Listening time by period")} rows={timeRows} /> : <p>{t("No listening data for this year")}</p>}</article><article className="analytics-card"><h2>{t("Top tracks")}</h2>{query.data.tracks.length ? query.data.tracks.map((track, index) => <p key={track.title}><span>{index + 1}. {track.title}</span><strong>{Math.round(track.listeningMs / 60_000)} {t("min")}</strong></p>) : <p>{t("No listening data for this year")}</p>}</article></div>}
      {view === "Listening Patterns" && <div className="analytics-page-grid"><article className="analytics-card"><h2>{t("Daily activity")}</h2><DailyActivityCalendar days={query.data.days} year={year} t={t} /><p>{query.data.days.length} {t("Listening days")} · {t("Longest streak")}: {longestActiveStreak(query.data.days)} {t("days")}</p></article><article className="analytics-card"><h2>{t("Weekday and hour")}</h2><Heatmap rows={query.data.summary.byWeekdayHour} t={t} /><h2>{t("By weekday")}</h2><Bars label={t("By weekday")} rows={query.data.summary.byWeekday.map(row => ({ label: [t("Sunday"), t("Monday"), t("Tuesday"), t("Wednesday"), t("Thursday"), t("Friday"), t("Saturday")][Number(row.label)] ?? row.label, value: row.plays }))} /></article></div>}
      {view === "Listening Trends" && <div className="analytics-page-grid"><article className="analytics-card"><h2>{t("Monthly listening trend")}</h2><Bars label={t("Monthly listening trend")} rows={months.map(row => ({ label: row.month, value: Math.round(row.listeningMs / 60_000) }))} /></article><article className="analytics-card"><h2>{t("Track ranking changes")}</h2>{query.data.summary.trackRankTrends.length ? query.data.summary.trackRankTrends.map(row => <p key={row.title}><span>{row.title}</span><strong>{row.currentRank ? `#${row.currentRank}` : t("Not ranked")} / {row.previousRank ? `#${row.previousRank}` : t("Not ranked")}</strong></p>) : <p>{t("No listening data for this year")}</p>}<div className="analytics-pattern-stats"><p><span>{t("Entered current top 10")}</span><strong>{query.data.summary.trackRankTrends.filter(row => row.currentRank !== null && row.previousRank === null).length}</strong></p><p><span>{t("Improved rank")}</span><strong>{query.data.summary.trackRankTrends.filter(row => row.currentRank !== null && row.previousRank !== null && row.currentRank < row.previousRank).length}</strong></p></div><p>{t("Returning-track history is not available from the current aggregate query.")}</p></article></div>}
      {view === "Playback Behavior" && <div className="analytics-page-grid"><article className="analytics-card"><h2>{t("Listening plays by hour")}</h2><Bars label={t("By hour")} rows={query.data.summary.byHour.map(row => ({ label: row.label, value: row.plays }))} /></article><article className="analytics-card"><h2>{t("Skip rate")}</h2><strong className="analytics-large-value">{query.data.summary.skipRatePercent}%</strong><p>{t("Track length, completion, shuffle use, and playback reasons are unavailable in the imported source data.")}</p></article></div>}
      {view === "Devices & Platforms" && <div className="analytics-page-grid"><article className="analytics-card"><h2>{t("Listening by platform")}</h2>{query.data.summary.byPlatform.length ? <Bars label={t("Listening by platform")} rows={query.data.summary.byPlatform.map(row => ({ label: row.label, value: row.plays }))} /> : <p>{t("No platform data is available for this period")}</p>}</article><article className="analytics-card"><h2>{t("Device details")}</h2><p>{t("Specific device models are not present in the available source data.")}</p></article></div>}
      {view === "Period Comparison" && <div className="analytics-comparison">
        <article className="analytics-card"><h2>{t("Period A")}</h2><div className="analytics-date-range">
          <label>{t("Start date")}<input type="date" aria-label={t("Period A start date")} value={rangeA.start} onChange={event => setRangeA(current => ({ ...current, start: event.target.value }))} /></label>
          <label>{t("End date")}<input type="date" aria-label={t("Period A end date")} value={rangeA.end} onChange={event => setRangeA(current => ({ ...current, end: event.target.value }))} /></label>
        </div></article>
        <article className="analytics-card"><h2>{t("Period B")}</h2><div className="analytics-date-range">
          <label>{t("Start date")}<input type="date" aria-label={t("Period B start date")} value={rangeB.start} onChange={event => setRangeB(current => ({ ...current, start: event.target.value }))} /></label>
          <label>{t("End date")}<input type="date" aria-label={t("Period B end date")} value={rangeB.end} onChange={event => setRangeB(current => ({ ...current, end: event.target.value }))} /></label>
        </div></article>
        {!validA || !validB ? <p role="alert">{t("Start date must be on or before end date")}</p> : comparison.isPending ? <p role="status">{t("Loading comparison")}</p> : comparison.isError ? <p role="alert">{comparison.error.message}<button onClick={() => comparison.refetch()}>{t("Try again")}</button></p> : comparison.data && <>
          {comparison.data.first.totalMs === 0 && comparison.data.second.totalMs === 0 && <p role="status">{t("No listening data for this comparison")}</p>}
          <article className="analytics-card"><h2>{t("Listening time comparison")}</h2>
            <p><span>{rangeA.start} to {rangeA.end} ({comparison.data.a.days} {t("days")})</span><strong>{(comparison.data.first.totalMs / 3_600_000).toFixed(1)} {t("hr")}</strong></p>
            <p><span>{rangeB.start} to {rangeB.end} ({comparison.data.b.days} {t("days")})</span><strong>{(comparison.data.second.totalMs / 3_600_000).toFixed(1)} {t("hr")}</strong></p>
          </article><article className="analytics-card"><h2>{t("Daily average comparison")}</h2>
            <p><span>{t("Period A")}</span><strong>{Math.round(comparison.data.first.averageDailyMs / 60_000)} {t("min")}</strong></p>
            <p><span>{t("Period B")}</span><strong>{Math.round(comparison.data.second.averageDailyMs / 60_000)} {t("min")}</strong></p>
            <p>{t("Daily averages account for the selected period length.")}</p>
          </article><article className="analytics-card"><h2>{t("Top track rank changes")}</h2>{comparisonRanks.length ? comparisonRanks.map(track => <p key={track.title}><span>{track.title}</span><strong>{t("Period A")}: {track.firstRank ?? t("Not ranked")} / {t("Period B")}: {track.secondRank ?? t("Not ranked")}</strong></p>) : <p>{t("No listening data for this comparison")}</p>}</article></>}
      </div>}
    </>}
    </div>
  </section>;
}
