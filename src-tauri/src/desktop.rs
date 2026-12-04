use std::sync::{
    Mutex, OnceLock,
    atomic::{AtomicBool, Ordering},
};

use tauri::{
    Emitter, Manager,
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};
use tauri_plugin_autostart::ManagerExt as AutostartManagerExt;
use tauri_plugin_notification::NotificationExt;

static CLOSE_TO_TRAY: AtomicBool = AtomicBool::new(false);
static TRACKER_NOTICE: OnceLock<Mutex<Option<&'static str>>> = OnceLock::new();

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopSettings {
    pub close_to_tray: bool,
    pub launch_on_startup: bool,
}

pub fn set_close_to_tray(enabled: bool) {
    CLOSE_TO_TRAY.store(enabled, Ordering::Relaxed);
}

pub fn close_to_tray() -> bool {
    CLOSE_TO_TRAY.load(Ordering::Relaxed)
}

pub fn install_tray(app: &mut tauri::App) -> tauri::Result<()> {
    let open = MenuItem::with_id(
        app,
        "open",
        "Open Dashboard",
        true,
        Some("CmdOrCtrl+Shift+O"),
    )?;
    let toggle = MenuItem::with_id(app, "toggle", "Start / Pause Tracking", true, None::<&str>)?;
    let import = MenuItem::with_id(app, "import", "Import Data", true, Some("CmdOrCtrl+O"))?;
    let settings = MenuItem::with_id(app, "settings", "Settings", true, Some("CmdOrCtrl+,"))?;
    let separator = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", "Quit SpotLifetime", true, Some("CmdOrCtrl+Q"))?;
    let menu = Menu::with_items(
        app,
        &[&open, &toggle, &import, &settings, &separator, &quit],
    )?;
    let icon = app
        .default_window_icon()
        .cloned()
        .ok_or_else(|| tauri::Error::AssetNotFound("default window icon".into()))?;

    TrayIconBuilder::with_id("spotlifetime")
        .icon(icon)
        .tooltip("SpotLifetime · Tracker disabled")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => show_main_window(app),
            "toggle" => {
                let _ = app.emit("tray-toggle-tracking", ());
            }
            "import" => {
                show_main_window(app);
                let _ = app.emit("tray-import", ());
            }
            "settings" => {
                show_main_window(app);
                let _ = app.emit("tray-open-settings", ());
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if matches!(
                event,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
            ) {
                show_main_window(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

pub fn show_main_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

pub fn notify_if_hidden(app: &tauri::AppHandle, title: &str, body: &str) {
    if app
        .get_webview_window("main")
        .is_some_and(|window| !window.is_visible().unwrap_or(true))
    {
        let _ = app.notification().builder().title(title).body(body).show();
    }
}

pub fn set_tracker_tooltip(app: &tauri::AppHandle, state: &str) {
    if let Some(tray) = app.tray_by_id("spotlifetime") {
        let _ = tray.set_tooltip(Some(format!("SpotLifetime · Tracker {state}")));
    }
}

pub fn notify_tracker_problem(
    app: &tauri::AppHandle,
    state: &'static str,
    title: &str,
    body: &str,
) {
    let mut previous = TRACKER_NOTICE
        .get_or_init(|| Mutex::new(None))
        .lock()
        .unwrap();
    if *previous != Some(state) {
        *previous = Some(state);
        notify_if_hidden(app, title, body);
    }
}

pub fn clear_tracker_problem() {
    *TRACKER_NOTICE
        .get_or_init(|| Mutex::new(None))
        .lock()
        .unwrap() = None;
}

#[tauri::command]
pub async fn get_desktop_settings(
    app: tauri::AppHandle,
    database: tauri::State<'_, sqlx::SqlitePool>,
) -> Result<DesktopSettings, String> {
    let settings = crate::database::read_app_settings(&database).await?;
    Ok(DesktopSettings {
        close_to_tray: settings.close_to_tray,
        launch_on_startup: app
            .autolaunch()
            .is_enabled()
            .map_err(|error| error.to_string())?,
    })
}

#[tauri::command]
pub fn set_launch_on_startup(app: tauri::AppHandle, enabled: bool) -> Result<(), String> {
    if enabled {
        app.autolaunch().enable().map_err(|error| error.to_string())
    } else {
        app.autolaunch()
            .disable()
            .map_err(|error| error.to_string())
    }
}
