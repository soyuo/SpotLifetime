import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import Library from "./Library";
import { PreferencesContext } from "./preferences";
import { SpotifyContext } from "./spotify";
import { LanguageContext, isAppLanguage, translate, type AppLanguage, useI18n } from "./i18n";
import { appearanceThemes, isAppearanceTheme, resolveTheme, type AppearanceTheme } from "./theme";
import { readAppearance } from "./appearance";
const bars = [28, 56, 88, 120, 72, 104, 44, 80, 36];

function PrimaryButton({ children, onClick }: { children: React.ReactNode; onClick: () => void }) {
  return <button className="primary" type="button" onClick={onClick}>{children}</button>;
}

function StepProgress({ step, count }: { step: number; count: number }) {
  const { t } = useI18n();
  return <div className="progress"><span>{t("STEP")} {step + 1} {t("OF")} {count}</span><div className="dots" role="progressbar" aria-label={t("Onboarding progress")} aria-valuemin={1} aria-valuemax={count} aria-valuenow={step + 1}>{Array.from({ length: count }, (_, i) => <i key={i} className={i === step ? "active" : ""} />)}</div></div>;
}

function App() {
  const [step, setStep] = useState(0);
  const [language, setLanguage] = useState<AppLanguage>(() => localStorage.getItem("language") === "ko" ? "ko" : "en");
  const [showLibrary, setShowLibrary] = useState(false);
  const [openSettingsSignal, setOpenSettingsSignal] = useState(0);
  const [status, setStatus] = useState("");
  const [spotifyClientId, setSpotifyClientId] = useState(() => localStorage.getItem("spotify-client-id") ?? "");
  const [spotifyBusy, setSpotifyBusy] = useState(false);
  const [trackingEnabled, setTrackingEnabled] = useState(() => localStorage.getItem("spotify-live-tracking") === "true");
  const [spotifyPlayback, setSpotifyPlayback] = useState<{ state: string; isPlaying: boolean; title: string | null; artist: string | null; imageUrl: string | null; progressMs: number | null; durationMs: number | null } | null>(null);
  const playbackSampledAt = useRef(0);
  const [, setClockTick] = useState(0);
  const [taskId, setTaskId] = useState<string | null>(null);
  const [progress, setProgress] = useState(0);
  const [theme, setTheme] = useState<AppearanceTheme>(() => {
    const savedTheme = localStorage.getItem("appearance");
    return savedTheme && isAppearanceTheme(savedTheme) ? savedTheme : "dark";
  });
  const [appearanceOptions, setAppearanceOptions] = useState(readAppearance);
  useLayoutEffect(() => {
    const root = document.documentElement;
    root.dataset.accent = appearanceOptions.accent;
    root.dataset.density = appearanceOptions.density;
    root.dataset.covers = appearanceOptions.albumCovers ? "visible" : "hidden";
    root.dataset.reducedMotion = String(appearanceOptions.reducedMotion || window.matchMedia("(prefers-reduced-motion: reduce)").matches);
    root.style.setProperty("--app-scale", String(appearanceOptions.scale / 100));
  }, [appearanceOptions]);
  useEffect(() => {
    const motion = window.matchMedia("(prefers-reduced-motion: reduce)");
    const update = () => { document.documentElement.dataset.reducedMotion = String(appearanceOptions.reducedMotion || motion.matches); };
    motion.addEventListener("change", update);
    return () => motion.removeEventListener("change", update);
  }, [appearanceOptions.reducedMotion]);
  const changeAppearanceOptions = (next: typeof appearanceOptions) => {
    setAppearanceOptions(next);
    localStorage.setItem("appearance-options", JSON.stringify(next));
    if (isTauri()) void invoke("set_app_setting", { key: "appearance-options", value: JSON.stringify(next) }).catch(error => setStatus(String(error)));
  };
  const [timeFormat, setTimeFormat] = useState(() => localStorage.getItem("time-format") ?? "24h");
  const [timeUnit, setTimeUnit] = useState(() => localStorage.getItem("listening-unit") ?? "hours");
  const [importResult, setImportResult] = useState<{ inserted: number; errors: number } | null>(null);
  const resolvedTheme = resolveTheme(theme, window.matchMedia("(prefers-color-scheme: light)").matches);
  useLayoutEffect(() => {
    document.documentElement.dataset.theme = resolvedTheme;
    document.documentElement.style.colorScheme = resolvedTheme;
  }, [resolvedTheme]);
  useEffect(() => {
    if (theme !== "system") return;
    const media = window.matchMedia("(prefers-color-scheme: light)");
    const updateTheme = () => {
      const next = media.matches ? "light" : "dark";
      document.documentElement.dataset.theme = next;
      document.documentElement.style.colorScheme = next;
    };
    media.addEventListener("change", updateTheme);
    return () => media.removeEventListener("change", updateTheme);
  }, [theme]);
  useEffect(() => {
    if (!isTauri()) return;
    void invoke<{ theme: string; timeFormat: string; listeningUnit: string; language: string; spotifyClientId: string; spotifyLiveTracking: boolean; onboardingComplete: boolean; appearanceOptions: string }>("get_app_settings").then(settings => {
      setShowLibrary(settings.onboardingComplete);
      if (isAppearanceTheme(settings.theme)) setTheme(settings.theme);
      setTimeFormat(settings.timeFormat);
      setTimeUnit(settings.listeningUnit);
      setSpotifyClientId(settings.spotifyClientId);
      setTrackingEnabled(settings.spotifyLiveTracking);
      const savedLanguage: AppLanguage = settings.language === "ko" ? "ko" : "en";
      setLanguage(savedLanguage);
      localStorage.setItem("language", savedLanguage);
      localStorage.setItem("appearance", settings.theme);
      localStorage.setItem("appearance-options", settings.appearanceOptions);
      setAppearanceOptions(readAppearance());
      const savedAppearance = localStorage.getItem("appearance-options");
      if (savedAppearance) {
        try { const parsed: unknown = JSON.parse(savedAppearance); if (typeof parsed === "object" && parsed !== null) { localStorage.setItem("appearance-options", savedAppearance); setAppearanceOptions(readAppearance()); } } catch { /* keep safe defaults */ }
      }
      localStorage.setItem("time-format", settings.timeFormat);
      localStorage.setItem("listening-unit", settings.listeningUnit);
      localStorage.setItem("spotify-client-id", settings.spotifyClientId);
      localStorage.setItem("spotify-live-tracking", String(settings.spotifyLiveTracking));
    }).catch(error => setStatus(String(error)));
  }, []);
  useEffect(() => {
    if (!isTauri()) return;
    let unlisten: (() => void)[] = [];
    void Promise.all([
      listen("tray-toggle-tracking", () => setTrackingEnabled(current => {
        const next = !current;
        persistSetting("spotify-live-tracking", String(next));
        return next;
      })),
      listen("tray-import", () => { setShowLibrary(false); setStep(2); }),
      listen("tray-open-settings", () => { setShowLibrary(true); setOpenSettingsSignal(value => value + 1); }),
    ]).then(listeners => { unlisten = listeners; });
    return () => unlisten.forEach(stop => stop());
  }, []);
  useEffect(() => {
    const onShortcut = (event: KeyboardEvent) => {
      if (!(event.ctrlKey || event.metaKey)) return;
      if (event.key.toLowerCase() === "o") {
        event.preventDefault();
        setShowLibrary(false);
        setStep(2);
      } else if (event.key === ",") {
        event.preventDefault();
        setShowLibrary(true);
        setOpenSettingsSignal(value => value + 1);
      } else if (event.key.toLowerCase() === "q") {
        event.preventDefault();
        if (isTauri()) void invoke("quit_app");
      }
    };
    window.addEventListener("keydown", onShortcut);
    return () => window.removeEventListener("keydown", onShortcut);
  }, []);
  const finishOnboarding = async () => {
    const saved = await persistSetting("onboarding-complete", "true");
    if (saved) setShowLibrary(true);
  };
  const persistSetting = async (key: string, value: string): Promise<boolean> => {
    localStorage.setItem(key === "theme" ? "appearance" : key, value);
    if (!isTauri()) return true;
    try {
      await invoke("set_app_setting", { key, value });
      return true;
    } catch (error) {
      setStatus(String(error));
      return false;
    }
  };
  const changeLanguage = (next: AppLanguage) => {
    setLanguage(next);
    persistSetting("language", next);
  };
  const t = (text: string) => translate(language, text);
  const languageContext = { language, changeLanguage };
  useEffect(() => {
    if (!isTauri()) return;
    let unlisten: (() => void) | undefined;
    listen<{ phase: string; total: number | null; inserted: number | null; errors: number | null }>("import-progress", ({ payload }) => {
      if (payload.phase === "validating") setStatus("Validating the selected history…");
      if (payload.phase === "completed") setProgress(100);
      if (payload.phase === "failed") setStatus("Import failed. Check that this is a valid Spotify history JSON file.");
      if (payload.phase === "completed" && payload.total !== null) setStatus(`Import complete: ${payload.inserted ?? 0} saved, ${payload.errors ?? 0} invalid rows skipped.`);
    }).then(value => { unlisten = value; });
    return () => unlisten?.();
  }, []);
  const steps = [
    { title: ["Your music.", "Your lifetime."], description: "Discover your entire Spotify listening history, beyond the limits of a single year. Everything in one place, on your own device.", action: "Get Started" },
    { title: ["Make it", "feel like yours."], description: "Choose the appearance that feels right. You can change it any time in settings.", action: "Continue" },
    { title: ["Bring your", "listening history."], description: "Import your Spotify Extended Streaming History JSON files. Your data stays on this device.", action: "Choose history file" },
    { title: ["Importing your", "history."], description: "Your files are validated, normalized, checked for duplicates, and saved locally.", action: "Continue" },
    { title: ["Your history is", "ready to explore."], description: "Your listening history has been added to your local library.", action: "Continue" },
    { title: ["Track new listening", "with Spotify."], description: "Connect your Spotify account to track new listening. This step is optional.", action: "Skip for now" },
    { title: ["You're all set."], description: "Your private listening history is ready on this device.", action: "Open SpotLifetime" },
  ];
  const current = steps[step];

  async function connectSpotify() {
    if (!isTauri() || !spotifyClientId.trim()) {
      setStatus("Enter your Spotify app client ID in the desktop app.");
      return;
    }
    setSpotifyBusy(true);
    setStatus("Waiting for Spotify authorization…");
    try {
      await invoke("connect_spotify", { clientId: spotifyClientId.trim(), profileId: localStorage.getItem("active-profile-id") ?? "default" });
      setStatus("Spotify connected. Live listening capture is not enabled yet.");
    } catch (error) {
      setStatus(String(error));
    } finally {
      setSpotifyBusy(false);
    }
  }

  function disconnectSpotify() {
    invoke("disconnect_spotify", { profileId: localStorage.getItem("active-profile-id") ?? "default" }).then(() => setStatus("Spotify disconnected; saved tokens removed."), (error) => setStatus(String(error)));
  }

  async function checkSpotifyPlayback() {
    try {
      const playback = await invoke<{ state: string; isPlaying: boolean; title: string | null; artist: string | null; imageUrl: string | null; progressMs: number | null; durationMs: number | null } | null>("get_spotify_playback", { clientId: spotifyClientId.trim(), profileId: localStorage.getItem("active-profile-id") ?? "default" });
      playbackSampledAt.current = Date.now();
      setSpotifyPlayback(playback);
      setStatus(playback ? (playback.isPlaying ? "Spotify is playing." : "Spotify is paused.") : "No active Spotify playback.");
    } catch (error) {
      setStatus(String(error));
    }
  }

  useEffect(() => {
    if (!trackingEnabled || !isTauri()) return;
    let cancelled = false;
    let timer = 0;
    const poll = async () => {
      let delay = 120_000;
      try {
        const playback = await invoke<{ state: string; isPlaying: boolean; title: string | null; artist: string | null; imageUrl: string | null; progressMs: number | null; durationMs: number | null } | null>("get_spotify_playback", { clientId: spotifyClientId.trim(), profileId: localStorage.getItem("active-profile-id") ?? "default" });
        playbackSampledAt.current = Date.now();
      setSpotifyPlayback(playback);
        const remaining = (playback?.durationMs ?? 0) - (playback?.progressMs ?? 0);
        delay = playback?.isPlaying ? Math.min(2_000, Math.max(1_500, remaining + 500)) : 120_000;
      } catch (error) {
        const message = String(error);
        setStatus(message);
        const retryAfter = message.match(/retry after (\d+) seconds/i);
        if (retryAfter) delay = Number(retryAfter[1]) * 1_000;
      }
      if (!cancelled) timer = window.setTimeout(poll, delay);
    };
    void invoke("recover_spotify_recent_plays", { clientId: spotifyClientId.trim(), profileId: localStorage.getItem("active-profile-id") ?? "default" }).then(() => invoke("enrich_spotify_artists", { clientId: spotifyClientId.trim() })).then(() => invoke("enrich_spotify_albums", { clientId: spotifyClientId.trim() })).catch(error => setStatus(String(error))).finally(() => { if (!cancelled) void poll(); });
    return () => { cancelled = true; window.clearTimeout(timer); };
  }, [trackingEnabled, spotifyClientId]);

  async function importHistory() {
    if (!isTauri()) {
      setStatus("Importing requires the SpotLifetime desktop app.");
      return;
    }
    const path = await open({ multiple: false, filters: [{ name: "Spotify history", extensions: ["json", "zip"] }] });
    if (!path || Array.isArray(path)) return;
    setStep(3);
    const id = crypto.randomUUID();
    setTaskId(id);
    setProgress(0);
    setStatus("Importing your listening history…");
    try {
      const result = await invoke<{ total: number; inserted: number; errors: number; skipped: boolean }>("import_history_file", { profileId: "default", taskId: id, path });
      setProgress(100);
      setImportResult({ inserted: result.inserted, errors: result.errors });
      setStatus(result.skipped ? "This history file was already imported." : `Imported ${result.inserted} records. ${result.errors} invalid rows were skipped.`);
      setStep(4);
    } catch (error) {
      setStatus(String(error));
      setStep(2);
    } finally {
      setTaskId(null);
    }
  }

  async function importHistoryFolder() {
    if (!isTauri()) { setStatus("Folder import requires the SpotLifetime desktop app."); return; }
    const path = await open({ directory: true, multiple: false });
    if (!path || Array.isArray(path)) return;
    const id = crypto.randomUUID();
    setTaskId(id); setProgress(0); setStep(3); setStatus("Importing history folder…");
    try {
      const result = await invoke<{ files: number; inserted: number; errors: number; skipped: number }>("import_history_folder", { profileId: "default", taskId: id, path });
      setProgress(100); setImportResult({ inserted: result.inserted, errors: result.errors });
      setStatus(`Processed ${result.files} files; imported ${result.inserted} records, skipped ${result.errors} invalid rows and ${result.skipped} duplicate files.`);
      setStep(4);
    } catch (error) { setStatus(String(error)); setStep(2); }
  }

  useEffect(() => {
    if (!spotifyPlayback?.isPlaying) return;
    const timer = window.setInterval(() => setClockTick(tick => tick + 1), 1000);
    return () => window.clearInterval(timer);
  }, [spotifyPlayback?.isPlaying]);
  const livePlaybackProgress = spotifyPlayback?.progressMs != null && spotifyPlayback.durationMs ? [Math.min(spotifyPlayback.durationMs, spotifyPlayback.progressMs + (spotifyPlayback.isPlaying ? Date.now() - playbackSampledAt.current : 0)), spotifyPlayback.durationMs] as [number, number] : null;
  const trackerState = !trackingEnabled ? "DISABLED" : /rate limited/i.test(status) ? "RATE_LIMITED" : /reconnect|not connected/i.test(status) ? "DISCONNECTED" : /network|failed to fetch|timed out/i.test(status) ? "OFFLINE" : spotifyPlayback?.state ?? "IDLE";

  if (showLibrary) return <LanguageContext.Provider value={languageContext}><SpotifyContext.Provider value={{ clientId: spotifyClientId, setClientId: (value) => { setSpotifyClientId(value); persistSetting("spotify-client-id", value); }, trackingEnabled, setTrackingEnabled: (value) => { setTrackingEnabled(value); persistSetting("spotify-live-tracking", String(value)); }, busy: spotifyBusy, message: status, connect: connectSpotify, disconnect: disconnectSpotify, request: checkSpotifyPlayback }}><PreferencesContext.Provider value={{ timeFormat: timeFormat === "12h" ? "12h" : "24h", listeningUnit: timeUnit === "hours" || timeUnit === "days" ? timeUnit : "minutes", setPreference: (key, value) => { if (key === "time-format") setTimeFormat(value); else setTimeUnit(value); persistSetting(key, value); } }}><Library trackerState={trackerState} nowPlayingProgress={livePlaybackProgress} nowPlayingImage={spotifyPlayback?.imageUrl} nowPlaying={spotifyPlayback ? [spotifyPlayback.title, spotifyPlayback.artist].filter(Boolean).join(" — ") : ""} openSettingsSignal={openSettingsSignal} theme={theme} appearanceOptions={appearanceOptions} onAppearanceChange={changeAppearanceOptions} onThemeChange={(next) => { setTheme(next); persistSetting("theme", next); }} /></PreferencesContext.Provider></SpotifyContext.Provider></LanguageContext.Provider>;

  return (
    <LanguageContext.Provider value={languageContext}>
    <main className={`onboarding theme-${resolvedTheme}`}>
      <header className="onboarding-header"><div className="brand"><span className="brand-mark">▮▮▮</span> SpotLifetime</div><select className="language" aria-label={translate(language, "Language")} value={language} onChange={event => { if (isAppLanguage(event.target.value)) changeLanguage(event.target.value); }}><option value="en">{translate(language, "English")}</option><option value="ko">{translate(language, "Korean")}</option></select></header>
      <section className={`onboarding-content${step === 1 ? " appearance-step" : step === 5 ? " spotify-step" : step >= 2 && step <= 4 ? " import-step" : ""}`} aria-live="polite">
        <StepProgress step={step} count={steps.length} />
        {step === 0 && <div className="hero-bars" aria-hidden="true">{bars.map((height, i) => <i key={i} style={{ height }} />)}</div>}
        {step === 1 && <div className="appearance-form"><div className="theme-options">{appearanceThemes.map(option => <button key={option} type="button" aria-pressed={theme === option} className={`theme-card ${theme === option ? "selected" : ""}`} onClick={() => { setTheme(option); persistSetting("theme", option); }}><span className={`theme-preview ${option}-preview`} />{t(option === "dark" ? "Dark" : option === "light" ? "Light" : "System")}{theme === option && <b>✓</b>}</button>)}</div><label>{t("Time format")}<div className="segmented">{["12h", "24h"].map(value => <button key={value} type="button" aria-pressed={timeFormat === value} onClick={() => { setTimeFormat(value); persistSetting("time-format", value); }}>{value}</button>)}</div></label><label>{t("Listening time unit")}<div className="segmented">{["minutes", "hours", "days"].map(value => <button key={value} type="button" aria-pressed={timeUnit === value} onClick={() => { setTimeUnit(value); persistSetting("listening-unit", value); }}>{value}</button>)}</div></label></div>}
        {step === 2 && <div className="import-box"><p>{t("Select a Spotify Extended Streaming History JSON or ZIP file. Data is imported only into your local database.")}</p><button type="button" className="primary" onClick={importHistory}>{t("Choose history file")}</button><button type="button" onClick={importHistoryFolder}>{t("Choose extracted history folder")}</button><button type="button" onClick={() => setStep(5)}>{t("Continue without importing")}</button>{status && <p role="status">{status}</p>}</div>}
        {step === 3 && <div className="import-box"><p role="status">{status || t("Preparing import…")}</p><progress max="100" value={progress} aria-label={t("Import progress")} /><button type="button" onClick={() => taskId && invoke("cancel_history_import", { taskId })}>{t("Cancel import")}</button></div>}
        {step === 4 && <div className="import-box"><strong>{t("Import summary")}</strong><p>{importResult ? `${importResult.inserted} records saved · ${importResult.errors} invalid rows skipped` : status || "No history file imported yet."}</p></div>}
        {step === 5 && <div className="import-box spotify-connect"><p>{t("Live tracking is optional. Your local library works without connecting an account.")}</p><p>{t("Create a Spotify Developer app and register a 127.0.0.1 loopback redirect to use this feature.")}<a href="https://developer.spotify.com/dashboard" target="_blank" rel="noreferrer">{t("Open Spotify Developer Dashboard")}</a></p><label>{t("Spotify app client ID")}<input value={spotifyClientId} onChange={(event) => { setSpotifyClientId(event.target.value); persistSetting("spotify-client-id", event.target.value); }} autoComplete="off" /></label><div className="spotify-actions"><button type="button" onClick={connectSpotify} disabled={spotifyBusy}>{spotifyBusy ? "Waiting for authorization…" : "Connect Spotify"}</button><button type="button" onClick={checkSpotifyPlayback}>{t("Check current playback")}</button><button type="button" onClick={disconnectSpotify}>{t("Disconnect")}</button></div><label><input type="checkbox" checked={trackingEnabled} onChange={(event) => { setTrackingEnabled(event.target.checked); persistSetting("spotify-live-tracking", String(event.target.checked)); }} />{t("Enable optional 30-second playback tracking")}</label><p>Tracker state: {trackerState}</p><p>{t("Captured intervals are marked estimated and are excluded from confirmed listening totals.")}</p>{spotifyPlayback && <p>Now playing: {spotifyPlayback.title ?? "Unknown track"} — {spotifyPlayback.artist ?? "Unknown artist"}</p>}{status && <p role="status">{status}</p>}</div>}
        <div className="welcome-copy"><h1>{current.title.map((line, index) => <span key={line}>{index > 0 && <br />}{t(line)}</span>)}</h1><p>{t(current.description)}</p></div>
        {step !== 2 && step !== 3 && <PrimaryButton onClick={() => step < steps.length - 1 ? setStep(step + 1) : finishOnboarding()}>{t(current.action)}</PrimaryButton>}
      </section>
      <footer>{t("Your listening history stays on your device. No account required.")}</footer>
    </main>
    </LanguageContext.Provider>
  );
}

export default App;
