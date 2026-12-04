mod history;
use std::{
    collections::HashSet,
    sync::{Mutex, OnceLock},
};
use tauri::{Emitter, Manager};

fn history_payload(path: &str, bytes: Vec<u8>) -> Result<Vec<u8>, String> {
    if !path.to_ascii_lowercase().ends_with(".zip") {
        return Ok(bytes);
    }
    use std::io::Read;
    let mut archive =
        zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| e.to_string())?;
    let mut records = Vec::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|e| e.to_string())?;
        if entry.name().to_ascii_lowercase().ends_with(".json") {
            let mut contents = String::new();
            entry
                .read_to_string(&mut contents)
                .map_err(|e| e.to_string())?;
            let mut file_records: Vec<serde_json::Value> =
                serde_json::from_str(&contents).map_err(|e| e.to_string())?;
            records.append(&mut file_records);
        }
    }
    if records.is_empty() {
        return Err("The ZIP archive contains no listening history records.".to_owned());
    }
    serde_json::to_vec(&records).map_err(|e| e.to_string())
}

mod database;

#[cfg(test)]
mod archive_tests {
    use super::history_payload;
    use std::io::Write;

    #[test]
    fn zip_history_files_are_combined_without_losing_occurrences() {
        let mut bytes = std::io::Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut bytes);
            let options = zip::write::SimpleFileOptions::default();
            zip.start_file("Streaming_History_Audio_0.json", options)
                .unwrap();
            zip.write_all(br#"[{"ts":"2024-01-01T00:00:00Z","ms_played":1000}]"#)
                .unwrap();
            zip.start_file("Streaming_History_Audio_1.json", options)
                .unwrap();
            zip.write_all(br#"[{"ts":"2024-01-02T00:00:00Z","ms_played":2000}]"#)
                .unwrap();
            zip.finish().unwrap();
        }
        let payload = history_payload("history.zip", bytes.into_inner()).unwrap();
        let records: Vec<serde_json::Value> = serde_json::from_slice(&payload).unwrap();
        assert_eq!(records.len(), 2);
    }
}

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
    let bytes = history_payload(&path, std::fs::read(&path).map_err(|e| e.to_string())?)?;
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
async fn get_advanced_analytics(
    database: tauri::State<'_, sqlx::SqlitePool>,
    profile_id: String,
    start_inclusive: String,
    end_exclusive: String,
) -> Result<database::AdvancedAnalytics, String> {
    database::advanced_analytics(&database, &profile_id, &start_inclusive, &end_exclusive).await
}

#[tauri::command]
async fn get_replay_summary(
    database: tauri::State<'_, sqlx::SqlitePool>,
    profile_id: String,
    period: String,
    year: Option<i32>,
    month: Option<u32>,
) -> Result<database::ReplaySummary, String> {
    database::replay_summary(&database, &profile_id, &period, year, month).await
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
async fn search_library(
    database: tauri::State<'_, sqlx::SqlitePool>,
    profile_id: String,
    kind: String,
    search: String,
    order_by: String,
    limit: i64,
    offset: i64,
) -> Result<Vec<database::LibraryItem>, String> {
    database::search_library(
        &database,
        &profile_id,
        &kind,
        &search,
        &order_by,
        limit,
        offset,
    )
    .await
}

#[tauri::command]
async fn get_history_page(
    database: tauri::State<'_, sqlx::SqlitePool>,
    profile_id: String,
    search: String,
    platform: Option<String>,
    start_inclusive: Option<String>,
    end_exclusive: Option<String>,
    newest_first: bool,
    limit: i64,
    offset: i64,
) -> Result<Vec<database::HistoryEntry>, String> {
    database::history_page(
        &database,
        &profile_id,
        &search,
        platform.as_deref(),
        start_inclusive.as_deref(),
        end_exclusive.as_deref(),
        newest_first,
        limit,
        offset,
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
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let app_data = app.path().app_data_dir()?;
            std::fs::create_dir_all(&app_data)?;
            let database_path = app_data.join("spotlifetime.sqlite");
            let database =
                tauri::async_runtime::block_on(
                    async move { database::connect(&database_path).await },
                )?;
            tauri::async_runtime::block_on(sqlx::query("INSERT OR IGNORE INTO profiles(id,name) VALUES('default','My listening history')").execute(&database))?;
            app.manage(database);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            desktop_runtime,
            import_history_file,
            cancel_history_import,
            get_listening_statistics,
            get_top_tracks,
            get_advanced_analytics,
            get_replay_summary,
            get_period_totals,
            get_top_artists,
            get_top_albums
            ,search_library,
            get_history_page
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
