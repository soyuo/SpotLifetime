import { useEffect, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
import { isAppLanguage, useI18n } from "./i18n";
import { invalidateLocalData } from "./query-client";
import "./integrity.css";
import { UpdaterSettings } from "./UpdaterSettings";
import { appearanceThemes, type AppearanceTheme } from "./theme";
import { accentColors, dashboardCards, defaultAppearance, type AppearancePreferences, type DashboardCard } from "./appearance";
import { useDialogFocus } from "./useDialogFocus";
import { usePreferences } from "./preferences";
import { useSpotify } from "./spotify";
import { getVersion } from "@tauri-apps/api/app";

type Profile = { id: string; name: string };
type ImportFile = { id: string; filename: string; importedAt: string; recordCount: number; totalCount: number; insertedCount: number; duplicateCount: number; errorCount: number; reconciledCount: number; status: string; errorDetails: string | null };
type DesktopSettings = { closeToTray: boolean; launchOnStartup: boolean };
type AutomaticBackupStatus = { enabled: boolean; cadence: "daily" | "weekly"; directory: string; lastSuccessAt: string | null; nextRunAt: string | null; lastError: string | null; activeJobId: string | null };
type BackgroundJob = { id: string; status: string; completed: number; total: number | null; message: string | null; error: string | null; cancellable: boolean };
type IntegritySummary = {
  confirmedRecords: number; estimatedRecords: number; reconciledRecords: number; conflictedRecords: number;
  suspectedDuplicateRecords: number; missingTitleRecords: number; unknownMediaRecords: number;
  firstListened: string | null; lastListened: string | null; databaseSizeBytes: number; integrityResult: string; lastIntegrityCheck: string | null;
};
type ReconciliationItem = {
  outcome: string; officialStreamId: number; estimatedStreamId: number | null;
  officialTitle: string; estimatedTitle: string | null; officialEndedAt: string; estimatedEndedAt: string | null;
  officialDurationMs: number; estimatedDurationMs: number | null; officialSource: string; estimatedSource: string | null;
};
type ReconciliationPreview = { profileId: string; officialStreamId: number; estimatedStreamId: number; outcome: string; confirmedBefore: number; estimatedBefore: number; reconciledBefore: number; confirmedAfter: number; estimatedAfter: number; reconciledAfter: number };
type DuplicateCluster = { profileId: string; fingerprint: string; occurrenceCount: number; firstSeen: string; lastSeen: string; sources: string; provenance: string };

const settingsSections = ["general", "appearance", "spotify", "statistics", "tracking", "privacy", "about"] as const;
type SettingsSection = (typeof settingsSections)[number];
const settingsSectionLabels: Record<SettingsSection, string> = { general: "General", appearance: "Appearance", spotify: "Spotify Connection", statistics: "Statistics", tracking: "Live Tracking", privacy: "Privacy & Storage", about: "About" };

export default function DataManagement({ profileId, onProfileChange, theme, appearanceOptions, onAppearanceChange, onThemeChange, page, globalAction = null, settingsSection = null, onGlobalActionHandled }: { page: "data" | "settings"; profileId: string; onProfileChange: (id: string) => void; theme: AppearanceTheme; appearanceOptions: AppearancePreferences; onAppearanceChange: (theme: AppearancePreferences) => void; onThemeChange: (theme: AppearanceTheme) => void; globalAction?: { id: string; action: "import" | "export" } | null; settingsSection?: "appearance" | null; onGlobalActionHandled?: () => void }) {
  const { language, changeLanguage, t } = useI18n();
  const { timeFormat, listeningUnit, setPreference } = usePreferences();
  const spotify = useSpotify();
  const [section, setSection] = useState<SettingsSection>("general");
  const databaseLocation = useQuery({ queryKey: ["database-location"], queryFn: () => invoke<string>("get_database_location"), enabled: isTauri() && section === "privacy" });
  const appVersion = useQuery({ queryKey: ["app-version"], queryFn: getVersion, enabled: isTauri() && section === "about" });
  const client = useQueryClient();
  const profiles = useQuery({ queryKey: ["local-profiles"], queryFn: () => isTauri() ? invoke<Profile[]>("list_local_profiles") : Promise.reject(new Error(t("Open SpotLifetime to manage local data."))) });
  const imports = useQuery({ queryKey: ["profile-imports", profileId], queryFn: () => invoke<ImportFile[]>("list_profile_imports", { profileId }), enabled: isTauri() });
  const integrity = useQuery({ queryKey: ["profile-integrity", profileId], queryFn: () => invoke<IntegritySummary>("get_profile_integrity_summary", { profileId }), enabled: isTauri() });
  const reconciliation = useQuery({ queryKey: ["reconciliation-review", profileId], queryFn: () => invoke<ReconciliationItem[]>("get_reconciliation_review", { profileId }), enabled: isTauri() });
  const duplicateClusters = useQuery({ queryKey: ["duplicate-clusters", profileId], queryFn: () => invoke<DuplicateCluster[]>("get_suspected_duplicate_clusters", { profileId }), enabled: isTauri() });
  const [reconciliationPreview, setReconciliationPreview] = useState<ReconciliationPreview | null>(null);
  const reconciliationDialogRef = useDialogFocus<HTMLElement>(() => setReconciliationPreview(null), reconciliationPreview !== null);
  const desktop = useQuery({ queryKey: ["desktop-settings"], queryFn: () => invoke<DesktopSettings>("get_desktop_settings"), enabled: isTauri() });
  const automaticBackup = useQuery({ queryKey: ["automatic-backup-status"], queryFn: () => invoke<AutomaticBackupStatus>("get_automatic_backup_status"), enabled: isTauri(), refetchInterval: isTauri() ? 30000 : false });
  const automaticBackupJob = useQuery({ queryKey: ["background-job", automaticBackup.data?.activeJobId], queryFn: () => invoke<BackgroundJob | null>("get_background_job", { jobId: automaticBackup.data?.activeJobId }), enabled: isTauri() && !!automaticBackup.data?.activeJobId, refetchInterval: 1000 });
  const [newName, setNewName] = useState("");
  const [rename, setRename] = useState("");
  const [message, setMessage] = useState("");
  const [busy, setBusy] = useState(false);
  const [exportOpen, setExportOpen] = useState(false);
  const exportDialogRef = useDialogFocus<HTMLElement>(() => setExportOpen(false), exportOpen);
  const [autoBackupEnabled, setAutoBackupEnabled] = useState(false);
  const [autoBackupCadence, setAutoBackupCadence] = useState<"daily" | "weekly">("daily");
  const [autoBackupDirectory, setAutoBackupDirectory] = useState("");
  const [exportFormat, setExportFormat] = useState<"json" | "csv">("json");
  const [exportStart, setExportStart] = useState("");
  const [exportEnd, setExportEnd] = useState("");
  const [exportMedia, setExportMedia] = useState("ALL");
  const [exportSummary, setExportSummary] = useState(true);
  const [exportFields, setExportFields] = useState(["endedAt", "msPlayed", "title", "artist", "album", "platform", "skipped", "shuffle", "offline", "status", "source"]);

  useEffect(() => {
    if (!automaticBackup.data) return;
    setAutoBackupEnabled(automaticBackup.data.enabled);
    setAutoBackupCadence(automaticBackup.data.cadence);
    setAutoBackupDirectory(automaticBackup.data.directory);
  }, [automaticBackup.data]);

  async function saveAutomaticBackupSettings() {
    setBusy(true);
    try {
      await invoke("configure_automatic_backups", { enabled: autoBackupEnabled, cadence: autoBackupCadence, directory: autoBackupDirectory, profileId });
      await automaticBackup.refetch();
      setMessage(t("Automatic backup settings saved."));
    } catch (error) { setMessage(String(error)); }
    finally { setBusy(false); }
  }

  async function chooseAutomaticBackupFolder() {
    const path = await open({ directory: true, multiple: false, title: t("Choose backup folder") });
    if (typeof path === "string") setAutoBackupDirectory(path);
  }

  async function openAutomaticBackupFolder() {
    try { await invoke("open_automatic_backup_folder"); }
    catch (error) { setMessage(String(error)); }
  }

  async function cancelAutomaticBackup() {
    const jobId = automaticBackup.data?.activeJobId;
    if (!jobId) return;
    try {
      await invoke("cancel_background_job", { jobId });
      await automaticBackupJob.refetch();
    } catch (error) { setMessage(String(error)); }
  }

  async function previewReconciliation(item: ReconciliationItem) {
    if (!item.estimatedStreamId) return;
    try {
      const preview = await invoke<ReconciliationPreview>("preview_reconciliation", { profileId, officialStreamId: item.officialStreamId, estimatedStreamId: item.estimatedStreamId });
      setReconciliationPreview(preview);
    } catch (error) { setMessage(String(error)); }
  }

  async function confirmReconciliation() {
    if (!reconciliationPreview) return;
    try {
      await invoke("confirm_reconciliation", { preview: reconciliationPreview });
      setReconciliationPreview(null);
      await Promise.all([reconciliation.refetch(), integrity.refetch()]);
      await invalidateLocalData(client);
      setMessage(t("Reconciliation confirmed."));
    } catch (error) { setMessage(String(error)); }
  }

  async function toggleCloseToTray(enabled: boolean) {
    try {
      await invoke("set_app_setting", { key: "close-to-tray", value: String(enabled) });
      await desktop.refetch();
    } catch (error) { setMessage(String(error)); }
  }

  async function toggleAutostart(enabled: boolean) {
    try {
      await invoke("set_launch_on_startup", { enabled });
      await desktop.refetch();
    } catch (error) { setMessage(String(error)); }
  }

  async function createProfile() {
    setBusy(true);
    try {
      const id = crypto.randomUUID();
      await invoke("create_local_profile", { profileId: id, name: newName });
      await client.invalidateQueries({ queryKey: ["local-profiles"] });
      onProfileChange(id);
      setNewName("");
      setMessage("Profile created.");
    } catch (error) { setMessage(String(error)); }
    finally { setBusy(false); }
  }

  async function saveExport() {
    const path = await save({ defaultPath: `spotlifetime-history.${exportFormat}`, filters: [{ name: exportFormat.toUpperCase(), extensions: [exportFormat] }] });
    if (!path) return;
    setBusy(true);
    try {
      const startInclusive = exportStart ? `${exportStart}T00:00:00Z` : null;
      const endExclusive = exportEnd ? new Date(Date.parse(`${exportEnd}T00:00:00Z`) + 86400000).toISOString() : null;
      const count = await invoke<number>("export_profile_configured", { profileId, path, format: exportFormat, options: { startInclusive, endExclusive, mediaType: exportMedia, fields: exportFields, includeSummary: exportSummary }, jobId: crypto.randomUUID() });
      setMessage(`Exported ${count.toLocaleString()} records to ${exportFormat.toUpperCase()}.`);
      setExportOpen(false);
    } catch (error) { setMessage(String(error)); }
    finally { setBusy(false); }
  }

  async function saveBackup() {
    const path = await save({ defaultPath: "SpotLifetime-backup.zip", filters: [{ name: "SpotLifetime backup", extensions: ["zip"] }] });
    if (!path) return;
    setBusy(true);
    try {
      await invoke("create_local_backup", { path, profileId, jobId: crypto.randomUUID() });
      setMessage("Local backup created with a consistent database snapshot and integrity manifest.");
    } catch (error) { setMessage(String(error)); }
    finally { setBusy(false); }
  }

  async function restoreBackup() {
    const path = await open({ multiple: false, filters: [{ name: "SpotLifetime backup", extensions: ["zip"] }] });
    if (!path || Array.isArray(path)) return;
    if (!window.confirm("Restore this backup? It will replace all profiles and listening history on this device.")) return;
    setBusy(true);
    try {
      await invoke("restore_local_backup", { path, jobId: crypto.randomUUID() });
      await invalidateLocalData(client);
      setMessage("Backup restored. Reload SpotLifetime to apply its saved preferences.");
    } catch (error) { setMessage(String(error)); }
    finally { setBusy(false); }
  }

  async function verifyDatabase() {
    setBusy(true);
    try {
      const result = await invoke<string>("check_database_integrity", { jobId: crypto.randomUUID() });
      setMessage(result === "ok" ? "Local database integrity check passed." : `Database integrity check reported: ${result}`);
    } catch (error) { setMessage(String(error)); }
    finally { setBusy(false); }
  }

  async function rebuildStatistics() {
    setBusy(true);
    try {
      const preview = await invoke<{ streamRecords: number; confirmedRecords: number; estimatedRecords: number }>("preview_profile_statistics_rebuild", { profileId });
      const accepted = window.confirm(`Rebuild statistics for ${preview.streamRecords.toLocaleString()} records (${preview.confirmedRecords.toLocaleString()} confirmed, ${preview.estimatedRecords.toLocaleString()} estimated)? Listening history will not be changed.`);
      if (!accepted) return;
      await invoke("rebuild_profile_statistics", { profileId, jobId: crypto.randomUUID() });
      await invalidateLocalData(client);
      await Promise.all([integrity.refetch(), reconciliation.refetch()]);
      setMessage("Statistics rebuilt. Source listening records were not changed.");
    } catch (error) { setMessage(String(error)); }
    finally { setBusy(false); }
  }

  async function removeImport(file: ImportFile) {
    if (!window.confirm(`Remove import “${file.filename}”? Records shared with another import will be kept.`)) return;
    setBusy(true);
    try {
      await invoke("delete_profile_import_file", { profileId, importId: file.id, filename: file.filename, jobId: crypto.randomUUID() });
      await invalidateLocalData(client);
      setMessage("Import removed. Records still referenced by another import were retained.");
    } catch (error) { setMessage(String(error)); }
    finally { setBusy(false); }
  }

  async function retryImport() {
    const selected = await open({ multiple: false, filters: [{ name: "Spotify history", extensions: ["json", "zip"] }] });
    if (!selected || Array.isArray(selected)) return;
    setBusy(true);
    try {
      const taskId = crypto.randomUUID();
      const result = await invoke<{ inserted: number; skipped: boolean; errors: number }>("import_history_file", { profileId, taskId, path: selected });
      await invalidateLocalData(client);
      await imports.refetch();
      setMessage(result.skipped ? "This file was already imported; no duplicate records were added." : `Import finished: ${result.inserted} added, ${result.errors} errors.`);
    } catch (error) { setMessage(String(error)); }
    finally { setBusy(false); }
  }

  useEffect(() => {
    if (!globalAction) return;
    if (globalAction.action === "import") void retryImport();
    else setExportOpen(true);
    onGlobalActionHandled?.();
  }, [globalAction?.id]);

  useEffect(() => {
    if (settingsSection) setSection(settingsSection);
  }, [settingsSection]);

  async function changeProfileName() {
    setBusy(true);
    try {
      await invoke("rename_local_profile", { profileId, name: rename });
      await invalidateLocalData(client);
      setRename("");
      setMessage("Profile name updated.");
    } catch (error) { setMessage(String(error)); }
    finally { setBusy(false); }
  }

  async function removeProfile() {
    const selected = profiles.data?.find((profile) => profile.id === profileId);
    if (!selected || !window.confirm(`Delete profile “${selected.name}” and all of its local history? This cannot be undone.`)) return;
    setBusy(true);
    try {
      await invoke("delete_local_profile", { profileId, jobId: crypto.randomUUID() });
      await client.invalidateQueries();
      const remaining = profiles.data?.find((profile) => profile.id !== profileId);
      if (remaining) onProfileChange(remaining.id);
      setMessage("Profile and its local records deleted.");
    } catch (error) { setMessage(String(error)); }
    finally { setBusy(false); }
  }

  return <section className="library-content data-management">
    <header className="content-heading"><div>{page === "data" && <span className="eyebrow">{t("LOCAL DATA")}</span>}<h1>{page === "data" ? t("Profiles & privacy") : t("Settings")}</h1><p>{page === "data" ? t("Manage history stored on this device. Nothing is uploaded.") : t("Customize the interface and desktop behavior.")}</p></div></header>
    {page === "settings" && <div className="settings-layout"><nav className="settings-nav" aria-label={t("Settings sections")}>{settingsSections.map(item => <button key={item} type="button" className={section === item ? "active" : ""} aria-current={section === item ? "page" : undefined} onClick={() => setSection(item)}>{t(settingsSectionLabels[item])}</button>)}</nav><div className="settings-panel">
    {section === "appearance" && <div className="management-card appearance-settings" data-settings-section="appearance"><h2>{t("Appearance")}</h2><div className="theme-options">{appearanceThemes.map(option => <button key={option} type="button" aria-pressed={theme === option} className={`theme-card ${theme === option ? "selected" : ""}`} onClick={() => onThemeChange(option)}><span className={`theme-preview ${option}-preview`} />{t(option === "dark" ? "Dark" : option === "light" ? "Light" : "System")}{theme === option && <b aria-hidden="true">✓</b>}</button>)}</div>
      <label className="desktop-setting-row"><span><strong>{t("Accent color")}</strong><small>{t("Choose the interface accent.")}</small></span><select aria-label={t("Accent color")} value={appearanceOptions.accent} onChange={event => onAppearanceChange({ ...appearanceOptions, accent: accentColors.find(color => color === event.target.value) ?? "green" })}>{accentColors.map(color => <option key={color} value={color}>{t(color[0].toUpperCase() + color.slice(1))}</option>)}</select></label>
      <label className="desktop-setting-row"><span><strong>{t("Interface scale")}</strong><small>{t("Adjust text and controls size.")}</small></span><input aria-label={t("Interface scale")} type="range" min="80" max="125" step="5" value={appearanceOptions.scale} onChange={event => onAppearanceChange({ ...appearanceOptions, scale: Number(event.target.value) })} /></label>
      <label className="desktop-setting-row"><span><strong>{t("Reduced motion")}</strong><small>{t("Reduce interface animation.")}</small></span><input aria-label={t("Reduced motion")} type="checkbox" checked={appearanceOptions.reducedMotion} onChange={event => onAppearanceChange({ ...appearanceOptions, reducedMotion: event.target.checked })} /></label>
      <label className="desktop-setting-row"><span><strong>{t("Table density")}</strong><small>{t("Choose row spacing.")}</small></span><select aria-label={t("Table density")} value={appearanceOptions.density} onChange={event => onAppearanceChange({ ...appearanceOptions, density: event.target.value === "compact" ? "compact" : "comfortable" })}><option value="comfortable">{t("Comfortable")}</option><option value="compact">{t("Compact")}</option></select></label>
      <label className="desktop-setting-row"><span><strong>{t("Album covers")}</strong><small>{t("Show or hide cover placeholders.")}</small></span><input aria-label={t("Album covers")} type="checkbox" checked={appearanceOptions.albumCovers} onChange={event => onAppearanceChange({ ...appearanceOptions, albumCovers: event.target.checked })} /></label>
      <fieldset className="dashboard-preferences"><legend>{t("Overview cards")}</legend>{dashboardCards.map(card => { const visible = appearanceOptions.dashboard.includes(card); const index = appearanceOptions.dashboard.indexOf(card); const label = t(({ activity: "Listening Activity", rankings: "Top Tracks, Artists and Albums", heatmap: "Activity Heatmap", highlights: "Listening Highlights", recent: "Recent History" } as Record<DashboardCard, string>)[card]); return <div className="desktop-setting-row" key={card}><label><input type="checkbox" checked={visible} aria-label={`${t("Show")} ${label}`} onChange={event => onAppearanceChange({ ...appearanceOptions, dashboard: event.target.checked ? [...appearanceOptions.dashboard, card] : appearanceOptions.dashboard.filter(item => item !== card) })} />{label}</label>{visible && <span><button type="button" aria-label={`${t("Move up")} ${label}`} disabled={index === 0} onClick={() => { const dashboard = [...appearanceOptions.dashboard]; [dashboard[index - 1], dashboard[index]] = [dashboard[index], dashboard[index - 1]]; onAppearanceChange({ ...appearanceOptions, dashboard }); }}>↑</button><button type="button" aria-label={`${t("Move down")} ${label}`} disabled={index === appearanceOptions.dashboard.length - 1} onClick={() => { const dashboard = [...appearanceOptions.dashboard]; [dashboard[index], dashboard[index + 1]] = [dashboard[index + 1], dashboard[index]]; onAppearanceChange({ ...appearanceOptions, dashboard }); }}>↓</button></span>}</div>; })}</fieldset>
      <button type="button" onClick={() => { onAppearanceChange(defaultAppearance); onThemeChange("dark"); }}>{t("Reset appearance")}</button>
    </div>}
    {section === "spotify" && <div className="management-card" data-settings-section="spotify"><h2>{t("Spotify Connection")}</h2>
      <p>{t("Create a Spotify Developer app and register a 127.0.0.1 loopback redirect to use this feature.")} <a href="https://developer.spotify.com/dashboard" target="_blank" rel="noreferrer">{t("Open Spotify Developer Dashboard")}</a></p>
      <label className="desktop-setting-row"><span><strong>{t("Spotify app client ID")}</strong></span><input value={spotify.clientId} onChange={event => spotify.setClientId(event.target.value)} autoComplete="off" /></label>
      <label className="desktop-setting-row"><span><strong>{t("Enable optional 30-second playback tracking")}</strong><small>{t("Captured intervals are marked estimated and are excluded from confirmed listening totals.")}</small></span><input type="checkbox" checked={spotify.trackingEnabled} onChange={event => spotify.setTrackingEnabled(event.target.checked)} /></label>
      <div className="spotify-actions settings-spotify-actions"><button type="button" onClick={spotify.connect} disabled={spotify.busy}>{spotify.busy ? t("Waiting for authorization…") : t("Connect Spotify")}</button><button type="button" onClick={spotify.request}>{t("Request")}</button><button type="button" onClick={spotify.disconnect}>{t("Disconnect")}</button></div>
      {spotify.message && <p role="status">{spotify.message}</p>}
    </div>}
    {section === "privacy" && <div className="management-card" data-settings-section="privacy"><h2>{t("Privacy & Storage")}</h2>
      <p>{t("Your listening data stays on this device. SpotLifetime does not upload it anywhere.")}</p>
      <div className="desktop-setting-row"><span><strong>{t("Database location")}</strong><small>{databaseLocation.data ?? "…"}</small></span></div>
    </div>}
    {section === "about" && <div className="management-card" data-settings-section="about"><h2>{t("About")}</h2>
      <div className="desktop-setting-row"><span><strong>SpotLifetime</strong><small>{t("Version")} {appVersion.data ?? "…"}</small></span></div>
    </div>}
    {section === "statistics" && <div className="management-card" data-settings-section="statistics"><h2>{t("Statistics")}</h2>
      <div className="desktop-setting-row"><span><strong>{t("Time format")}</strong><small>{t("Choose how clock times are shown.")}</small></span><div className="segmented" role="group" aria-label={t("Time format")}>{["12h", "24h"].map(value => <button key={value} type="button" aria-pressed={timeFormat === value} onClick={() => setPreference("time-format", value)}>{value}</button>)}</div></div>
      <div className="desktop-setting-row"><span><strong>{t("Listening time unit")}</strong><small>{t("Choose how listening time is shown.")}</small></span><div className="segmented" role="group" aria-label={t("Listening time unit")}>{["minutes", "hours", "days"].map(value => <button key={value} type="button" aria-pressed={listeningUnit === value} onClick={() => setPreference("listening-unit", value)}>{t(value)}</button>)}</div></div>
    </div>}
    {section === "general" && <><UpdaterSettings profileId={profileId} />
    <div className="management-card"><label className="desktop-setting-row"><span><strong>{t("Language")}</strong><small>{t("Choose the interface language.")}</small></span><select aria-label={t("Language")} value={language} onChange={event => { if (isAppLanguage(event.target.value)) changeLanguage(event.target.value); }}><option value="en">{t("English")}</option><option value="ko">{t("Korean")}</option></select></label></div></>}
    {section === "tracking" && isTauri() && <div className="management-card desktop-settings-card"><h2>{t("Desktop behavior")}</h2><p>{t("Keep the tracker available from the system tray while the main window is hidden.")}</p><label className="desktop-setting-row"><span><strong>{t("Launch on startup")}</strong><small>{t("Start SpotLifetime in the tray when you sign in to Windows.")}</small></span><input type="checkbox" aria-label="Launch on startup" checked={desktop.data?.launchOnStartup ?? false} disabled={desktop.isLoading} onChange={(event) => void toggleAutostart(event.target.checked)} /></label><label className="desktop-setting-row"><span><strong>{t("Minimize to tray on close")}</strong><small>Closing the window hides SpotLifetime. Use Quit SpotLifetime in the tray menu to exit.</small></span><input type="checkbox" aria-label="Minimize to tray on close" checked={desktop.data?.closeToTray ?? false} disabled={desktop.isLoading} onChange={(event) => void toggleCloseToTray(event.target.checked)} /></label><p className="desktop-shortcuts"><strong>Shortcuts:</strong> Ctrl+K search · Ctrl+O import · Ctrl+, settings · Ctrl+Q quit</p><p className="desktop-shortcuts">Window size and position are remembered automatically.</p></div>}
    </div></div>}
    {desktop.isError && <p role="alert" className="management-message">{String(desktop.error)} <button onClick={() => void desktop.refetch()}>Retry desktop settings</button></p>}
    {page === "data" && <>
    {!isTauri() && <div className="empty-state">{t("Open SpotLifetime to manage local data.")}</div>}
    {isTauri() && <>
      {profiles.isLoading && <div role="status" className="empty-state">Loading profiles…</div>}
      {profiles.isError && <div role="alert" className="empty-state">{String(profiles.error)} <button onClick={() => void profiles.refetch()}>{t("Retry")}</button></div>}
      {profiles.data && <>
        <div className="management-card"><h2>Active profile</h2><label>Profile<select value={profileId} onChange={(event) => onProfileChange(event.target.value)}>{profiles.data.map((profile) => <option key={profile.id} value={profile.id}>{profile.name}</option>)}</select></label><label>Rename profile<input value={rename} onChange={(event) => setRename(event.target.value)} maxLength={80}/></label><button disabled={busy || !rename.trim()} onClick={() => void changeProfileName()}>{t("Save name")}</button><button className="danger-button" disabled={busy || profiles.data.length < 2} onClick={() => void removeProfile()}>{t("Delete profile and history")}</button><div className="management-divider"/><h2>{t("Create profile")}</h2><label>{t("Profile name")}<input value={newName} onChange={(event) => setNewName(event.target.value)} maxLength={80}/></label><button disabled={busy || !newName.trim()} onClick={() => void createProfile()}>{t("Create profile")}</button></div>
        <div className="management-card"><h2>{t("Data integrity")}</h2>
          {integrity.isLoading && <p role="status">{t("Checking profile data…")}</p>}
          {integrity.isError && <p role="alert">{String(integrity.error)} <button onClick={() => void integrity.refetch()}>{t("Retry")}</button></p>}
          {integrity.data && <dl className="integrity-summary">
            <div><dt>{t("Confirmed records")}</dt><dd>{integrity.data.confirmedRecords.toLocaleString()}</dd></div>
            <div><dt>{t("Estimated records")}</dt><dd>{integrity.data.estimatedRecords.toLocaleString()}</dd></div>
            <div><dt>{t("Reconciled records")}</dt><dd>{integrity.data.reconciledRecords.toLocaleString()}</dd></div>
            <div><dt>{t("Conflicted records")}</dt><dd>{integrity.data.conflictedRecords.toLocaleString()}</dd></div>
            <div><dt>{t("Possible duplicate records")}</dt><dd>{integrity.data.suspectedDuplicateRecords.toLocaleString()}</dd></div>
            <div><dt>{t("Missing titles")}</dt><dd>{integrity.data.missingTitleRecords.toLocaleString()}</dd></div>
            <div><dt>{t("Unknown media")}</dt><dd>{integrity.data.unknownMediaRecords.toLocaleString()}</dd></div>
            <div><dt>{t("Database size")}</dt><dd>{(integrity.data.databaseSizeBytes / 1048576).toFixed(1)} MB</dd></div>
            <div><dt>{t("Coverage")}</dt><dd>{integrity.data.firstListened ?? "—"} — {integrity.data.lastListened ?? "—"}</dd></div>
            <div><dt>{t("SQLite check")}</dt><dd>{integrity.data.integrityResult}</dd></div>
            <div><dt>{t("Last integrity check")}</dt><dd>{integrity.data.lastIntegrityCheck ? new Date(`${integrity.data.lastIntegrityCheck.replace(" ", "T")}Z`).toLocaleString() : t("Not checked yet")}</dd></div>
          </dl>}
          <button disabled={busy || integrity.isLoading} onClick={() => void rebuildStatistics()}>{t("Rebuild statistics")}</button>
        </div>
        <div className="management-card"><h2>{t("Reconciliation review")}</h2>
          {reconciliation.isLoading && <p role="status">{t("Loading reconciliation review…")}</p>}
          {reconciliation.isError && <p role="alert">{String(reconciliation.error)} <button onClick={() => void reconciliation.refetch()}>{t("Retry")}</button></p>}
          {reconciliation.data?.length === 0 && <p>{t("No unresolved reconciliation outcomes.")}</p>}
          {reconciliation.data?.map((item) => <div className="managed-import" key={`${item.officialStreamId}:${item.estimatedStreamId ?? "none"}`}>
            <div><strong>{t(item.outcome)} · {item.officialTitle}</strong><small>{new Date(item.officialEndedAt).toLocaleString()} · {item.officialDurationMs.toLocaleString()} ms · {item.officialSource}<br />{item.estimatedTitle ?? t("No estimated match")}{item.estimatedEndedAt ? ` · ${new Date(item.estimatedEndedAt).toLocaleString()} · ${item.estimatedDurationMs?.toLocaleString()} ms · ${item.estimatedSource}` : ""}{item.estimatedDurationMs !== null && item.estimatedDurationMs !== undefined ? ` · ${t("Duration difference")}: ${Math.abs(item.officialDurationMs - item.estimatedDurationMs).toLocaleString()} ms` : ""}</small></div>
            {item.estimatedStreamId !== null && ["POSSIBLE_MATCH", "CONFLICT"].includes(item.outcome) && <button type="button" disabled={busy} onClick={() => void previewReconciliation(item)}>{t("Preview reconciliation")}</button>}
            <span>{item.outcome === "CONFLICT" ? t("Review required") : t("Needs review")}</span>
          </div>)}
          <h3>{t("Suspected duplicate clusters")}</h3>
          {duplicateClusters.isError && <p role="alert">{String(duplicateClusters.error)} <button type="button" onClick={() => void duplicateClusters.refetch()}>{t("Retry")}</button></p>}
          {duplicateClusters.data?.length === 0 && <p>{t("No suspected duplicate clusters.")}</p>}
          {duplicateClusters.data?.map((cluster) => <div className="managed-import" key={`${cluster.profileId}:${cluster.fingerprint}`}><div><strong>{cluster.occurrenceCount.toLocaleString()} · {cluster.firstSeen} – {cluster.lastSeen}</strong><small>{t("Fingerprint")}: {cluster.fingerprint}<br />{t("Sources")}: {cluster.sources}<br />{t("Provenance")}: {cluster.provenance}</small></div></div>)}
          {reconciliationPreview && <section ref={reconciliationDialogRef} tabIndex={-1} role="dialog" aria-modal="true" aria-labelledby="reconciliation-preview-title" className="reconciliation-preview">
            <h3 id="reconciliation-preview-title">{t("Confirm reconciliation")}</h3>
            <p>{t("Review the profile totals before applying this change.")}</p>
            <p>{t("Affected official record")}: #{reconciliationPreview.officialStreamId} · {t("Affected estimated record")}: #{reconciliationPreview.estimatedStreamId} · {t(reconciliationPreview.outcome)}</p>
            <dl><div><dt>{t("Confirmed records")}</dt><dd>{reconciliationPreview.confirmedBefore} → {reconciliationPreview.confirmedAfter}</dd></div><div><dt>{t("Estimated records")}</dt><dd>{reconciliationPreview.estimatedBefore} → {reconciliationPreview.estimatedAfter}</dd></div><div><dt>{t("Reconciled records")}</dt><dd>{reconciliationPreview.reconciledBefore} → {reconciliationPreview.reconciledAfter}</dd></div></dl>
            <button type="button" onClick={() => void confirmReconciliation()}>{t("Confirm reconciliation")}</button><button type="button" onClick={() => setReconciliationPreview(null)}>{t("Cancel")}</button>
          </section>}
        </div>
        <div className="management-card automatic-backup-card"><h2>{t("Automatic backups")}</h2><p>{t("Automatically create verified local backup archives on a schedule. Disabled by default.")}</p>
          {automaticBackup.isError && <p role="alert">{String(automaticBackup.error)} <button onClick={() => void automaticBackup.refetch()}>{t("Retry")}</button></p>}
          <label className="backup-toggle"><input type="checkbox" checked={autoBackupEnabled} onChange={(event) => setAutoBackupEnabled(event.target.checked)} />{t("Enable automatic backups")}</label>
          <label>{t("Backup cadence")}<select value={autoBackupCadence} onChange={(event) => setAutoBackupCadence(event.target.value === "weekly" ? "weekly" : "daily")}><option value="daily">{t("Daily")}</option><option value="weekly">{t("Weekly")}</option></select></label>
          <label>{t("Destination folder")}<span className="backup-folder-row"><input value={autoBackupDirectory} readOnly aria-label={t("Destination folder")} /><button type="button" disabled={busy} onClick={() => void chooseAutomaticBackupFolder()}>{t("Choose backup folder")}</button></span></label>
          <p>{t("Backups retain up to 10 files")}</p>
          <dl className="integrity-summary automatic-backup-status">
            <div><dt>{t("Last successful backup")}</dt><dd>{automaticBackup.data?.lastSuccessAt ? new Date(automaticBackup.data.lastSuccessAt).toLocaleString() : t("No successful automatic backup yet")}</dd></div>
            <div><dt>{t("Next backup")}</dt><dd>{automaticBackup.data?.nextRunAt ? new Date(automaticBackup.data.nextRunAt).toLocaleString() : t("Not scheduled")}</dd></div>
          </dl>
          {automaticBackup.data?.lastError && <p role="alert">{t("Last backup error")}: {automaticBackup.data.lastError}</p>}
          {automaticBackup.data?.activeJobId && <div role="status"><p>{t("Automatic backup job")}: {automaticBackupJob.data?.status ?? t("Starting")}{automaticBackupJob.data?.message ? ` — ${automaticBackupJob.data.message}` : ""}</p>{automaticBackupJob.data?.error && <p role="alert">{automaticBackupJob.data.error}</p>}{automaticBackupJob.data?.cancellable && <button type="button" onClick={() => void cancelAutomaticBackup()}>{t("Cancel automatic backup")}</button>}</div>}
          <button disabled={busy || automaticBackup.isLoading || (autoBackupEnabled && !autoBackupDirectory)} onClick={() => void saveAutomaticBackupSettings()}>{t("Save automatic backup settings")}</button>
          <button disabled={!automaticBackup.data?.directory} onClick={() => void openAutomaticBackupFolder()}>{t("Open backup folder")}</button>
        </div>
        <div className="management-card"><h2>{t("Local backup")}</h2><p>{t("Create or restore a full local backup, or export this profile’s play history as JSON or CSV.")}</p><button disabled={busy} onClick={() => void saveBackup()}>{t("Create full backup")}</button><button disabled={busy} onClick={() => void restoreBackup()}>{t("Restore backup")}</button><button disabled={busy} onClick={() => void verifyDatabase()}>{t("Check database integrity")}</button><button disabled={busy} onClick={() => setExportOpen(true)}>{t("Configure history export")}</button></div>
        <div className="management-card"><h2>{t("Imported files")}</h2><button disabled={busy} onClick={() => void retryImport()}>{t("Choose history file to retry or import")}</button>{imports.isLoading && <p role="status">{t("Loading imported files…")}</p>}{imports.isError && <p role="alert">{String(imports.error)} <button onClick={() => void imports.refetch()}>{t("Retry")}</button></p>}{imports.data?.length === 0 && <p>{t("No imported files for this profile.")}</p>}{imports.data?.map((file) => <div className="managed-import" key={`${file.id}:${file.filename}`}><div><strong>{file.filename}</strong><small>{new Date(file.importedAt).toLocaleString()} · {t(file.status)} · {file.totalCount.toLocaleString()} {t("rows")} · {file.insertedCount} {t("new")} · {file.duplicateCount} {t("duplicates")} · {file.errorCount} {t("errors")} · {file.reconciledCount} {t("reconciled")}</small>{file.errorDetails && <small role="status">{file.errorDetails}</small>}</div><button className="danger-button" disabled={busy} onClick={() => void removeImport(file)}>{t("Remove")}</button></div>)}</div>
      </>}
    </>}
    </>}
    {exportOpen && <div className="export-dialog-backdrop"><section ref={exportDialogRef} tabIndex={-1} className="export-dialog" role="dialog" aria-modal="true" aria-labelledby="export-title"><h2 id="export-title">{t("Configure history export")}</h2><label>{t("Format")}<select value={exportFormat} onChange={event => setExportFormat(event.target.value as "json" | "csv")}><option value="json">JSON</option><option value="csv">CSV</option></select></label><label>{t("Media type")}<select value={exportMedia} onChange={event => setExportMedia(event.target.value)}><option value="ALL">{t("All media")}</option><option value="MUSIC">{t("Music")}</option><option value="PODCAST">{t("Podcasts")}</option></select></label><div className="export-date-row"><label>{t("From date")}<input type="date" value={exportStart} onChange={event => setExportStart(event.target.value)} /></label><label>{t("Through date")}<input type="date" min={exportStart || undefined} value={exportEnd} onChange={event => setExportEnd(event.target.value)} /></label></div><fieldset><legend>{t("Fields to include")}</legend>{[["endedAt","End time"],["msPlayed","Duration"],["title","Title"],["artist","Artist"],["album","Album"],["platform","Platform"],["skipped","Skipped"],["shuffle","Shuffle"],["offline","Offline"],["status","Status"],["source","Source"]].map(([field,label])=><label className="export-field" key={field}><input type="checkbox" checked={exportFields.includes(field)} onChange={event=>setExportFields(current=>event.target.checked?[...current,field]:current.filter(value=>value!==field))}/>{t(label)}</label>)}</fieldset><label className="export-summary"><input type="checkbox" checked={exportSummary} onChange={event=>setExportSummary(event.target.checked)}/>{t("Include aggregate summary")}</label><p>{t("Dates use UTC; the end date is inclusive.")}</p><div className="export-dialog-actions"><button onClick={()=>setExportOpen(false)}>{t("Cancel")}</button><button disabled={busy||exportFields.length===0} onClick={()=>void saveExport()}>{busy?t("Exporting") : t("Export")}</button></div></section></div>}
    {message && <p role="status" className="management-message">{message}</p>}
  </section>;
}
