use std::{
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use tauri::{
    Emitter, Manager, PhysicalPosition, WebviewUrl, WebviewWindowBuilder,
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};
use tauri_plugin_autostart::ManagerExt as AutostartManagerExt;
use tauri_plugin_notification::NotificationExt;

static CLOSE_TO_TRAY: AtomicBool = AtomicBool::new(false);
static TRACKER_NOTICE: OnceLock<Mutex<Option<&'static str>>> = OnceLock::new();
static TRAY_HIDDEN_AT: Mutex<Option<Instant>> = Mutex::new(None);

const TRAY_WINDOW: &str = "tray";
const TRAY_WIDTH: f64 = 368.0;
const TRAY_HEIGHT: f64 = 440.0;
const TRAY_MARGIN: f64 = 24.0;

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
        .on_menu_event(|app, event| run_tray_action(app, event.id().as_ref()))
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                rect,
                ..
            } = event
            {
                toggle_tray_panel(tray.app_handle(), rect);
            }
        })
        .build(app)?;
    Ok(())
}

pub fn create_tray_window(app: &tauri::App) -> tauri::Result<()> {
    WebviewWindowBuilder::new(app, TRAY_WINDOW, WebviewUrl::App("index.html".into()))
        .title("SpotLifetime")
        .inner_size(TRAY_WIDTH, TRAY_HEIGHT)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .visible(false)
        .build()?;
    Ok(())
}

pub fn hide_tray_panel(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window(TRAY_WINDOW) {
        if window.is_visible().unwrap_or(false) {
            *TRAY_HIDDEN_AT.lock().unwrap() = Some(Instant::now());
            let _ = window.hide();
        }
    }
}

pub fn on_tray_blur(window: &tauri::Window) {
    if window.label() == TRAY_WINDOW {
        hide_tray_panel(window.app_handle());
    }
}

fn toggle_tray_panel(app: &tauri::AppHandle, icon: tauri::Rect) {
    let Some(window) = app.get_webview_window(TRAY_WINDOW) else {
        return;
    };
    if window.is_visible().unwrap_or(false) {
        hide_tray_panel(app);
        return;
    }
    // Clicking the icon blurs the open panel first, so the click that closed it must not reopen it.
    if TRAY_HIDDEN_AT
        .lock()
        .unwrap()
        .is_some_and(|hidden| hidden.elapsed() < Duration::from_millis(300))
    {
        return;
    }
    let icon_position = icon.position.to_physical::<f64>(1.0);
    let icon_size = icon.size.to_physical::<f64>(1.0);
    let Ok(Some(monitor)) = app.monitor_from_point(icon_position.x, icon_position.y) else {
        return;
    };
    let scale = monitor.scale_factor();
    let area = monitor.work_area();
    let (area_x, area_y) = (area.position.x as f64, area.position.y as f64);
    let (area_width, area_height) = (area.size.width as f64, area.size.height as f64);
    let width = TRAY_WIDTH * scale;
    let height = TRAY_HEIGHT * scale;
    let margin = TRAY_MARGIN * scale;
    let gap = 8.0 * scale;
    let icon_center = icon_position.x + icon_size.width / 2.0;
    let x = (icon_center - width / 2.0).clamp(area_x, (area_x + area_width - width).max(area_x));
    let above = icon_position.y > area_y + area_height / 2.0;
    let y = if above {
        icon_position.y - height + margin - gap
    } else {
        icon_position.y + icon_size.height - margin + gap
    }
    .clamp(area_y, (area_y + area_height - height).max(area_y));
    let _ = window.set_position(PhysicalPosition::new(x.round() as i32, y.round() as i32));
    let _ = window.show();
    let _ = window.set_focus();
}

pub fn run_tray_action(app: &tauri::AppHandle, id: &str) {
    match id {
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
    }
}

#[tauri::command]
pub fn tray_action(app: tauri::AppHandle, id: String) {
    hide_tray_panel(&app);
    run_tray_action(&app, &id);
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
