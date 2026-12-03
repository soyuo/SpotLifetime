mod history;
use std::{
    collections::HashSet,
    sync::{Mutex, OnceLock},
};
use tauri::{Emitter, Manager};

mod database;

static CANCELLED_IMPORTS: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();

#[tauri::command]
fn desktop_runtime() -> RuntimeInfo {
    RuntimeInfo {
        app_name: "SpotLifetime".to_owned(),
        storage: "sqlite".to_owned(),
        mode: "local-first".to_owned(),
    }
}

#[tauri::command]
async fn import_history_file(
    app: tauri::AppHandle,
    database: tauri::State<'_, sqlx::SqlitePool>,
    profile_id: String,
    task_id: String,
    path: String,
) -> Result<database::ImportSummary, String> {
    let file_name = std::path::Path::new(&path)
        .file_name()
        .and_then(|v| v.to_str())
        .unwrap_or("history.json")
        .to_owned();
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let _ = app.emit(
        "import-progress",
        ImportProgress {
            phase: "validating",
            filename: &file_name,
            total: None,
            inserted: None,
            errors: None,
        },
    );
    let cancelled = CANCELLED_IMPORTS.get_or_init(|| Mutex::new(HashSet::new()));
    let result =
        database::import_history_cancellable(&database, &profile_id, &file_name, &bytes, || {
            cancelled.lock().unwrap().contains(&task_id)
        })
        .await;
    cancelled.lock().unwrap().remove(&task_id);
    let phase = if result.is_ok() {
        "completed"
    } else {
        "failed"
    };
    let _ = app.emit(
        "import-progress",
        ImportProgress {
            phase,
            filename: &file_name,
            total: result.as_ref().ok().map(|summary| summary.total),
            inserted: result.as_ref().ok().map(|summary| summary.inserted),
            errors: result.as_ref().ok().map(|summary| summary.errors),
        },
    );
    result
}

#[tauri::command]
async fn get_listening_statistics(
    database: tauri::State<'_, sqlx::SqlitePool>,
    profile_id: String,
    minimum_valid_ms: Option<i64>,
) -> Result<database::ListeningStatistics, String> {
    database::listening_statistics(&database, &profile_id, minimum_valid_ms.unwrap_or(30_000)).await
}

#[tauri::command]
async fn get_top_tracks(
    database: tauri::State<'_, sqlx::SqlitePool>,
    profile_id: String,
    start_inclusive: String,
    end_exclusive: String,
    limit: Option<i64>,
) -> Result<Vec<database::RankedMedia>, String> {
    database::top_tracks(
        &database,
        &profile_id,
        &start_inclusive,
        &end_exclusive,
        limit.unwrap_or(10),
    )
    .await
}

#[tauri::command]
async fn get_period_totals(
    database: tauri::State<'_, sqlx::SqlitePool>,
    profile_id: String,
    start_inclusive: String,
    end_exclusive: String,
    granularity: String,
) -> Result<Vec<database::PeriodTotal>, String> {
    database::period_totals(
        &database,
        &profile_id,
        &start_inclusive,
        &end_exclusive,
        &granularity,
    )
    .await
}

#[tauri::command]
async fn get_top_artists(
    database: tauri::State<'_, sqlx::SqlitePool>,
    profile_id: String,
    start_inclusive: String,
    end_exclusive: String,
    limit: Option<i64>,
) -> Result<Vec<database::RankedMedia>, String> {
    database::top_artists(
        &database,
        &profile_id,
        &start_inclusive,
        &end_exclusive,
        limit.unwrap_or(10),
    )
    .await
}

#[tauri::command]
async fn get_top_albums(
    database: tauri::State<'_, sqlx::SqlitePool>,
    profile_id: String,
    start_inclusive: String,
    end_exclusive: String,
    limit: Option<i64>,
) -> Result<Vec<database::RankedMedia>, String> {
    database::top_albums(
        &database,
        &profile_id,
        &start_inclusive,
        &end_exclusive,
        limit.unwrap_or(10),
    )
    .await
}

#[tauri::command]
fn cancel_history_import(task_id: String) {
    CANCELLED_IMPORTS
        .get_or_init(|| Mutex::new(HashSet::new()))
        .lock()
        .unwrap()
        .insert(task_id);
}

#[derive(serde::Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct ImportProgress<'a> {
    phase: &'a str,
    filename: &'a str,
    total: Option<i64>,
    inserted: Option<i64>,
    errors: Option<i64>,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct RuntimeInfo {
    app_name: String,
    storage: String,
    mode: String,
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let app_data = app.path().app_data_dir()?;
            std::fs::create_dir_all(&app_data)?;
            let database_path = app_data.join("spotlifetime.sqlite");
            let database =
                tauri::async_runtime::block_on(
                    async move { database::connect(&database_path).await },
                )?;
            app.manage(database);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            desktop_runtime,
            import_history_file,
            cancel_history_import,
            get_listening_statistics,
            get_top_tracks,
            get_period_totals,
            get_top_artists,
            get_top_albums
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
