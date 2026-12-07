import { Fragment, useEffect, useMemo, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { save } from "@tauri-apps/plugin-dialog";
import Replay from "./Replay";
import { BrandLogo, NavIcon } from "./NavIcon";
import Overview, { formatClock } from "./Overview";
import DataManagement from "./DataManagement";
import Analytics, { views as analyticsViews, type View as AnalyticsView } from "./Analytics";
import { useI18n } from "./i18n";
import { formatDateTime, formatListening, usePreferences } from "./preferences";
import type { AppearanceTheme } from "./theme";
import type { AppearancePreferences } from "./appearance";
import { useDialogFocus } from "./useDialogFocus";
import { GlobalSearch, type GlobalSearchResult } from "./GlobalSearch";
import { NotificationCenter } from "./NotificationCenter";
import "./notification-center.css";
import "./catalog-details.css";

type Kind = "overview" | "tracks" | "artists" | "albums" | "history" | "analytics" | "replay" | "data" | "settings";
const libraryKinds = ["overview", "tracks", "artists", "albums", "history", "analytics", "replay", "data", "settings"] as const;
function isKind(value: string): value is Kind {
  return libraryKinds.some(kind => kind === value);
}
type Item = { source?: string; status?: string; reconciliation?: string | null; shuffle?: boolean | null; offline?: boolean | null; mediaId?: number; streamId?: number; title: string; plays?: number; listeningMs?: number; endedAt?: string; artist?: string | null; album?: string | null; averageMs?: number | null; skipRatePercent?: number | null; firstPlayed?: string | null; lastPlayed?: string | null; listeningDays?: number | null; spotifyUri?: string | null; albumType?: string | null; imageUrl?: string | null; msPlayed?: number; platform?: string | null; skipped?: boolean | null };
function endOfSelectedDayExclusive(date: string) {
  if (!date) return null;
  const exclusive = new Date(`${date}T00:00:00Z`);
  exclusive.setUTCDate(exclusive.getUTCDate() + 1);
  return exclusive.toISOString();
}

export default function Library({ trackerState = "DISABLED", nowPlaying = "", nowPlayingImage = null, nowPlayingProgress = null, openSettingsSignal = 0, theme, appearanceOptions, onAppearanceChange, onThemeChange }: { openSettingsSignal?: number; nowPlayingImage?: string | null; nowPlayingProgress?: [number, number] | null; theme: AppearanceTheme; appearanceOptions: AppearancePreferences; onAppearanceChange: (options: AppearancePreferences) => void; onThemeChange: (theme: AppearanceTheme) => void; trackerState?: string; nowPlaying?: string }) {
  const { t } = useI18n();
  const { timeFormat, listeningUnit } = usePreferences();
  const [kind, setKind] = useState<Kind>("overview");
  const [analyticsView, setAnalyticsView] = useState<AnalyticsView>("Listening Time");
  const [profileId, setProfileId] = useState(() => localStorage.getItem("active-profile-id") ?? "default");
  const [search, setSearch] = useState("");
  const [sort, setSort] = useState("listening");
  const [viewMode, setViewMode] = useState<"grid"|"list">("grid");
  const [platform, setPlatform] = useState("");
  const [source, setSource] = useState("");
  const [status, setStatus] = useState("");
  const [skippedFilter, setSkippedFilter] = useState("");
  const [shuffleFilter, setShuffleFilter] = useState("");
  const [offlineFilter, setOfflineFilter] = useState("");
  const [start, setStart] = useState("");
  const [end, setEnd] = useState("");
  const [page, setPage] = useState(0);
  const [selectedItem, setSelectedItem] = useState<Item | null>(null);
  const catalogDialogRef = useDialogFocus<HTMLElement>(() => setSelectedItem(null), selectedItem !== null);
  const [detailTab, setDetailTab] = useState<"overview" | "activity" | "playback" | "history">("overview");
  const [exportMessage, setExportMessage] = useState("");
  const [globalAction, setGlobalAction] = useState<{ id: string; action: "import" | "export" } | null>(null);
  const [settingsSection, setSettingsSection] = useState<"appearance" | null>(null);
  const key = useMemo(() => ["library", profileId, kind, search, sort, platform, source, status, skippedFilter, shuffleFilter, offlineFilter, start, end, page], [profileId, kind, search, sort, platform, source, status, skippedFilter, shuffleFilter, offlineFilter, start, end, page]);
  async function exportHistoryCsv() {
    if (!isTauri()) return;
    const path = await save({ defaultPath: "spotlifetime-history.csv", filters: [{ name: "CSV", extensions: ["csv"] }] });
    if (!path) return;
    try { const count = await invoke<number>("export_profile_csv", { profileId, path, jobId: crypto.randomUUID() }); setExportMessage(`${t("CSV export completed")} ${count} ${t("records")}`); }
    catch (error) { setExportMessage(String(error)); }
  }
  const result = useQuery({
    queryKey: key,
    queryFn: () => {
      if (!isTauri()) throw new Error("Open SpotLifetime to browse the local library.");
      if (kind === "history") return invoke<Item[]>("get_history_page", { profileId, search, platform: platform || null, source: source || null, status: status || null, skipped: skippedFilter === "" ? null : skippedFilter === "yes", shuffle: shuffleFilter === "" ? null : shuffleFilter === "yes", offline: offlineFilter === "" ? null : offlineFilter === "yes", startInclusive: start ? `${start}T00:00:00Z` : null, endExclusive: endOfSelectedDayExclusive(end), newestFirst: true, limit: 50, offset: page * 50 });
      return invoke<Item[]>("get_catalog_page", { profileId, kind, search, orderBy: sort, startInclusive: start ? `${start}T00:00:00Z` : null, endExclusive: endOfSelectedDayExclusive(end), limit: 50, offset: page * 50 });
    },
    enabled: ["tracks", "artists", "albums", "history"].includes(kind),
  });
  const title = kind === "history" ? "Listening History" : kind === "analytics" ? "Analytics" : kind[0].toUpperCase() + kind.slice(1);
  const isCatalog = kind === "tracks" || kind === "artists" || kind === "albums" || kind === "history";

  function handleGlobalSearchSelection(result: GlobalSearchResult, query: string) {
    if (result.type === "catalog") {
      setSettingsSection(null);
      setKind(result.kind);
      setSearch(query || result.title);
      setPage(0);
    } else if (result.type === "page") {
      setSettingsSection(result.settingsSection ?? null);
      setKind(result.kind);
    } else {
      setSettingsSection(null);
      setKind("data");
      setGlobalAction({ id: crypto.randomUUID(), action: result.action });
    }
  }

  useEffect(() => {
    if (openSettingsSignal > 0) setKind("settings");
  }, [openSettingsSignal]);

  useEffect(() => {
    const onNavigate = (event: Event) => {
      if (!(event instanceof CustomEvent)) return;
      const target: unknown = event.detail;
      if (typeof target === "string" && isKind(target)) setKind(target);
    };
    window.addEventListener("spotlifetime:navigate", onNavigate);
    return () => window.removeEventListener("spotlifetime:navigate", onNavigate);
  }, []);
  function handleNotificationNavigation(route: string) {
    if (!isKind(route)) return;
    setSettingsSection(null);
    setKind(route);
  }

  return <div className="app-shell">
    <nav className="sidebar" aria-label={t("Main")}><div className="shell-brand"><BrandLogo />SpotLifetime</div>
      <button className={`nav-item ${kind === "overview" ? "active" : ""}`} aria-current={kind === "overview" ? "page" : undefined} onClick={() => setKind("overview")}><NavIcon name="overview" />{t("Overview")}</button>
      <div className="nav-label">{t("LIBRARY")}</div>
      {(["tracks", "artists", "albums"] as const).map(item => <button key={item} className={`nav-item ${kind === item ? "active" : ""}`} aria-current={kind === item ? "page" : undefined} onClick={() => { setKind(item); setPage(0); }}><NavIcon name={item} />{t(item[0].toUpperCase() + item.slice(1))}</button>)}
      <div className="nav-label">{t("ANALYTICS")}</div>
      <button className={`nav-item ${kind === "analytics" ? "active" : ""}`} aria-current={kind === "analytics" ? "page" : undefined} onClick={() => setKind("analytics")}><NavIcon name="analytics" />{t("Analytics")}</button>
      {kind === "analytics" && analyticsViews.map(item => <button key={item} className={`nav-item nav-subitem ${analyticsView === item ? "active" : ""}`} aria-current={analyticsView === item ? "page" : undefined} onClick={() => setAnalyticsView(item)}>{t(item)}</button>)}
      <button className={`nav-item ${kind === "history" ? "active" : ""}`} aria-current={kind === "history" ? "page" : undefined} onClick={() => { setKind("history"); setPage(0); }}><NavIcon name="history" />{t("History")}</button>
      <button className={`nav-item ${kind === "replay" ? "active" : ""}`} aria-current={kind === "replay" ? "page" : undefined} onClick={() => setKind("replay")}><NavIcon name="replay" />{t("Replay")}</button>
      <div className="nav-label">{t("SYSTEM")}</div>
      <button className={`nav-item ${kind === "data" ? "active" : ""}`} aria-current={kind === "data" ? "page" : undefined} onClick={() => setKind("data")}><NavIcon name="data" />{t("Data Management")}</button>
      <button className={`nav-item ${kind === "settings" ? "active" : ""}`} aria-current={kind === "settings" ? "page" : undefined} onClick={() => { setSettingsSection(null); setKind("settings"); }}><NavIcon name="settings" />{t("Settings")}</button>
      <div className="sidebar-foot"><span className="profile-avatar"><NavIcon name="user" /></span><div><strong>{t("Local library")}</strong><span>{t("Stored on this device")}</span></div></div>
    </nav>
    <main className="library-main"><div className="shell-topbar"><span>{t("Library")} / {t(title)}</span><GlobalSearch profileId={profileId} onSelect={handleGlobalSearchSelection} /><NotificationCenter profileId={profileId} onNavigate={handleNotificationNavigation} /></div>{isCatalog && <><div className="catalog-period-tools">
      <label>{t("From")}<input type="date" value={start} onChange={event => { setStart(event.target.value); setPage(0); }} /></label>
      <label>{t("To")}<input type="date" value={end} onChange={event => { setEnd(event.target.value); setPage(0); }} /></label>
      </div>
      <section className="library-content"><header className="library-heading"><div><h1>{title}</h1><p>{kind === "history" ? "Browse and filter your listening records" : "Browse and search your listening history"}</p></div><div className="library-tools"><label className="search-field"><span aria-hidden="true">⌕</span><input aria-label={`${t("Search")} ${t(kind[0].toUpperCase() + kind.slice(1))}`} placeholder={`${t("Search")} ${t(kind[0].toUpperCase() + kind.slice(1))}…`} value={search} onChange={e => { setSearch(e.target.value); setPage(0); }}/></label>{kind === "history" ? <><label className="sort-select">{t("Status")}<select aria-label="Filter by status" value={status} onChange={e=>{setStatus(e.target.value);setPage(0)}}><option value="">{t("All")}</option><option value="CONFIRMED">{t("Confirmed")}</option><option value="ESTIMATED">{t("Estimated")}</option><option value="RECONCILED">{t("Reconciled")}</option></select></label><label className="sort-select">{t("Source")}<select aria-label="Filter by source" value={source} onChange={e=>{setSource(e.target.value);setPage(0)}}><option value="">{t("All")}</option><option value="SPOTIFY_EXTENDED_EXPORT">Spotify export</option><option value="SPOTIFY_BASIC_EXPORT">Spotify basic export</option><option value="LIVE_TRACKER">Live tracker</option></select></label><label className="sort-select">{t("Skipped")}<select aria-label="Filter by skipped" value={skippedFilter} onChange={e=>{setSkippedFilter(e.target.value);setPage(0)}}><option value="">{t("All")}</option><option value="yes">{t("Yes")}</option><option value="no">{t("No")}</option></select></label><label className="sort-select">{t("Shuffle")}<select aria-label="Filter by shuffle" value={shuffleFilter} onChange={e=>{setShuffleFilter(e.target.value);setPage(0)}}><option value="">{t("All")}</option><option value="yes">{t("Yes")}</option><option value="no">{t("No")}</option></select></label><label className="sort-select">{t("Offline")}<select aria-label="Filter by offline" value={offlineFilter} onChange={e=>{setOfflineFilter(e.target.value);setPage(0)}}><option value="">{t("All")}</option><option value="yes">{t("Yes")}</option><option value="no">{t("No")}</option></select></label><label className="sort-select">{t("Platform")}<select aria-label="Filter by platform" value={platform} onChange={e=>{setPlatform(e.target.value);setPage(0)}}><option value="">{t("All")}</option><option>{t("Android")}</option><option>{t("iOS")}</option><option>{t("Windows")}</option><option>{t("Web Player")}</option></select></label><label className="sort-select">{t("From")}<input type="date" value={start} onChange={e=>{setStart(e.target.value);setPage(0)}}/></label><label className="sort-select">{t("To")}<input type="date" value={end} onChange={e=>{setEnd(e.target.value);setPage(0)}}/></label></> : <label className="sort-select"><span>{t("Sort by")}</span><select aria-label="Sort library" value={sort} onChange={e => setSort(e.target.value)}><option value="listening">{t("Listening time")}</option><option value="plays">{t("Most played")}</option><option value="title">{t("Title")}</option><option value="first">{t("First played")}</option><option value="last">{t("Last played")}</option></select></label>}{kind === "history" && <button className="library-export" onClick={exportHistoryCsv}>{t("Export profile CSV")}</button>}{(kind === "artists" || kind === "albums") && <div className="view-mode-tools"><button aria-pressed={viewMode === "grid"} onClick={()=>setViewMode("grid")}>{t("Grid")}</button><button aria-pressed={viewMode === "list"} onClick={()=>setViewMode("list")}>{t("List")}</button></div>}</div></header>
        {exportMessage && <div className="library-export-status" role="status">{exportMessage}</div>}{result.isPending ? <div className="library-state" role="status">Loading your {kind}…</div> : result.isError ? <div className="library-state error-state"><strong>{t("Couldn’t load your library")}</strong><span>{result.error.message}</span><button onClick={() => result.refetch()}>{t("Try again")}</button></div> : result.data.length === 0 ? <div className="library-state"><strong>{search ? "No matches found" : `No ${kind} yet`}</strong><span>{search ? "Try a different search." : "Import your Spotify listening history to get started."}</span></div> : kind === "history" ? <div className="tracks-table-wrap"><table className="tracks-table history-table"><thead><tr><th>{t("Played at")}</th><th>{t("Track")}</th><th>Platform</th><th>{t("Duration")}</th><th>{t("Skipped")}</th><th>{t("Status")}</th><th>{t("Source")}</th><th>{t("Shuffle")}</th><th>{t("Offline")}</th></tr></thead><tbody>{result.data.map((item,index)=><Fragment key={item.streamId}>{(index===0 || new Date(result.data[index-1].endedAt!).toDateString()!==new Date(item.endedAt!).toDateString()) && <tr className="history-day-heading"><th colSpan={9}>{new Date(item.endedAt!).toLocaleDateString(undefined,{weekday:"long",year:"numeric",month:"long",day:"numeric"})}</th></tr>}<tr><td>{formatDateTime(item.endedAt!,timeFormat)}</td><td><div className="track-cell"><span className="track-thumb">{item.imageUrl ? <img src={item.imageUrl} alt="" loading="lazy" /> : <NavIcon name="music" />}</span><div><button className="catalog-detail-link" onClick={() => setSelectedItem(item)}>{item.title}</button><small>{item.artist ?? "Unknown artist"}</small></div></div></td><td>{item.platform ?? "Unknown"}</td><td>{Math.round(item.msPlayed!/1000)} sec</td><td>{item.skipped == null ? "—" : item.skipped ? "Yes" : "No"}</td><td>{item.status ? t(item.status) : "—"}</td><td>{item.source ?? "—"}</td><td>{item.shuffle == null ? "—" : item.shuffle ? "Yes" : "No"}</td><td>{item.offline == null ? "—" : item.offline ? "Yes" : "No"}</td></tr></Fragment>)}</tbody></table></div> : kind === "tracks" ? <TrackTable items={result.data} page={page} onSelect={setSelectedItem} /> : <div className={viewMode === "list" ? "media-grid media-list" : "media-grid"}>{result.data.map((item,index)=><button className={`media-card media-card-${kind}`} key={item.mediaId} onClick={()=>setSelectedItem(item)}><div className="media-cover">{item.imageUrl ? <img src={item.imageUrl} alt="" loading="lazy" /> : <NavIcon name={kind === "artists" ? "user" : kind === "albums" ? "albums" : "music"} />}<span className="media-rank">#{page*50+index+1}</span></div><strong title={item.title}>{item.title}</strong>{kind === "albums" && item.artist && <span>{item.artist}</span>}<em>{formatListening(item.listeningMs!,listeningUnit)}</em><small>{item.plays!.toLocaleString()} plays</small>{kind === "albums" && item.albumType && <small>{t(item.albumType[0].toUpperCase() + item.albumType.slice(1))}</small>}</button>)}</div>}
        {result.data && result.data.length > 0 && <div className="pagination"><span>Showing {page*50+1}–{page*50+result.data.length}</span><div><button disabled={page===0} onClick={()=>setPage(page-1)}>{t("Previous")}</button><button disabled={result.data.length<50} onClick={()=>setPage(page+1)}>{t("Next")}</button></div></div>}
      </section>
      </>}
      {selectedItem && <div className="catalog-detail-backdrop" role="presentation" onClick={() => setSelectedItem(null)}><section ref={catalogDialogRef} tabIndex={-1} className="catalog-detail-panel" role="dialog" aria-modal="true" aria-label={selectedItem.title} onClick={event => event.stopPropagation()}><button className="catalog-detail-close" onClick={() => setSelectedItem(null)} aria-label={t("Close")}>×</button><span className="eyebrow">{t(selectedItem.streamId ? "LISTENING RECORD DETAILS" : "TRACK OVERVIEW")}</span><h2>{selectedItem.title}</h2>{(selectedItem.artist || selectedItem.album) && <p>{[selectedItem.artist, selectedItem.album].filter(Boolean).join(" · ")}</p>}<div className="catalog-detail-tabs" role="tablist" aria-label={t("Detail sections")}>{(["overview","activity","playback","history"] as const).map(tab=><button key={tab} role="tab" aria-selected={detailTab===tab} onClick={()=>setDetailTab(tab)}>{t(tab[0].toUpperCase()+tab.slice(1))}</button>)}</div>{detailTab === "overview" && <div className="catalog-detail-stats" role="tabpanel"><span>{t("Plays")}<strong>{selectedItem.plays?.toLocaleString() ?? "—"}</strong></span><span>{t("Listening time")}<strong>{formatListening(selectedItem.listeningMs ?? 0, listeningUnit)}</strong></span></div>}{detailTab === "activity" && <div className="catalog-detail-stats" role="tabpanel"><span>{t("First played")}<strong>{selectedItem.firstPlayed ? new Date(selectedItem.firstPlayed).toLocaleDateString() : "—"}</strong></span><span>{t("Last played")}<strong>{selectedItem.lastPlayed ? new Date(selectedItem.lastPlayed).toLocaleDateString() : "—"}</strong></span><span>{t("Listening days")}<strong>{selectedItem.listeningDays?.toLocaleString() ?? "—"}</strong></span></div>}{detailTab === "playback" && <div className="catalog-detail-stats" role="tabpanel"><span>{t("Average duration")}<strong>{selectedItem.averageMs == null ? "—" : `${Math.round(selectedItem.averageMs / 1000)}s`}</strong></span><span>{t("Skip rate")}<strong>{selectedItem.skipRatePercent == null ? "—" : `${selectedItem.skipRatePercent}%`}</strong></span></div>}{detailTab === "history" && <div className="catalog-detail-stats" role="tabpanel">{selectedItem.streamId ? <><span>{t("Source")}<strong>{selectedItem.source ?? "—"}</strong></span><span>{t("Status")}<strong>{selectedItem.status ?? "—"}</strong></span><span>{t("Platform")}<strong>{selectedItem.platform ?? "—"}</strong></span><span>{t("Skipped")}<strong>{selectedItem.skipped == null ? "—" : selectedItem.skipped ? t("Yes") : t("No")}</strong></span><span>{t("Shuffle")}<strong>{selectedItem.shuffle == null ? "—" : selectedItem.shuffle ? t("Yes") : t("No")}</strong></span><span>{t("Offline")}<strong>{selectedItem.offline == null ? "—" : selectedItem.offline ? t("Yes") : t("No")}</strong></span><span>{t("Reconciliation")}<strong>{selectedItem.reconciliation ?? t("No reconciliation record")}</strong></span></> : <button onClick={()=>{setSearch(selectedItem.title);setKind("history");setSelectedItem(null);setPage(0)}}>{t("Open matching history from the actions below")}</button>}</div>}<div className="catalog-detail-stats">{selectedItem.streamId && <><span>{t("Played at")}<strong>{selectedItem.endedAt ? formatDateTime(selectedItem.endedAt, timeFormat) : "—"}</strong></span><span>{t("Source")}<strong>{selectedItem.source ?? "—"}</strong></span><span>{t("Status")}<strong>{selectedItem.status ?? "—"}</strong></span><span>{t("Platform")}<strong>{selectedItem.platform ?? "—"}</strong></span><span>{t("Skipped")}<strong>{selectedItem.skipped == null ? "—" : selectedItem.skipped ? t("Yes") : t("No")}</strong></span><span>{t("Shuffle")}<strong>{selectedItem.shuffle == null ? "—" : selectedItem.shuffle ? t("Yes") : t("No")}</strong></span><span>{t("Offline")}<strong>{selectedItem.offline == null ? "—" : selectedItem.offline ? t("Yes") : t("No")}</strong></span><span>{t("Reconciliation")}<strong>{selectedItem.reconciliation ?? t("No reconciliation record")}</strong></span></>}</div><div className="catalog-detail-actions"><button onClick={exportHistoryCsv}>{t("Export profile CSV")}</button><button onClick={() => { setKind("history"); setSearch(selectedItem.title); setPage(0); setSelectedItem(null); }}>{t("History")}</button>{selectedItem.spotifyUri?.startsWith("spotify:track:") && <a href={`https://open.spotify.com/track/${selectedItem.spotifyUri.slice("spotify:track:".length)}`} target="_blank" rel="noreferrer">{t("Open in Spotify")}</a>}</div></section></div>}
      {kind === "overview" && <Overview profileId={profileId} preferences={appearanceOptions} nowPlaying={trackerState === "PLAYING" || trackerState === "PAUSED" ? nowPlaying : ""} nowPlayingProgress={nowPlayingProgress} />}
      {kind === "analytics" && <Analytics profileId={profileId} view={analyticsView} onViewChange={setAnalyticsView} />}
      {(kind === "data" || kind === "settings") && <DataManagement page={kind} profileId={profileId} onProfileChange={(id) => { setProfileId(id); localStorage.setItem("active-profile-id", id); }} theme={theme} appearanceOptions={appearanceOptions} onAppearanceChange={onAppearanceChange} onThemeChange={onThemeChange} globalAction={globalAction} settingsSection={settingsSection} onGlobalActionHandled={() => setGlobalAction(null)} />}
      {kind === "replay" && <Replay profileId={profileId} />}
      <div className="status-bar" role="status">
        <div className="status-now"><span className="track-thumb">{nowPlayingImage ? <img src={nowPlayingImage} alt="" /> : <NavIcon name="music" />}</span><div><strong>{trackerState === "PLAYING" || trackerState === "PAUSED" ? nowPlaying : trackerState === "DISABLED" ? t("Spotify is not connected") : t(trackerState)}</strong><small>{trackerState === "PLAYING" ? t("Playing") + (nowPlayingProgress ? ` · ${formatClock(nowPlayingProgress[0])} / ${formatClock(nowPlayingProgress[1])}` : "") : trackerState === "PAUSED" ? t("Paused") : t("Connect your account to see what is playing and track new listening.")}</small></div></div>
        {trackerState === "DISABLED" && <button className="status-connect" onClick={() => setKind("settings")}>{t("Connect Spotify")}</button>}
        <span className="offline-pill"><i className={trackerState === "DISABLED" ? "off" : ""}/>{trackerState === "DISABLED" ? t("Tracking off") : t("Tracking")}</span>
      </div>
    </main>
  </div>;
}


type TrackColumn = "rank" | "title" | "album" | "plays" | "time" | "average" | "skip" | "first" | "last";
const TRACK_COLUMNS: { key: TrackColumn; label: string }[] = [
  {key:"rank",label:"#"},{key:"title",label:"Track"},{key:"album",label:"Album"},{key:"plays",label:"Plays"},
  {key:"time",label:"Listening time"},{key:"average",label:"Average duration"},{key:"skip",label:"Skip rate"},
  {key:"first",label:"First played"},{key:"last",label:"Last played"},
];
function TrackTable({items,page,onSelect}:{items:Item[];page:number;onSelect:(item:Item)=>void}) {
  const {t}=useI18n();
  const { listeningUnit } = usePreferences();
  const defaults=TRACK_COLUMNS.map(column=>column.key);
  const [visible,setVisible]=useState<TrackColumn[]>(()=>{
    try { const stored: unknown=JSON.parse(localStorage.getItem("library-columns")??"null"); return Array.isArray(stored)?stored.filter((key):key is TrackColumn=>TRACK_COLUMNS.some(column=>column.key===key)):defaults; } catch { return defaults; }
  });
  const [open,setOpen]=useState(false);
  const toggle=(key:TrackColumn,checked:boolean)=>{const next=checked?[...visible,key]:visible.filter(column=>column!==key);setVisible(next);localStorage.setItem("library-columns",JSON.stringify(next));};
  return <><div className="column-tools"><button onClick={()=>setOpen(value=>!value)} aria-expanded={open}>{t("Columns")}</button>{open&&<fieldset><legend>{t("Visible columns")}</legend>{TRACK_COLUMNS.map(column=><label key={column.key}><input type="checkbox" checked={visible.includes(column.key)} onChange={event=>toggle(column.key,event.target.checked)}/>{t(column.label)}</label>)}</fieldset>}</div><div className="tracks-table-wrap"><table className="tracks-table"><thead><tr>{TRACK_COLUMNS.filter(column=>visible.includes(column.key)).map(column=><th key={column.key} className={column.key==="album"?"text-col":undefined}>{t(column.label)}</th>)}</tr></thead><tbody>{items.map((item,index)=><tr key={item.mediaId}>{visible.includes("rank")&&<td>{page*50+index+1}</td>}{visible.includes("title")&&<td><div className="track-cell"><span className="track-thumb">{item.imageUrl ? <img src={item.imageUrl} alt="" loading="lazy" /> : <NavIcon name="music" />}</span><div><button className="catalog-detail-link" onClick={()=>onSelect(item)}>{item.title}</button><small>{item.artist??"Unknown artist"}</small></div></div></td>}{visible.includes("album")&&<td className="text-col">{item.album??"—"}</td>}{visible.includes("plays")&&<td>{item.plays?.toLocaleString()??"—"}</td>}{visible.includes("time")&&<td>{item.listeningMs==null?"—":formatListening(item.listeningMs,listeningUnit)}</td>}{visible.includes("average")&&<td>{item.averageMs==null?"—":`${Math.round(item.averageMs/1000)} sec`}</td>}{visible.includes("skip")&&<td>{item.skipRatePercent==null?"—":`${item.skipRatePercent}%`}</td>}{visible.includes("first")&&<td>{item.firstPlayed?new Date(item.firstPlayed).toLocaleDateString():"—"}</td>}{visible.includes("last")&&<td>{item.lastPlayed?new Date(item.lastPlayed).toLocaleDateString():"—"}</td>}</tr>)}</tbody></table></div></>;
}
