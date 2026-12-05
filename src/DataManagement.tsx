import { useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
import { isAppLanguage, useI18n } from "./i18n";
import { invalidateLocalData } from "./query-client";
import { UpdaterSettings } from "./UpdaterSettings";

type Profile = { id: string; name: string };
type ImportFile = { id: string; filename: string; importedAt: string; recordCount: number; errorCount: number };
type DesktopSettings = { closeToTray: boolean; launchOnStartup: boolean };

export default function DataManagement({ profileId, onProfileChange }: { profileId: string; onProfileChange: (id: string) => void }) {
  const { language, changeLanguage, t } = useI18n();
  const client = useQueryClient();
  const profiles = useQuery({ queryKey: ["local-profiles"], queryFn: () => isTauri() ? invoke<Profile[]>("list_local_profiles") : Promise.reject(new Error(t("Open SpotLifetime to manage local data."))) });
  const imports = useQuery({ queryKey: ["profile-imports", profileId], queryFn: () => invoke<ImportFile[]>("list_profile_imports", { profileId }), enabled: isTauri() });
  const desktop = useQuery({ queryKey: ["desktop-settings"], queryFn: () => invoke<DesktopSettings>("get_desktop_settings"), enabled: isTauri() });
  const [newName, setNewName] = useState("");
  const [rename, setRename] = useState("");
  const [message, setMessage] = useState("");
  const [busy, setBusy] = useState(false);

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
    const path = await save({ defaultPath: "spotlifetime-history.json", filters: [{ name: "JSON", extensions: ["json"] }] });
    if (!path) return;
    setBusy(true);
    try {
      const count = await invoke<number>("export_profile_history", { profileId, path, jobId: crypto.randomUUID() });
      setMessage(`Exported ${count.toLocaleString()} records to the selected local file.`);
    } catch (error) { setMessage(String(error)); }
    finally { setBusy(false); }
  }

  async function saveCsvExport() {
    const path = await save({ defaultPath: "spotlifetime-history.csv", filters: [{ name: "CSV", extensions: ["csv"] }] });
    if (!path) return;
    setBusy(true);
    try {
      const count = await invoke<number>("export_profile_csv", { profileId, path, jobId: crypto.randomUUID() });
      setMessage(`Exported ${count.toLocaleString()} records to CSV.`);
    } catch (error) { setMessage(String(error)); }
    finally { setBusy(false); }
  }

  async function saveBackup() {
    const path = await save({ defaultPath: "SpotLifetime-backup.zip", filters: [{ name: "SpotLifetime backup", extensions: ["zip"] }] });
    if (!path) return;
    setBusy(true);
    try {
      await invoke("create_local_backup", { path, jobId: crypto.randomUUID() });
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
    <header className="content-heading"><div><span className="eyebrow">{t("LOCAL DATA")}</span><h1>{t("Profiles & privacy")}</h1><p>{t("Manage history stored on this device. Nothing is uploaded.")}</p></div></header>
    <UpdaterSettings />
    <div className="management-card"><label className="desktop-setting-row"><span><strong>{t("Language")}</strong><small>{t("Choose the interface language.")}</small></span><select aria-label={t("Language")} value={language} onChange={event => { if (isAppLanguage(event.target.value)) changeLanguage(event.target.value); }}><option value="en">{t("English")}</option><option value="ko">{t("Korean")}</option></select></label></div>
    {isTauri() && <div className="management-card desktop-settings-card"><h2>{t("Desktop behavior")}</h2><p>{t("Keep the tracker available from the system tray while the main window is hidden.")}</p><label className="desktop-setting-row"><span><strong>{t("Launch on startup")}</strong><small>{t("Start SpotLifetime in the tray when you sign in to Windows.")}</small></span><input type="checkbox" aria-label="Launch on startup" checked={desktop.data?.launchOnStartup ?? false} disabled={desktop.isLoading} onChange={(event) => void toggleAutostart(event.target.checked)} /></label><label className="desktop-setting-row"><span><strong>{t("Minimize to tray on close")}</strong><small>Closing the window hides SpotLifetime. Use Quit SpotLifetime in the tray menu to exit.</small></span><input type="checkbox" aria-label="Minimize to tray on close" checked={desktop.data?.closeToTray ?? false} disabled={desktop.isLoading} onChange={(event) => void toggleCloseToTray(event.target.checked)} /></label><p className="desktop-shortcuts"><strong>Shortcuts:</strong> Ctrl+K search · Ctrl+O import · Ctrl+, settings · Ctrl+Q quit</p><p className="desktop-shortcuts">Window size and position are remembered automatically.</p></div>}
    {desktop.isError && <p role="alert" className="management-message">{String(desktop.error)} <button onClick={() => void desktop.refetch()}>Retry desktop settings</button></p>}
    {!isTauri() && <div className="empty-state">{t("Open SpotLifetime to manage local data.")}</div>}
    {isTauri() && <>
      {profiles.isLoading && <div role="status" className="empty-state">Loading profiles…</div>}
      {profiles.isError && <div role="alert" className="empty-state">{String(profiles.error)} <button onClick={() => void profiles.refetch()}>{t("Retry")}</button></div>}
      {profiles.data && <>
        <div className="management-card"><h2>Active profile</h2><label>Profile<select value={profileId} onChange={(event) => onProfileChange(event.target.value)}>{profiles.data.map((profile) => <option key={profile.id} value={profile.id}>{profile.name}</option>)}</select></label><label>Rename profile<input value={rename} onChange={(event) => setRename(event.target.value)} maxLength={80}/></label><button disabled={busy || !rename.trim()} onClick={() => void changeProfileName()}>{t("Save name")}</button><button className="danger-button" disabled={busy || profiles.data.length < 2} onClick={() => void removeProfile()}>{t("Delete profile and history")}</button><div className="management-divider"/><h2>{t("Create profile")}</h2><label>{t("Profile name")}<input value={newName} onChange={(event) => setNewName(event.target.value)} maxLength={80}/></label><button disabled={busy || !newName.trim()} onClick={() => void createProfile()}>{t("Create profile")}</button></div>
        <div className="management-card"><h2>{t("Local backup")}</h2><p>{t("Create or restore a full local backup, or export this profile’s play history as JSON or CSV.")}</p><button disabled={busy} onClick={() => void saveBackup()}>{t("Create full backup")}</button><button disabled={busy} onClick={() => void restoreBackup()}>{t("Restore backup")}</button><button disabled={busy} onClick={() => void verifyDatabase()}>{t("Check database integrity")}</button><button disabled={busy} onClick={() => void saveExport()}>{t("Export profile history")}</button><button disabled={busy} onClick={() => void saveCsvExport()}>{t("Export CSV")}</button></div>
        <div className="management-card"><h2>{t("Imported files")}</h2>{imports.isLoading && <p role="status">{t("Loading imported files…")}</p>}{imports.isError && <p role="alert">{String(imports.error)} <button onClick={() => void imports.refetch()}>{t("Retry")}</button></p>}{imports.data?.length === 0 && <p>{t("No imported files for this profile.")}</p>}{imports.data?.map((file) => <div className="managed-import" key={`${file.id}:${file.filename}`}><div><strong>{file.filename}</strong><small>{new Date(file.importedAt).toLocaleString()} · {file.recordCount.toLocaleString()} records · {file.errorCount} errors</small></div><button className="danger-button" disabled={busy} onClick={() => void removeImport(file)}>{t("Remove")}</button></div>)}</div>
      </>}
    </>}
    {message && <p role="status" className="management-message">{message}</p>}
  </section>;
}
