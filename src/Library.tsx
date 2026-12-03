import { useMemo, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { invoke, isTauri } from "@tauri-apps/api/core";

type Kind = "tracks" | "artists" | "albums" | "history";
type Item = { mediaId?: number; streamId?: number; title: string; plays?: number; listeningMs?: number; endedAt?: string; artist?: string | null; msPlayed?: number; platform?: string | null; skipped?: boolean | null };

function endOfSelectedDayExclusive(date: string) {
  if (!date) return null;
  const exclusive = new Date(`${date}T00:00:00Z`);
  exclusive.setUTCDate(exclusive.getUTCDate() + 1);
  return exclusive.toISOString();
}

export default function Library() {
  const [kind, setKind] = useState<Kind>("tracks");
  const [search, setSearch] = useState("");
  const [sort, setSort] = useState("listening");
  const [platform, setPlatform] = useState("");
  const [start, setStart] = useState("");
  const [end, setEnd] = useState("");
  const [page, setPage] = useState(0);
  const key = useMemo(() => ["library", kind, search, sort, platform, start, end, page], [kind, search, sort, platform, start, end, page]);
  const result = useQuery({
    queryKey: key,
    queryFn: () => {
      if (!isTauri()) throw new Error("Open SpotLifetime to browse the local library.");
      if (kind === "history") return invoke<Item[]>("get_history_page", { profileId: "default", search, platform: platform || null, startInclusive: start ? `${start}T00:00:00Z` : null, endExclusive: endOfSelectedDayExclusive(end), newestFirst: true, limit: 50, offset: page * 50 });
      return invoke<Item[]>("search_library", { profileId: "default", kind, search, orderBy: sort, limit: 50, offset: page * 50 });
    },
  });
  const title = kind === "history" ? "Listening History" : kind[0].toUpperCase() + kind.slice(1);
  return <div className="app-shell">
    <aside className="sidebar"><div className="shell-brand"><span className="brand-mark">♫</span> SpotLifetime</div>
      <div className="nav-label">YOUR LIBRARY</div>
      {(["tracks", "artists", "albums", "history"] as const).map(item => <button key={item} className={`nav-item ${kind === item ? "active" : ""}`} onClick={() => { setKind(item); setPage(0); }}><span aria-hidden="true">{item === "tracks" ? "♫" : item === "artists" ? "◉" : item === "albums" ? "▣" : "◷"}</span>{item === "history" ? "History" : item[0].toUpperCase() + item.slice(1)}</button>)}
      <div className="sidebar-foot">Local library<br/><span>Stored on this device</span></div>
    </aside>
    <main className="library-main"><div className="shell-topbar"><span>Library / {title}</span><span className="offline-pill"><i/> Offline</span></div>
      <section className="library-content"><header className="library-heading"><div><h1>{title}</h1><p>{kind === "history" ? "Browse and filter your listening records" : "Browse and search your listening history"}</p></div><div className="library-tools"><label className="search-field"><span aria-hidden="true">⌕</span><input aria-label={`Search ${kind}`} placeholder={`Search ${kind.toLowerCase()}…`} value={search} onChange={e => { setSearch(e.target.value); setPage(0); }}/></label>{kind === "history" ? <><label className="sort-select">Platform <select aria-label="Filter by platform" value={platform} onChange={e=>{setPlatform(e.target.value);setPage(0)}}><option value="">All</option><option>Android</option><option>iOS</option><option>Windows</option><option>Web Player</option></select></label><label className="sort-select">From <input type="date" value={start} onChange={e=>{setStart(e.target.value);setPage(0)}}/></label><label className="sort-select">To <input type="date" value={end} onChange={e=>{setEnd(e.target.value);setPage(0)}}/></label></> : <label className="sort-select"><span>Sort by</span><select aria-label="Sort library" value={sort} onChange={e => setSort(e.target.value)}><option value="listening">Listening time</option><option value="plays">Most played</option><option value="title">Title</option></select></label>}</div></header>
        {result.isPending ? <div className="library-state" role="status">Loading your {kind}…</div> : result.isError ? <div className="library-state error-state"><strong>Couldn’t load your library</strong><span>{result.error.message}</span><button onClick={() => result.refetch()}>Try again</button></div> : result.data.length === 0 ? <div className="library-state"><strong>{search ? "No matches found" : `No ${kind} yet`}</strong><span>{search ? "Try a different search." : "Import your Spotify listening history to get started."}</span></div> : kind === "history" ? <div className="tracks-table-wrap"><table className="tracks-table history-table"><thead><tr><th>Played at</th><th>Track</th><th>Platform</th><th>Duration</th><th>Skipped</th></tr></thead><tbody>{result.data.map(item=><tr key={item.streamId}><td>{new Date(item.endedAt!).toLocaleString()}</td><td><strong>{item.title}</strong><small>{item.artist ?? "Unknown artist"}</small></td><td>{item.platform ?? "Unknown"}</td><td>{Math.round(item.msPlayed!/1000)} sec</td><td>{item.skipped == null ? "—" : item.skipped ? "Yes" : "No"}</td></tr>)}</tbody></table></div> : kind === "tracks" ? <div className="tracks-table-wrap"><table className="tracks-table"><thead><tr><th>#</th><th>Track</th><th>Plays</th><th>Listening time</th></tr></thead><tbody>{result.data.map((item,i)=><tr key={item.mediaId}><td>{page*50+i+1}</td><td><span className="track-icon">♫</span><strong>{item.title}</strong></td><td>{item.plays!.toLocaleString()}</td><td>{Math.round(item.listeningMs!/60000).toLocaleString()} min</td></tr>)}</tbody></table></div> : <div className="media-grid">{result.data.map(item=><article className="media-card" key={item.mediaId}><div className="media-cover">{kind === "artists" ? "◉" : "♫"}</div><strong title={item.title}>{item.title}</strong><span>{item.plays!.toLocaleString()} plays</span><small>{Math.round(item.listeningMs!/60000).toLocaleString()} min</small></article>)}</div>}
        {result.data && result.data.length > 0 && <div className="pagination"><span>Showing {page*50+1}–{page*50+result.data.length}</span><div><button disabled={page===0} onClick={()=>setPage(page-1)}>Previous</button><button disabled={result.data.length<50} onClick={()=>setPage(page+1)}>Next</button></div></div>}
      </section>
    </main>
  </div>;
}
