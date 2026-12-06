import { useState } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { check, type Update } from "@tauri-apps/plugin-updater";
import { useI18n } from "./i18n";

export function UpdaterSettings({ profileId }: { profileId: string }) {
  const [update, setUpdate] = useState<Update | null>(null);
  const [message, setMessage] = useState("");
  const [busy, setBusy] = useState(false);
  const { t } = useI18n();

  async function record(title: string, message: string, eventKey: string) {
    if (!isTauri()) return;
    try { await invoke("record_notification", { profileId, category: "update", title, message, relatedRoute: "settings", eventKey }); }
    catch { /* The update result remains authoritative if local notification storage fails. */ }
  }

  async function checkForUpdates() {
    setBusy(true);
    setMessage(t("Checking the signed release feed…"));
    try {
      const result = await check();
      setUpdate(result);
      setMessage(result ? t("A signed update is available.") : t("SpotLifetime is up to date."));
      await record(result ? "Update available" : "SpotLifetime is up to date", result ? `Version ${result.version} is ready to review.` : "No signed update is available.", "update-check:latest");
    } catch (error) {
      setMessage(`${t("Update check failed. Download releases manually from GitHub.")} ${String(error)}`);
      await record("Update check failed", String(error), "update-check:latest");
    } finally { setBusy(false); }
  }

  async function installUpdate() {
    if (!update || !window.confirm(`${t("Install verified update?")} SpotLifetime ${update.version}. ${t("The app will close to install the verified update.")}`)) return;
    setBusy(true);
    setMessage(t("Downloading and verifying the signed update…"));
    try {
      await update.downloadAndInstall();
      setMessage(t("Update installed. Restart SpotLifetime to finish."));
      await record("Update installed", `Version ${update.version} was installed.`, `update-install:${update.version}`);
    } catch (error) {
      setMessage(`${t("Update was not installed.")} ${String(error)}`);
      await record("Update installation failed", String(error), `update-install:${update.version}`);
    } finally { setBusy(false); }
  }

  return <div className="management-card">
    <h2>{t("Software updates")}</h2>
    <p>{t("Updates are signature-verified before installation. Your local database stays on this device.")}</p>
    {!isTauri() && <p>{t("Open SpotLifetime to check for signed updates.")}</p>}
    {isTauri() && <button disabled={busy} onClick={() => void checkForUpdates()}>{t("Check for updates")}</button>}
    {update && <div><h3>SpotLifetime {update.version}</h3><p>{update.body || t("Release notes are available on GitHub.")}</p><button disabled={busy} onClick={() => void installUpdate()}>{t("Review and install")}</button></div>}
    {message && <p role="status">{message}</p>}
  </div>;
}
