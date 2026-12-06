import { useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { useI18n } from "./i18n";
import { NavIcon } from "./NavIcon";

type Notification = {
  id: string;
  profileId: string;
  category: string;
  title: string;
  message: string;
  relatedRoute: string | null;
  createdAt: string;
  readAt: string | null;
};

export function NotificationCenter({ profileId, onNavigate }: { profileId: string; onNavigate: (route: string) => void }) {
  const { t, language } = useI18n();
  const client = useQueryClient();
  const [open, setOpen] = useState(false);
  const [actionError, setActionError] = useState(false);
  const notifications = useQuery({
    queryKey: ["notifications", profileId],
    queryFn: () => invoke<Notification[]>("get_notifications", { profileId }),
    enabled: isTauri(),
  });
  const unreadCount = useQuery({
    queryKey: ["notification-count", profileId],
    queryFn: () => invoke<number>("get_unread_notification_count", { profileId }),
    enabled: isTauri(),
  });
  const refresh = () => Promise.all([
    client.invalidateQueries({ queryKey: ["notifications", profileId] }),
    client.invalidateQueries({ queryKey: ["notification-count", profileId] }),
  ]);
  const markRead = async (id?: string) => {
    try {
      await invoke("mark_notification_read", { profileId, notificationId: id ?? null });
      setActionError(false);
      await refresh();
    } catch {
      setActionError(true);
    }
  };
  const remove = async (id?: string) => {
    try {
      await invoke("delete_notifications", { profileId, notificationId: id ?? null });
      setActionError(false);
      await refresh();
    } catch {
      setActionError(true);
    }
  };

  return <div className="notification-center">
    <button type="button" className="notification-trigger" aria-label={`${t("Notifications")}${(unreadCount.data ?? 0) > 0 ? `, ${unreadCount.data} ${t("unread")}` : ""}`} aria-expanded={open} onClick={() => setOpen(!open)}>
      <NavIcon name="bell" />{(unreadCount.data ?? 0) > 0 && <span className="notification-count" aria-hidden="true">{unreadCount.data}</span>}
    </button>
    <span className="sr-only" role="status" aria-live="polite">{(unreadCount.data ?? 0) > 0 ? `${unreadCount.data} ${t("unread notifications")}` : ""}</span>
    {open && <section className="notification-panel" aria-label={t("Notifications")}>
      <header><h2>{t("Notifications")}</h2><button type="button" onClick={() => void markRead()}>{t("Mark all read")}</button></header>
      <div className="notification-actions"><button type="button" onClick={() => void remove()}>{t("Clear all")}</button></div>
      {actionError && <p role="alert">{t("Could not update notifications")}</p>}
      {notifications.isLoading ? <p role="status">{t("Loading")}</p> : notifications.isError ? <p role="alert">{t("Could not load notifications")}</p> : !notifications.data?.length ? <p>{t("No notifications yet")}</p> : <ul>
        {notifications.data.map(item => <li key={item.id} className={item.readAt ? "read" : "unread"}>
          <div><strong>{t(item.title)}</strong><p>{t(item.message)}</p><time dateTime={item.createdAt}>{new Date(item.createdAt).toLocaleString(language === "ko" ? "ko-KR" : "en-US")}</time></div>
          <div className="notification-item-actions">
            {!item.readAt && <button type="button" aria-label={`${t("Mark read")}: ${t(item.title)}`} onClick={() => void markRead(item.id)}>{t("Mark read")}</button>}
            {item.relatedRoute && <button type="button" onClick={() => { if (item.relatedRoute) { setOpen(false); onNavigate(item.relatedRoute); } }}>{t("Open")}</button>}
            <button type="button" aria-label={`${t("Delete")}: ${t(item.title)}`} onClick={() => void remove(item.id)}>{t("Delete")}</button>
          </div>
        </li>)}
      </ul>}
    </section>}
  </div>;
}
