import { useEffect, useMemo, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { useI18n } from "./i18n";
import { NavIcon } from "./NavIcon";
import { useDialogFocus } from "./useDialogFocus";
import "./global-search.css";

type CatalogKind = "tracks" | "artists" | "albums";
type PageKind = "overview" | "history" | "analytics" | "replay" | "data" | "settings";
type SettingsSection = "appearance";
type CatalogItem = { mediaId: number; title: string; plays: number; artist: string | null; album: string | null };
type CatalogResult = { type: "catalog"; kind: CatalogKind; id: number; title: string; detail: string };
type PageResult = { type: "page"; kind: PageKind; title: string; detail: string; settingsSection?: SettingsSection };
type ActionResult = { type: "action"; action: "import" | "export"; title: string; detail: string };
type SearchResult = CatalogResult | PageResult | ActionResult;
export type GlobalSearchResult = SearchResult;

type GlobalSearchProps = {
  profileId: string;
  onSelect: (result: SearchResult, query: string) => void;
};

type SearchGroup = { key: string; title: string; results: SearchResult[] };

const CATALOG_KINDS: CatalogKind[] = ["tracks", "artists", "albums"];
const MAX_RECENT_SEARCHES = 8;
const SEARCH_DEBOUNCE_MS = 180;

function readRecentSearches(profileId: string): string[] {
  try {
    const value: unknown = JSON.parse(localStorage.getItem(`global-search-history:${profileId}`) ?? "[]");
    return Array.isArray(value) ? value.filter((item): item is string => typeof item === "string").slice(0, MAX_RECENT_SEARCHES) : [];
  } catch {
    return [];
  }
}

function matchesQuery(query: string, ...values: string[]): boolean {
  const normalizedQuery = query.trim().toLocaleLowerCase();
  return normalizedQuery.length > 0 && values.some(value => value.toLocaleLowerCase().includes(normalizedQuery));
}

export function GlobalSearch({ profileId, onSelect }: GlobalSearchProps) {
  const { t } = useI18n();
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [debouncedQuery, setDebouncedQuery] = useState("");
  const [selectedIndex, setSelectedIndex] = useState(0);
  const [recentSearches, setRecentSearches] = useState(() => readRecentSearches(profileId));
  const dialogRef = useDialogFocus<HTMLElement>(() => setOpen(false), open);
  const queryKey = query.trim();

  useEffect(() => {
    const timeout = window.setTimeout(() => setDebouncedQuery(query.trim()), SEARCH_DEBOUNCE_MS);
    return () => window.clearTimeout(timeout);
  }, [query]);

  useEffect(() => {
    setRecentSearches(readRecentSearches(profileId));
  }, [profileId]);

  useEffect(() => {
    const onShortcut = (event: KeyboardEvent) => {
      if (event.defaultPrevented || !(event.ctrlKey || event.metaKey) || event.key.toLowerCase() !== "k") return;
      event.preventDefault();
      setOpen(current => !current);
      setQuery("");
      setDebouncedQuery("");
      setSelectedIndex(0);
    };
    window.addEventListener("keydown", onShortcut);
    return () => window.removeEventListener("keydown", onShortcut);
  }, []);

  const catalog = useQuery({
    queryKey: ["global-search", profileId, debouncedQuery],
    enabled: open && debouncedQuery.length > 0,
    staleTime: 30_000,
    queryFn: async () => {
      if (!isTauri()) throw new Error(t("Open SpotLifetime to search your local library."));
      const groups = await Promise.all(CATALOG_KINDS.map(kind => invoke<CatalogItem[]>("get_catalog_page", {
        profileId,
        kind,
        search: debouncedQuery,
        orderBy: "plays",
        startInclusive: null,
        endExclusive: null,
        limit: 5,
        offset: 0,
      })));
      return { tracks: groups[0] ?? [], artists: groups[1] ?? [], albums: groups[2] ?? [] };
    },
  });

  const results = useMemo<SearchGroup[]>(() => {
    if (!queryKey) return [];
    const items = catalog.data;
    const group = (kind: CatalogKind, title: string): SearchGroup => ({
      key: kind,
      title,
      results: (items?.[kind] ?? []).map(item => ({
        type: "catalog",
        kind,
        id: item.mediaId,
        title: item.title,
        detail: kind === "tracks" ? item.artist ?? item.album ?? t("Track") : `${item.plays.toLocaleString()} ${t("plays")}`,
      })),
    });
    const allPages: PageResult[] = [
      { type: "page", kind: "overview", title: t("Overview"), detail: t("Listening Overview") },
      { type: "page", kind: "history", title: t("History"), detail: t("Listening History") },
      { type: "page", kind: "analytics", title: t("Analytics"), detail: t("Listening Analytics") },
      { type: "page", kind: "replay", title: t("Replay"), detail: t("Listening recap") },
      { type: "page", kind: "settings", title: t("Settings"), detail: t("Profiles & privacy") },
    ];
    const pages = allPages.filter(item => matchesQuery(queryKey, item.title, item.detail));
    const allSettings: PageResult[] = [
      { type: "page", kind: "settings", title: t("Appearance"), detail: t("Appearance settings"), settingsSection: "appearance" },
      { type: "page", kind: "data", title: t("Profiles & privacy"), detail: t("Local data and privacy settings") },
    ];
    const settings = allSettings.filter(item => matchesQuery(queryKey, item.title, item.detail));
    const allActions: ActionResult[] = [
      { type: "action", action: "import", title: t("Import listening history"), detail: t("Choose Spotify history files") },
      { type: "action", action: "export", title: t("Export listening history"), detail: t("Configure history export") },
    ];
    const actions = allActions.filter(item => matchesQuery(queryKey, item.title, item.detail));
    return [
      group("tracks", t("Tracks")),
      group("artists", t("Artists")),
      group("albums", t("Albums")),
      { key: "pages", title: t("Pages"), results: pages },
      { key: "settings", title: t("Settings"), results: settings },
      { key: "actions", title: t("Actions"), results: actions },
    ].filter(item => item.results.length > 0);
  }, [catalog.data, queryKey, t]);

  const flatResults = useMemo(() => results.flatMap(group => group.results), [results]);
  useEffect(() => setSelectedIndex(0), [queryKey, flatResults.length]);

  function rememberSearch(value: string) {
    const normalized = value.trim();
    if (!normalized) return;
    const next = [normalized, ...readRecentSearches(profileId).filter(item => item !== normalized)].slice(0, MAX_RECENT_SEARCHES);
    localStorage.setItem(`global-search-history:${profileId}`, JSON.stringify(next));
    setRecentSearches(next);
  }

  function selectResult(result: SearchResult) {
    rememberSearch(query);
    setOpen(false);
    onSelect(result, query.trim());
  }

  function onDialogKeyDown(event: React.KeyboardEvent<HTMLElement>) {
    if (event.key === "ArrowDown" && flatResults.length > 0) {
      event.preventDefault();
      setSelectedIndex(current => (current + 1) % flatResults.length);
    } else if (event.key === "ArrowUp" && flatResults.length > 0) {
      event.preventDefault();
      setSelectedIndex(current => (current - 1 + flatResults.length) % flatResults.length);
    } else if (event.key === "Enter" && flatResults[selectedIndex]) {
      event.preventDefault();
      selectResult(flatResults[selectedIndex]);
    }
  }

  function clearRecentSearches() {
    localStorage.removeItem(`global-search-history:${profileId}`);
    setRecentSearches([]);
  }

  return <>
    <button type="button" className="global-search-trigger" aria-label={t("Search everything (Ctrl+K)")} title={t("Search everything (Ctrl+K)")} onClick={() => { setOpen(true); setQuery(""); setDebouncedQuery(""); }}>
      <NavIcon name="search" /><span className="global-search-placeholder">{t("Search anything...")}</span><kbd>Ctrl+K</kbd>
    </button>
    {open && <div className="global-search-backdrop" onMouseDown={event => { if (event.target === event.currentTarget) setOpen(false); }}>
      <section ref={dialogRef} tabIndex={-1} className="global-search-dialog" role="dialog" aria-modal="true" aria-label={t("Global search")} onKeyDown={onDialogKeyDown}>
        <div className="global-search-input-row"><span aria-hidden="true">⌕</span><input autoComplete="off" role="combobox" aria-label={t("Search everything")} aria-autocomplete="list" aria-controls="global-search-results" aria-expanded="true" aria-activedescendant={flatResults.length ? `global-search-option-${selectedIndex}` : undefined} placeholder={t("Search tracks, artists, albums, pages, settings, and actions")} value={query} onChange={event => setQuery(event.target.value)} /><kbd>ESC</kbd></div>
        <div id="global-search-results" className="global-search-results" role={queryKey ? "listbox" : "region"} aria-label={t("Search results")}>
          {!queryKey ? <section className="global-search-section"><div className="global-search-section-heading">{t("Recent searches")}{recentSearches.length > 0 && <button type="button" onClick={clearRecentSearches}>{t("Clear")}</button>}</div>{recentSearches.length > 0 ? recentSearches.map(value => <button type="button" className="global-search-recent" key={value} onClick={() => setQuery(value)}><span aria-hidden="true">↻</span><span>{value}</span></button>) : <p className="global-search-empty">{t("Type to search your local library, pages, and settings.")}</p>}</section>
            : <>
              {catalog.isPending && <p className="global-search-empty" role="status">{t("Searching…")}</p>}
              {catalog.isError && <p className="global-search-error" role="alert">{t("Couldn’t search your local library.")}</p>}
              {results.map(group => <section className="global-search-section" key={group.key} role="group" aria-label={group.title}><div className="global-search-section-heading">{group.title}</div>{group.results.map(result => {
                const index = flatResults.indexOf(result);
                const icon = result.type === "catalog" ? result.kind === "tracks" ? "♫" : result.kind === "artists" ? "♙" : "◎" : result.type === "action" ? "↗" : "▤";
                return <button type="button" tabIndex={-1} role="option" aria-selected={index === selectedIndex} id={`global-search-option-${index}`} className={`global-search-result ${index === selectedIndex ? "selected" : ""}`} key={`${result.type}-${result.type === "catalog" ? `${result.kind}-${result.id}` : result.title}`} onMouseEnter={() => setSelectedIndex(index)} onClick={() => selectResult(result)}><span className="global-search-icon" aria-hidden="true">{icon}</span><strong>{result.title}</strong><span className="global-search-detail">{result.detail}</span></button>;
              })}</section>)}
              {flatResults.length === 0 && !catalog.isPending && <p className="global-search-empty" role="status" aria-live="polite">{t("No results found.")}</p>}
              <span className="global-search-sr-only" role="status" aria-live="polite">{t("Search result count")}: {flatResults.length}</span>
            </>}
        </div>
        <footer className="global-search-hints"><span>↑ ↓ {t("Navigate")}</span><span>↵ {t("Select")}</span><span>ESC {t("Close")}</span></footer>
      </section>
    </div>}
  </>;
}
