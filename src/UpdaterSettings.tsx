import { useState } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { check, type Update } from "@tauri-apps/plugin-updater";
import { useI18n } from "./i18n";

export function UpdaterSettings() {
  const [update, setUpdate] = useState<Update | null>(null);
  const [message, setMessage] = useState("");
  const [busy, setBusy] = useState(false);
  const { t } = useI18n();

  async function checkForUpdates() {
    setBusy(true);
    setMessage(t("Checking the signed release feed…"));
    try {
      const result = await check();
      setUpdate(result);
      setMessage(result ? t("A signed update is available.") : t("SpotLifetime is up to date."));
    } catch (error) {
      setMessage(`${t("Update check failed. Download releases manually from GitHub.")} ${String(error)}`);
    } finally { setBusy(false); }
  }

  async function installUpdate() {
    if (!update || !window.confirm(`${t("Install verified update?")} SpotLifetime ${update.version}. ${t("The app will close to install the verified update.")}`)) return;
    setBusy(true);
    setMessage(t("Downloading and verifying the signed update…"));
    try {
      await update.downloadAndInstall();
      setMessage(t("Update installed. Restart SpotLifetime to finish."));
    } catch (error) {
      setMessage(`${t("Update was not installed.")} ${String(error)}`);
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
