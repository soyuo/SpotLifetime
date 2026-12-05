import { useEffect, useMemo, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { invoke, isTauri } from "@tauri-apps/api/core";
import Replay from "./Replay";
import Overview from "./Overview";
import DataManagement from "./DataManagement";
import { useI18n } from "./i18n";

type Kind = "overview" | "tracks" | "artists" | "albums" | "history" | "analytics" | "replay" | "settings";
const libraryKinds = ["overview", "tracks", "artists", "albums", "history", "analytics", "replay", "settings"] as const;
function isKind(value: string): value is Kind {
  return libraryKinds.some(kind => kind === value);
}
type Item = { mediaId?: number; streamId?: number; title: string; plays?: number; listeningMs?: number; endedAt?: string; artist?: string | null; msPlayed?: number; platform?: string | null; skipped?: boolean | null };
type Analytics = { totalMs: number; averageDailyMs: number; previousPeriodMs: number; skipRatePercent: number; byHour: {label:string;plays:number;listeningMs:number}[]; byWeekday: {label:string;plays:number;listeningMs:number}[]; byPlatform: {label:string;plays:number;listeningMs:number}[]; byWeekdayHour: {label:string;plays:number;listeningMs:number}[]; trackRankTrends: {title:string;currentRank:number|null;previousRank:number|null}[] };

function AnalyticsPanel({ profileId }: { profileId: string }) {
  const { t } = useI18n();
  const year = new Date().getUTCFullYear();
  const [period, setPeriod] = useState(year);
  const query = useQuery({ queryKey: ["advanced-analytics", profileId, period], queryFn: () => { if (!isTauri()) throw new Error("Open SpotLifetime to view local analytics."); return invoke<Analytics>("get_advanced_analytics", { profileId, startInclusive: `${period}-01-01T00:00:00Z`, endExclusive: `${period + 1}-01-01T00:00:00Z` }); } });
  return <section className="library-content analytics-content"><header className="library-heading"><div><h1>{t("Listening Analytics")}</h1><p>{t("Patterns and trends from your confirmed listening history")}</p></div><select aria-label="Analytics year" value={period} onChange={event => setPeriod(Number(event.target.value))}>{[year, year - 1, year - 2].map(value => <option key={value}>{value}</option>)}</select></header>{query.isPending ? <p>{t("Loading analytics…")}</p> : query.isError ? <p role="alert">{query.error.message}</p> : query.data && <><div className="analytics-cards">{[["Listening time", `${Math.round(query.data.totalMs / 3600000)} hr`], ["Daily average", `${Math.round(query.data.averageDailyMs / 60000)} min`], ["Previous period", `${Math.round(query.data.previousPeriodMs / 3600000)} hr`], ["Skipped", `${query.data.skipRatePercent}%`]].map(([label, value]) => <article className="analytics-card" key={label}><span>{label}</span><strong>{value}</strong></article>)}</div><div className="analytics-grid">{[["By hour", query.data.byHour], ["By weekday", query.data.byWeekday], ["By platform", query.data.byPlatform]].map(([label, rows]) => <article className="analytics-card" key={label as string}><h2>{label as string}</h2>{(rows as Analytics["byHour"]).map(row => <p key={row.label}>{row.label}<span>{row.plays} plays</span></p>)}</article>)}</div><article className="analytics-card"><h2>{t("Track rank changes")}</h2>{query.data.trackRankTrends.map(row => <p key={row.title}>{row.title}<span>{row.currentRank ?? "—"} / {row.previousRank ?? "—"}</span></p>)}</article></>}</section>;
}
function endOfSelectedDayExclusive(date: string) {
  if (!date) return null;
  const exclusive = new Date(`${date}T00:00:00Z`);
  exclusive.setUTCDate(exclusive.getUTCDate() + 1);
  return exclusive.toISOString();
}

export default function Library({ openSettingsSignal = 0 }: { openSettingsSignal?: number }) {
  const { t } = useI18n();
  const [kind, setKind] = useState<Kind>("overview");
  const [profileId, setProfileId] = useState(() => localStorage.getItem("active-profile-id") ?? "default");
  const [search, setSearch] = useState("");
  const [sort, setSort] = useState("listening");
  const [platform, setPlatform] = useState("");
  const [start, setStart] = useState("");
  const [end, setEnd] = useState("");
  const [page, setPage] = useState(0);
  const key = useMemo(() => ["library", profileId, kind, search, sort, platform, start, end, page], [profileId, kind, search, sort, platform, start, end, page]);
  const result = useQuery({
    queryKey: key,
    queryFn: () => {
      if (!isTauri()) throw new Error("Open SpotLifetime to browse the local library.");
      if (kind === "history") return invoke<Item[]>("get_history_page", { profileId, search, platform: platform || null, startInclusive: start ? `${start}T00:00:00Z` : null, endExclusive: endOfSelectedDayExclusive(end), newestFirst: true, limit: 50, offset: page * 50 });
      return invoke<Item[]>("search_library", { profileId, kind, search, orderBy: sort, limit: 50, offset: page * 50 });
    },
    enabled: ["tracks", "artists", "albums", "history"].includes(kind),
  });
  const title = kind === "history" ? "Listening History" : kind === "analytics" ? "Analytics" : kind[0].toUpperCase() + kind.slice(1);
  const isCatalog = kind === "tracks" || kind === "artists" || kind === "albums" || kind === "history";

  useEffect(() => {
    if (openSettingsSignal > 0) setKind("settings");
  }, [openSettingsSignal]);

  useEffect(() => {
    const onShortcut = (event: KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k") {
        event.preventDefault();
        document.querySelector<HTMLInputElement>('input[aria-label^="Search"]')?.focus();
      }
    };
    window.addEventListener("keydown", onShortcut);
    return () => window.removeEventListener("keydown", onShortcut);
  }, []);
  useEffect(() => {
    const onNavigate = (event: Event) => {
      if (!(event instanceof CustomEvent)) return;
      const target: unknown = event.detail;
      if (typeof target === "string" && isKind(target)) setKind(target);
    };
    window.addEventListener("spotlifetime:navigate", onNavigate);
    return () => window.removeEventListener("spotlifetime:navigate", onNavigate);
  }, []);
  return <div className="app-shell">
    <aside className="sidebar"><div className="shell-brand"><span className="brand-mark">♫</span> SpotLifetime</div>
      <button className={`nav-item ${kind === "overview" ? "active" : ""}`} onClick={() => setKind("overview")}><span aria-hidden="true">▦</span>{t("Overview")}</button>
      <div className="nav-label">{t("YOUR LIBRARY")}</div>
      {(["tracks", "artists", "albums", "history"] as const).map(item => <button key={item} className={`nav-item ${kind === item ? "active" : ""}`} onClick={() => { setKind(item); setPage(0); }}><span aria-hidden="true">{item === "tracks" ? "♫" : item === "artists" ? "◉" : item === "albums" ? "▣" : "◷"}</span>{t(item === "history" ? "History" : item[0].toUpperCase() + item.slice(1))}</button>)}
      <div className="nav-label">{t("ANALYTICS")}</div>
      <button className={`nav-item ${kind === "analytics" ? "active" : ""}`} onClick={() => setKind("analytics")}>{t("Analytics")}</button>
      <button className={`nav-item ${kind === "replay" ? "active" : ""}`} onClick={() => setKind("replay")}>{t("Replay")}</button>
      <button className={`nav-item ${kind === "settings" ? "active" : ""}`} onClick={() => setKind("settings")}>{t("Settings")}</button>
      <div className="sidebar-foot">{t("Local library")}<br/><span>{t("Stored on this device")}</span></div>
    </aside>
    <main className="library-main">{isCatalog && <><div className="shell-topbar"><span>Library / {title}</span><span className="offline-pill"><i/> Offline</span></div>
      <section className="library-content"><header className="library-heading"><div><h1>{title}</h1><p>{kind === "history" ? "Browse and filter your listening records" : "Browse and search your listening history"}</p></div><div className="library-tools"><label className="search-field"><span aria-hidden="true">⌕</span><input aria-label={`${t("Search")} ${t(kind[0].toUpperCase() + kind.slice(1))}`} placeholder={`${t("Search")} ${t(kind[0].toUpperCase() + kind.slice(1))}…`} value={search} onChange={e => { setSearch(e.target.value); setPage(0); }}/></label>{kind === "history" ? <><label className="sort-select">{t("Platform")}<select aria-label="Filter by platform" value={platform} onChange={e=>{setPlatform(e.target.value);setPage(0)}}><option value="">{t("All")}</option><option>{t("Android")}</option><option>{t("iOS")}</option><option>{t("Windows")}</option><option>{t("Web Player")}</option></select></label><label className="sort-select">{t("From")}<input type="date" value={start} onChange={e=>{setStart(e.target.value);setPage(0)}}/></label><label className="sort-select">{t("To")}<input type="date" value={end} onChange={e=>{setEnd(e.target.value);setPage(0)}}/></label></> : <label className="sort-select"><span>{t("Sort by")}</span><select aria-label="Sort library" value={sort} onChange={e => setSort(e.target.value)}><option value="listening">{t("Listening time")}</option><option value="plays">{t("Most played")}</option><option value="title">{t("Title")}</option></select></label>}</div></header>
        {result.isPending ? <div className="library-state" role="status">Loading your {kind}…</div> : result.isError ? <div className="library-state error-state"><strong>{t("Couldn’t load your library")}</strong><span>{result.error.message}</span><button onClick={() => result.refetch()}>{t("Try again")}</button></div> : result.data.length === 0 ? <div className="library-state"><strong>{search ? "No matches found" : `No ${kind} yet`}</strong><span>{search ? "Try a different search." : "Import your Spotify listening history to get started."}</span></div> : kind === "history" ? <div className="tracks-table-wrap"><table className="tracks-table history-table"><thead><tr><th>{t("Played at")}</th><th>{t("Track")}</th><th>Platform</th><th>{t("Duration")}</th><th>{t("Skipped")}</th></tr></thead><tbody>{result.data.map(item=><tr key={item.streamId}><td>{new Date(item.endedAt!).toLocaleString()}</td><td><strong>{item.title}</strong><small>{item.artist ?? "Unknown artist"}</small></td><td>{item.platform ?? "Unknown"}</td><td>{Math.round(item.msPlayed!/1000)} sec</td><td>{item.skipped == null ? "—" : item.skipped ? "Yes" : "No"}</td></tr>)}</tbody></table></div> : kind === "tracks" ? <div className="tracks-table-wrap"><table className="tracks-table"><thead><tr><th>#</th><th>{t("Track")}</th><th>{t("Plays")}</th><th>{t("Listening time")}</th></tr></thead><tbody>{result.data.map((item,i)=><tr key={item.mediaId}><td>{page*50+i+1}</td><td><span className="track-icon">♫</span><strong>{item.title}</strong></td><td>{item.plays!.toLocaleString()}</td><td>{Math.round(item.listeningMs!/60000).toLocaleString()} min</td></tr>)}</tbody></table></div> : <div className="media-grid">{result.data.map(item=><article className="media-card" key={item.mediaId}><div className="media-cover">{kind === "artists" ? "◉" : "♫"}</div><strong title={item.title}>{item.title}</strong><span>{item.plays!.toLocaleString()} plays</span><small>{Math.round(item.listeningMs!/60000).toLocaleString()} min</small></article>)}</div>}
        {result.data && result.data.length > 0 && <div className="pagination"><span>Showing {page*50+1}–{page*50+result.data.length}</span><div><button disabled={page===0} onClick={()=>setPage(page-1)}>{t("Previous")}</button><button disabled={result.data.length<50} onClick={()=>setPage(page+1)}>{t("Next")}</button></div></div>}
      </section>
      </>}
      {kind === "overview" && <Overview profileId={profileId} />}
      {kind === "analytics" && <AnalyticsPanel profileId={profileId} />}
      {kind === "settings" && <DataManagement profileId={profileId} onProfileChange={(id) => { setProfileId(id); localStorage.setItem("active-profile-id", id); }} />}
      {kind === "replay" && <Replay profileId={profileId} />}
    </main>
  </div>;
}
