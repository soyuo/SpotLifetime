import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { useI18n } from "./i18n";

type Summary = { period: string; totalMs: number; playCount: number; skippedCount: number; trackCount: number; topTrack: string | null };

export default function Replay({ profileId = "default" }: { profileId?: string }) {
  const { t } = useI18n();
  const today = new Date();
  const [period, setPeriod] = useState("year");
  const [year, setYear] = useState(today.getUTCFullYear());
  const [month, setMonth] = useState(today.getUTCMonth() + 1);
  const summary = useQuery({ queryKey: ["replay", profileId, period, year, month], queryFn: () => {
    if (!isTauri()) throw new Error("Open SpotLifetime to create a recap from local history.");
    return invoke<Summary>("get_replay_summary", { profileId, period, year: period === "lifetime" ? null : year, month: period === "month" ? month : null });
  } });

  function exportImage() {
    if (!summary.data) return;
    const canvas = document.createElement("canvas"); canvas.width = 1080; canvas.height = 1350;
    const context = canvas.getContext("2d"); if (!context) return;
    context.fillStyle = "#121212"; context.fillRect(0, 0, canvas.width, canvas.height);
    context.fillStyle = "#1ed760"; context.font = "bold 42px sans-serif"; context.fillText("SPOTLIFETIME REPLAY", 72, 112);
    context.fillStyle = "#ffffff"; context.font = "bold 76px sans-serif"; context.fillText(period === "lifetime" ? "Your lifetime" : period === "year" ? `${year} Replay` : `${year}.${String(month).padStart(2, "0")} Replay`, 72, 280);
    context.font = "48px sans-serif"; context.fillText(`${Math.round(summary.data.totalMs / 3600000).toLocaleString()} hours listened`, 72, 430); context.fillText(`${summary.data.playCount.toLocaleString()} plays · ${summary.data.trackCount.toLocaleString()} tracks`, 72, 520);
    context.fillStyle = "#b3b3b3"; context.font = "38px sans-serif"; context.fillText(`Top track: ${summary.data.topTrack ?? "No listening yet"}`, 72, 660);
    canvas.toBlob(blob => { if (!blob) return; const url = URL.createObjectURL(blob); const anchor = document.createElement("a"); anchor.href = url; anchor.download = `spotlifetime-replay-${period}-${year}.png`; anchor.click(); URL.revokeObjectURL(url); }, "image/png");
  }

  return <section className="library-content analytics-content replay-content"><header className="library-heading"><div><h1>{t("Your Replay")}</h1><p>{t("A recap of the music you listened to on this device")}</p></div><div className="replay-selectors"><select aria-label={t("Replay period")} value={period} onChange={e => setPeriod(e.target.value)}><option value="lifetime">{t("Lifetime")}</option><option value="year">{t("Year")}</option><option value="month">{t("Month")}</option></select>{period !== "lifetime" && <select aria-label="Replay year" value={year} onChange={e => setYear(Number(e.target.value))}>{Array.from({length: 10}, (_, i) => today.getUTCFullYear() - i).map(y => <option key={y}>{y}</option>)}</select>}{period === "month" && <select aria-label="Replay month" value={month} onChange={e => setMonth(Number(e.target.value))}>{Array.from({length: 12}, (_, i) => i + 1).map(m => <option key={m} value={m}>{new Date(Date.UTC(2024, m - 1)).toLocaleString(undefined, {month:"long",timeZone:"UTC"})}</option>)}</select>}</div></header>{summary.isPending ? <p>{t("Building your recap…")}</p> : summary.isError ? <p role="alert">{summary.error.message}</p> : summary.data?.playCount === 0 ? <div className="library-state"><strong>{t("No listening in this period")}</strong><span>{t("Import history to create a recap.")}</span></div> : summary.data && <><article className="replay-story"><span>{t("SPOTLIFETIME REPLAY")}</span><h2>{period === "lifetime" ? "Your lifetime in music" : period === "year" ? `${year} in music` : `${year}.${String(month).padStart(2,"0")} in music`}</h2><strong>{Math.round(summary.data.totalMs / 3600000).toLocaleString()} hours</strong><p>{summary.data.playCount.toLocaleString()} plays across {summary.data.trackCount.toLocaleString()} tracks</p><p>Most listened: {summary.data.topTrack ?? "No top track"}</p></article><button className="primary" onClick={exportImage}>{t("Export recap image")}</button></>}</section>;
}
