mod automatic_backup;
mod backup;
mod desktop;
mod history;
mod jobs;

#[cfg(test)]
mod updater_signature_tests {
    use base64::Engine;
    use minisign_verify::{PublicKey, Signature};

    #[test]
    fn signed_update_verifies_and_tampered_payload_is_rejected() {
        let public_key = PublicKey::decode(include_str!("../tests/fixtures/updater.pub"))
            .expect("pinned updater key fixture should parse");
        let encoded = include_str!("../tests/fixtures/updater-signature.txt.sig");
        let decoded = base64::engine::general_purpose::STANDARD
            .decode(encoded.trim())
            .expect("Tauri signature envelope should be base64");
        let signature =
            Signature::decode(std::str::from_utf8(&decoded).expect("signature should be UTF-8"))
                .expect("signed updater fixture should parse");
        let payload = include_bytes!("../tests/fixtures/updater-signature.txt");

        assert!(public_key.verify(payload, &signature, true).is_ok());
        assert!(
            public_key
                .verify(b"tampered update payload", &signature, true)
                .is_err()
        );
    }
}
use std::sync::{Mutex, OnceLock};
use tauri::{Emitter, Manager};
use tokio::io::AsyncWriteExt;

struct PlaybackSample {
    uri: String,
    device_id: String,
    progress_ms: u64,
    duration_ms: Option<u64>,
    sampled_at: std::time::Instant,
}
static LAST_SPOTIFY_SAMPLE: OnceLock<Mutex<Option<PlaybackSample>>> = OnceLock::new();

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
        if entry
            .name()
            .map_err(|error| error.to_string())?
            .to_ascii_lowercase()
            .ends_with(".json")
        {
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
mod spotify_auth;

#[cfg(test)]
mod archive_tests {
    use super::{history_json_files, history_payload};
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

    #[test]
    fn folder_scan_is_recursive_sorted_and_only_includes_json_files() {
        let root = tempfile::tempdir().unwrap();
        let nested = root.path().join("nested");
        std::fs::create_dir(&nested).unwrap();
        std::fs::write(root.path().join("b.json"), "[]").unwrap();
        std::fs::write(nested.join("a.JSON"), "[]").unwrap();
        std::fs::write(nested.join("notes.txt"), "ignored").unwrap();
        let files = history_json_files(root.path()).unwrap();
        assert_eq!(files.len(), 2);
        assert!(files[0].ends_with("b.json"));
        assert!(files[1].ends_with("a.JSON"));
    }
}

#[cfg(test)]
mod folder_import_tests {
    use super::{history_json_files, import_history_files};
    use crate::database;
    use sqlx::sqlite::SqlitePoolOptions;
    use std::cell::Cell;

    async fn pool() -> sqlx::SqlitePool {
        let pool = SqlitePoolOptions::new()
            .connect("sqlite::memory:")
            .await
            .unwrap();
        database::migrate(&pool).await.unwrap();
        database::create_profile(&pool, "p", "Profile")
            .await
            .unwrap();
        pool
    }

    #[tokio::test]
    async fn folder_import_continues_after_invalid_file_and_skips_duplicate_content() {
        let root = tempfile::tempdir().unwrap();
        let valid = include_str!("../../fixtures/spotify-history/extended-audio.json");
        std::fs::write(root.path().join("a-invalid.json"), "not json").unwrap();
        std::fs::write(root.path().join("b.json"), valid).unwrap();
        std::fs::write(root.path().join("c.json"), valid).unwrap();
        let pool = pool().await;
        let summary = import_history_files(
            &pool,
            "p",
            history_json_files(root.path()).unwrap(),
            || false,
            |_, _| {},
        )
        .await
        .unwrap();
        assert_eq!(summary.files, 3);
        assert_eq!(summary.errors, 1);
        assert_eq!(summary.skipped, 1);
        assert_eq!(summary.inserted, 2);
    }

    #[tokio::test]
    async fn folder_cancellation_preserves_completed_file_and_stops_before_next() {
        let root = tempfile::tempdir().unwrap();
        let valid = include_str!("../../fixtures/spotify-history/extended-audio.json");
        std::fs::write(root.path().join("a.json"), valid).unwrap();
        std::fs::write(root.path().join("b.json"), valid.replace("1000", "2000")).unwrap();
        let pool = pool().await;
        let cancelled = Cell::new(false);
        let result = import_history_files(
            &pool,
            "p",
            history_json_files(root.path()).unwrap(),
            || cancelled.get(),
            |_, phase| {
                if phase == "completed" {
                    cancelled.set(true);
                }
            },
        )
        .await;
        assert!(result.unwrap_err().contains("cancelled"));
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM streams WHERE profile_id='p'")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(count, 2);
    }
}

#[tauri::command]
fn desktop_runtime() -> RuntimeInfo {
    RuntimeInfo {
        app_name: "SpotLifetime".to_owned(),
        storage: "sqlite".to_owned(),
        mode: "local-first".to_owned(),
    }
}

#[tauri::command]
fn quit_app(app: tauri::AppHandle) {
    app.exit(0);
}

#[tauri::command]
async fn import_history_file(
    app: tauri::AppHandle,
    database: tauri::State<'_, sqlx::SqlitePool>,
    jobs: tauri::State<'_, jobs::JobManager>,
    profile_id: String,
    task_id: String,
    path: String,
) -> Result<database::ImportSummary, String> {
    let file_name = std::path::Path::new(&path)
        .file_name()
        .and_then(|v| v.to_str())
        .unwrap_or("history.json")
        .to_owned();
    let raw = tokio::fs::read(&path).await.map_err(|e| e.to_string())?;
    let archive_path = path.clone();
    let bytes = tokio::task::spawn_blocking(move || history_payload(&archive_path, raw))
        .await
        .map_err(|e| e.to_string())??;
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
    let _permit = jobs.start(&task_id, "history-import").await?;
    let result =
        database::import_history_cancellable(&database, &profile_id, &file_name, &bytes, || {
            jobs.is_cancelled(&task_id)
        })
        .await;
    jobs.progress(&task_id, 1, Some(1), Some("Import finished".into()));
    jobs.finish(&task_id, &result.as_ref().map(|_| ()).map_err(Clone::clone));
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
    if let Ok(summary) = &result {
        desktop::notify_if_hidden(
            &app,
            "Import complete",
            &format!("Added {} records from {}.", summary.inserted, file_name),
        );
    }
    let notification = match &result {
        Ok(summary) => {
            database::create_notification(
                &database,
                &profile_id,
                "import",
                "Import complete",
                &format!("Added {} records from {}.", summary.inserted, file_name),
                Some("history"),
                Some(&format!("history-import:{task_id}")),
            )
            .await
        }
        Err(error) => {
            database::create_notification(
                &database,
                &profile_id,
                "import",
                "Import failed",
                error,
                Some("history"),
                Some(&format!("history-import:{task_id}")),
            )
            .await
        }
    };
    if let Err(error) = notification {
        eprintln!("Failed to save import notification: {error}");
    }
    result
}

fn history_json_files(root: &std::path::Path) -> Result<Vec<std::path::PathBuf>, String> {
    let mut pending = vec![root.to_path_buf()];
    let mut files = Vec::new();
    while let Some(directory) = pending.pop() {
        for entry in std::fs::read_dir(&directory).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let kind = entry.file_type().map_err(|e| e.to_string())?;
            if kind.is_dir() {
                pending.push(entry.path());
            } else if kind.is_file()
                && entry
                    .path()
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
            {
                files.push(entry.path());
            }
        }
    }
    files.sort();
    Ok(files)
}

#[derive(Debug, serde::Serialize)]
struct FolderImportSummary {
    files: usize,
    inserted: i64,
    errors: i64,
    skipped: usize,
}

async fn import_history_files(
    database: &sqlx::SqlitePool,
    profile_id: &str,
    files: Vec<std::path::PathBuf>,
    mut is_cancelled: impl FnMut() -> bool,
    mut on_file: impl FnMut(&str, &str),
) -> Result<FolderImportSummary, String> {
    let mut summary = FolderImportSummary {
        files: files.len(),
        inserted: 0,
        errors: 0,
        skipped: 0,
    };
    for file in files {
        if is_cancelled() {
            return Err("Folder import cancelled; completed files remain imported.".into());
        }
        let filename = file
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("history.json")
            .to_owned();
        let raw = tokio::fs::read(&file).await.map_err(|e| e.to_string())?;
        let archive_path = filename.clone();
        let bytes = tokio::task::spawn_blocking(move || history_payload(&archive_path, raw))
            .await
            .map_err(|e| e.to_string())??;
        on_file(&filename, "validating");
        match database::import_history_cancellable(
            database,
            profile_id,
            &filename,
            &bytes,
            &mut is_cancelled,
        )
        .await
        {
            Ok(file_summary) => {
                summary.inserted += file_summary.inserted;
                summary.errors += file_summary.errors;
                summary.skipped += usize::from(file_summary.skipped);
                on_file(&filename, "completed");
            }
            Err(error) if error.contains("cancelled") => return Err(error),
            Err(_) => {
                summary.errors += 1;
                on_file(&filename, "failed");
            }
        }
    }
    Ok(summary)
}

#[tauri::command]
async fn import_history_folder(
    app: tauri::AppHandle,
    database: tauri::State<'_, sqlx::SqlitePool>,
    jobs: tauri::State<'_, jobs::JobManager>,
    profile_id: String,
    task_id: String,
    path: String,
) -> Result<FolderImportSummary, String> {
    let root = std::path::PathBuf::from(&path);
    let files = tokio::task::spawn_blocking(move || history_json_files(&root))
        .await
        .map_err(|e| e.to_string())??;
    if files.is_empty() {
        return Err("The selected folder contains no JSON history files.".into());
    }
    let _permit = jobs.start(&task_id, "history-folder-import").await?;
    let total_files = files.len() as u64;
    let mut completed_files = 0;
    let result = import_history_files(
        &database,
        &profile_id,
        files,
        || jobs.is_cancelled(&task_id),
        |filename, phase| {
            if phase == "completed" || phase == "failed" {
                completed_files += 1;
            }
            jobs.progress(
                &task_id,
                completed_files,
                Some(total_files),
                Some(format!("{phase}: {filename}")),
            );
            let _ = app.emit(
                "import-progress",
                ImportProgress {
                    phase,
                    filename,
                    total: None,
                    inserted: None,
                    errors: None,
                },
            );
        },
    )
    .await;
    jobs.finish(&task_id, &result.as_ref().map(|_| ()).map_err(Clone::clone));
    let (title, message) = match &result {
        Ok(summary) if summary.errors == 0 => (
            "Import complete",
            format!(
                "Added {} records from {} files; skipped {}.",
                summary.inserted, summary.files, summary.skipped
            ),
        ),
        Ok(summary) => (
            "Import complete",
            format!(
                "Added {} records from {} files with {} errors; skipped {}.",
                summary.inserted, summary.files, summary.errors, summary.skipped
            ),
        ),
        Err(error) => ("Import failed", error.clone()),
    };
    if let Err(error) = database::create_notification(
        &database,
        &profile_id,
        "import",
        title,
        &message,
        Some("history"),
        Some(&format!("history-folder-import:{task_id}")),
    )
    .await
    {
        eprintln!("Failed to save folder import notification: {error}");
    }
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
async fn get_overview_data_status(
    database: tauri::State<'_, sqlx::SqlitePool>,
    profile_id: String,
) -> Result<database::OverviewDataStatus, String> {
    database::overview_data_status(&database, &profile_id).await
}

#[tauri::command]
async fn get_overview_daily_activity(
    database: tauri::State<'_, sqlx::SqlitePool>,
    profile_id: String,
    start_inclusive: String,
    end_exclusive: String,
) -> Result<database::OverviewDailyActivity, String> {
    database::overview_daily_activity(&database, &profile_id, &start_inclusive, &end_exclusive)
        .await
}

#[tauri::command]
async fn get_top_tracks(
    database: tauri::State<'_, sqlx::SqlitePool>,
    profile_id: String,
    start_inclusive: String,
    end_exclusive: String,
    limit: Option<i64>,
) -> Result<Vec<database::RankedMedia>, String> {
    let rows = database::top_tracks(
        &database,
        &profile_id,
        &start_inclusive,
        &end_exclusive,
        limit.unwrap_or(10),
    )
    .await?;
    database::with_images(&database, rows, "SELECT al.image_path FROM media_items m JOIN albums al ON al.id=m.album_id WHERE m.id=?").await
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
    let rows = database::top_artists(
        &database,
        &profile_id,
        &start_inclusive,
        &end_exclusive,
        limit.unwrap_or(10),
    )
    .await?;
    database::with_images(&database, rows, "SELECT image_path FROM artists WHERE id=?").await
}

#[tauri::command]
async fn get_top_albums(
    database: tauri::State<'_, sqlx::SqlitePool>,
    profile_id: String,
    start_inclusive: String,
    end_exclusive: String,
    limit: Option<i64>,
) -> Result<Vec<database::RankedMedia>, String> {
    let rows = database::top_albums(
        &database,
        &profile_id,
        &start_inclusive,
        &end_exclusive,
        limit.unwrap_or(10),
    )
    .await?;
    database::with_images(&database, rows, "SELECT image_path FROM albums WHERE id=?").await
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
async fn get_catalog_page(
    database: tauri::State<'_, sqlx::SqlitePool>,
    profile_id: String,
    kind: String,
    search: String,
    order_by: String,
    start_inclusive: Option<String>,
    end_exclusive: Option<String>,
    limit: i64,
    offset: i64,
) -> Result<Vec<database::CatalogItem>, String> {
    database::catalog_page(
        &database,
        &profile_id,
        &kind,
        &search,
        &order_by,
        start_inclusive.as_deref(),
        end_exclusive.as_deref(),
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
    source: Option<String>,
    status: Option<String>,
    skipped: Option<bool>,
    shuffle: Option<bool>,
    offline: Option<bool>,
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
        source.as_deref(),
        status.as_deref(),
        skipped,
        shuffle,
        offline,
        start_inclusive.as_deref(),
        end_exclusive.as_deref(),
        newest_first,
        limit,
        offset,
    )
    .await
}

#[tauri::command]
async fn get_notifications(
    pool: tauri::State<'_, sqlx::SqlitePool>,
    profile_id: String,
) -> Result<Vec<database::Notification>, String> {
    database::list_notifications(&pool, &profile_id).await
}

#[tauri::command]
async fn get_unread_notification_count(
    pool: tauri::State<'_, sqlx::SqlitePool>,
    profile_id: String,
) -> Result<i64, String> {
    database::unread_notification_count(&pool, &profile_id).await
}

#[tauri::command]
async fn mark_notification_read(
    pool: tauri::State<'_, sqlx::SqlitePool>,
    profile_id: String,
    notification_id: Option<String>,
) -> Result<(), String> {
    database::set_notification_read(&pool, &profile_id, notification_id.as_deref()).await
}

#[tauri::command]
async fn delete_notifications(
    pool: tauri::State<'_, sqlx::SqlitePool>,
    profile_id: String,
    notification_id: Option<String>,
) -> Result<(), String> {
    database::delete_notifications(&pool, &profile_id, notification_id.as_deref()).await
}

#[tauri::command]
async fn record_notification(
    pool: tauri::State<'_, sqlx::SqlitePool>,
    profile_id: String,
    category: String,
    title: String,
    message: String,
    related_route: Option<String>,
    event_key: String,
) -> Result<(), String> {
    database::create_notification(
        &pool,
        &profile_id,
        &category,
        &title,
        &message,
        related_route.as_deref(),
        Some(&event_key),
    )
    .await
}

#[tauri::command]
fn cancel_history_import(
    task_id: String,
    jobs: tauri::State<'_, jobs::JobManager>,
) -> Result<bool, String> {
    jobs.cancel(&task_id)
}

#[tauri::command]
fn get_background_job(
    job_id: String,
    jobs: tauri::State<'_, jobs::JobManager>,
) -> Result<Option<jobs::JobSnapshot>, String> {
    jobs.get(&job_id)
}

#[tauri::command]
fn cancel_background_job(
    job_id: String,
    jobs: tauri::State<'_, jobs::JobManager>,
) -> Result<bool, String> {
    jobs.cancel(&job_id)
}

#[tauri::command]
async fn connect_spotify(
    app: tauri::AppHandle,
    client_id: String,
    profile_id: String,
    database: tauri::State<'_, sqlx::SqlitePool>,
) -> Result<(), String> {
    let result = spotify_auth::connect(client_id, app).await;
    let (title, message) = match &result {
        Ok(()) => (
            "Spotify connected",
            "Spotify is connected for this profile.",
        ),
        Err(_) => (
            "Spotify connection failed",
            "Spotify could not be connected. Check Settings and try again.",
        ),
    };
    if let Err(error) = database::create_notification(
        &database,
        &profile_id,
        "spotify",
        title,
        message,
        Some("settings"),
        Some("spotify-connection"),
    )
    .await
    {
        eprintln!("Could not persist Spotify connection notification: {error}");
    }
    result
}

#[tauri::command]
async fn disconnect_spotify(
    profile_id: String,
    database: tauri::State<'_, sqlx::SqlitePool>,
) -> Result<(), String> {
    let result = spotify_auth::disconnect();
    let (title, message) = match &result {
        Ok(()) => ("Spotify disconnected", "Saved Spotify tokens were removed."),
        Err(_) => (
            "Spotify disconnect failed",
            "Saved Spotify tokens could not be removed.",
        ),
    };
    if let Err(error) = database::create_notification(
        &database,
        &profile_id,
        "spotify",
        title,
        message,
        Some("settings"),
        Some("spotify-connection"),
    )
    .await
    {
        eprintln!("Could not persist Spotify disconnect notification: {error}");
    }
    result
}

#[tauri::command]
async fn enrich_spotify_artists(
    client_id: String,
    database: tauri::State<'_, sqlx::SqlitePool>,
) -> Result<usize, String> {
    let missing = database::artists_without_images(&database, 50).await?;
    let images = spotify_auth::artist_images(&client_id, &missing).await?;
    database::save_artist_images(&database, &images).await?;
    Ok(images.len())
}

#[tauri::command]
async fn enrich_spotify_albums(
    client_id: String,
    database: tauri::State<'_, sqlx::SqlitePool>,
) -> Result<usize, String> {
    let missing = database::tracks_without_album_images(&database, 100).await?;
    let mut saved = 0;
    for chunk in missing.chunks(10) {
        let albums = spotify_auth::track_albums(&client_id, chunk).await?;
        let mut connection = database.acquire().await.map_err(|e| e.to_string())?;
        for (track_uri, album) in &albums {
            database::save_album_metadata(&mut connection, track_uri, album).await?;
        }
        saved += albums.len();
    }
    Ok(saved)
}

#[tauri::command]
async fn recover_spotify_recent_plays(
    client_id: String,
    profile_id: String,
    database: tauri::State<'_, sqlx::SqlitePool>,
) -> Result<u64, String> {
    let plays = spotify_auth::recently_played(&client_id).await?;
    database::record_recent_plays(&database, &profile_id, &plays).await
}

#[tauri::command]
async fn get_spotify_playback(
    app: tauri::AppHandle,
    client_id: String,
    profile_id: String,
    database: tauri::State<'_, sqlx::SqlitePool>,
) -> Result<Option<spotify_auth::CurrentPlayback>, String> {
    let playback = match spotify_auth::current_playback(&client_id).await {
        Ok(playback) => playback,
        Err(error) => {
            if error.contains("429") {
                desktop::set_tracker_tooltip(&app, "rate limited");
                desktop::notify_tracker_problem(
                    &app,
                    "rate-limited",
                    "Spotify is rate limiting SpotLifetime",
                    "Tracking will retry automatically. Keep SpotLifetime open in the tray.",
                );
            } else if error.contains("401") {
                desktop::set_tracker_tooltip(&app, "reconnect required");
                desktop::notify_tracker_problem(
                    &app,
                    "reconnect",
                    "Reconnect Spotify",
                    "Open SpotLifetime settings and reconnect your Spotify account.",
                );
            } else {
                desktop::set_tracker_tooltip(&app, "error");
                desktop::notify_tracker_problem(
                    &app,
                    "error",
                    "Spotify tracking paused",
                    "Open SpotLifetime settings to review the tracker status.",
                );
            }
            let (title, message) = if error.contains("429") {
                (
                    "Spotify tracking paused",
                    "Spotify is rate limiting tracking. It will retry automatically.",
                )
            } else if error.contains("401") {
                (
                    "Reconnect Spotify",
                    "Reconnect Spotify in Settings to resume tracking.",
                )
            } else {
                (
                    "Spotify tracking paused",
                    "Review Spotify tracking status in Settings.",
                )
            };
            if let Err(notification_error) = database::create_notification(
                &database,
                &profile_id,
                "tracking",
                title,
                message,
                Some("settings"),
                Some("spotify-tracker:problem"),
            )
            .await
            {
                eprintln!("Failed to save tracker notification: {notification_error}");
            }
            return Err(error);
        }
    };
    desktop::clear_tracker_problem();
    desktop::set_tracker_tooltip(
        &app,
        playback
            .as_ref()
            .map(|state| match state.state {
                spotify_auth::TrackerState::Playing => "playing",
                spotify_auth::TrackerState::Paused => "paused",
                _ => "idle",
            })
            .unwrap_or("idle"),
    );
    let current = playback
        .as_ref()
        .filter(|p| {
            p.uri
                .as_deref()
                .is_some_and(|uri| uri.starts_with("spotify:track:"))
        })
        .and_then(|p| {
            Some((
                p.uri.clone()?,
                p.progress_ms?,
                p.device_id.clone().unwrap_or_default(),
            ))
        });
    let previous = {
        let mut last = LAST_SPOTIFY_SAMPLE
            .get_or_init(|| Mutex::new(None))
            .lock()
            .map_err(|e| e.to_string())?;
        let old = last.take();
        if let Some((uri, progress_ms, device_id)) = current.as_ref() {
            *last = Some(PlaybackSample {
                uri: uri.clone(),
                device_id: device_id.clone(),
                progress_ms: *progress_ms,
                duration_ms: playback.as_ref().and_then(|p| p.duration_ms),
                sampled_at: std::time::Instant::now(),
            });
        }
        old
    };
    let previous = match previous {
        Some(previous) => Some(previous),
        None => {
            let stored = database::get_live_session(&database, "default").await?;
            stored.and_then(|sample| {
                if current
                    .as_ref()
                    .is_none_or(|(_, _, device_id)| device_id != &sample.device_id)
                {
                    return None;
                }
                let observed_at = time::OffsetDateTime::parse(
                    &sample.observed_at,
                    &time::format_description::well_known::Rfc3339,
                )
                .ok()?;
                let elapsed = (time::OffsetDateTime::now_utc() - observed_at).whole_milliseconds();
                if !(0..=60_000).contains(&elapsed) {
                    return None;
                }
                Some(PlaybackSample {
                    uri: sample.spotify_uri,
                    device_id: sample.device_id,
                    progress_ms: sample.progress_ms.max(0) as u64,
                    duration_ms: None,
                    sampled_at: std::time::Instant::now()
                        .checked_sub(std::time::Duration::from_millis(elapsed as u64))?,
                })
            })
        }
    };
    if let (Some(previous), Some(now)) = (previous, current.as_ref()) {
        if playback.as_ref().is_some_and(|p| p.is_playing)
            && previous.device_id == now.2
            && (previous.uri != now.0 || now.1 < previous.progress_ms)
        {
            if let Some(duration) = previous.duration_ms {
                if finished_naturally(
                    previous.progress_ms,
                    duration,
                    previous.sampled_at.elapsed().as_millis() as u64,
                    now.1,
                ) {
                    database::complete_live_play(&database, "default", &previous.uri, duration)
                        .await?;
                }
            }
        }
        if playback.as_ref().is_some_and(|p| p.is_playing)
            && previous.uri == now.0
            && previous.device_id == now.2
            && now.1 > previous.progress_ms
        {
            let observed = estimated_interval_ms(
                &previous.uri,
                previous.progress_ms,
                &now.0,
                now.1,
                previous.sampled_at.elapsed().as_millis() as u64,
            );
            if let Some(observed) = observed {
                let ended = time::OffsetDateTime::now_utc();
                let started = ended - time::Duration::milliseconds(observed as i64);
                let ended = ended
                    .format(&time::format_description::well_known::Rfc3339)
                    .map_err(|e| e.to_string())?;
                let started = started
                    .format(&time::format_description::well_known::Rfc3339)
                    .map_err(|e| e.to_string())?;
                database::record_live_estimate(
                    &database,
                    "default",
                    &now.0,
                    playback
                        .as_ref()
                        .and_then(|p| p.title.as_deref())
                        .unwrap_or("Unknown track"),
                    &ended,
                    &started,
                    observed,
                )
                .await?;
                if let Some(platform) = playback.as_ref().and_then(|p| p.platform.as_deref()) {
                    database::set_live_platform(&database, &now.0, platform).await?;
                }
                if let Some(album) = playback.as_ref().and_then(|p| p.album.as_ref()) {
                    let mut connection = database.acquire().await.map_err(|e| e.to_string())?;
                    database::save_album_metadata(&mut connection, &now.0, album).await?;
                }
            }
        }
    }
    if let Some((uri, progress_ms, device_id)) = current {
        let observed_at = time::OffsetDateTime::now_utc()
            .format(&time::format_description::well_known::Rfc3339)
            .map_err(|e| e.to_string())?;
        database::save_live_session(
            &database,
            "default",
            &device_id,
            &uri,
            playback
                .as_ref()
                .and_then(|p| p.title.as_deref())
                .unwrap_or("Unknown track"),
            progress_ms,
            &observed_at,
            if playback.as_ref().is_some_and(|p| p.is_playing) {
                "PLAYING"
            } else {
                "PAUSED"
            },
        )
        .await?;
    } else {
        database::clear_live_session(&database, "default").await?;
    }
    Ok(playback)
}

#[tauri::command]
async fn get_app_settings(
    database: tauri::State<'_, sqlx::SqlitePool>,
) -> Result<database::AppSettings, String> {
    database::read_app_settings(&database).await
}

#[tauri::command]
fn get_database_location(database_path: tauri::State<'_, std::path::PathBuf>) -> String {
    database_path.to_string_lossy().into_owned()
}

#[tauri::command]
async fn create_local_backup(
    path: String,
    profile_id: String,
    database: tauri::State<'_, sqlx::SqlitePool>,
    database_path: tauri::State<'_, std::path::PathBuf>,
    jobs: tauri::State<'_, jobs::JobManager>,
    job_id: String,
) -> Result<(), String> {
    let _permit = jobs.start(&job_id, "backup-create").await?;
    let result = async {
        let settings = database::read_app_settings(&database).await?;
        let settings = serde_json::to_string(&settings).map_err(|e| e.to_string())?;
        let source = database_path.inner().clone();
        let archive = tokio::task::spawn_blocking(move || backup::create(&source, &settings))
            .await
            .map_err(|e| e.to_string())??;
        tokio::fs::write(path, archive)
            .await
            .map_err(|e| e.to_string())
    }
    .await;
    jobs.finish(&job_id, &result);
    let (title, message) = match &result {
        Ok(()) => (
            "Backup complete",
            "A verified local backup archive was created.".to_owned(),
        ),
        Err(error) => ("Backup failed", error.clone()),
    };
    if let Err(error) = database::create_notification(
        &database,
        &profile_id,
        "backup",
        title,
        &message,
        Some("settings"),
        Some(&job_id),
    )
    .await
    {
        eprintln!("Failed to save backup notification: {error}");
    }
    result
}

#[tauri::command]
async fn restore_local_backup(
    path: String,
    database: tauri::State<'_, sqlx::SqlitePool>,
    database_path: tauri::State<'_, std::path::PathBuf>,
    jobs: tauri::State<'_, jobs::JobManager>,
    job_id: String,
) -> Result<database::AppSettings, String> {
    let _permit = jobs.start(&job_id, "backup-restore").await?;
    let result = async {
        let bytes = tokio::fs::read(path).await.map_err(|e| e.to_string())?;
        let target = database_path.inner().clone();
        let settings = tokio::task::spawn_blocking(move || backup::restore(&target, &bytes))
            .await
            .map_err(|e| e.to_string())??;
        let settings: database::AppSettings =
            serde_json::from_str(&settings).map_err(|e| e.to_string())?;
        for (key, value) in [
            ("theme", settings.theme.as_str()),
            ("time-format", settings.time_format.as_str()),
            ("listening-unit", settings.listening_unit.as_str()),
            ("language", settings.language.as_str()),
            ("spotify-client-id", settings.spotify_client_id.as_str()),
            (
                "spotify-live-tracking",
                if settings.spotify_live_tracking {
                    "true"
                } else {
                    "false"
                },
            ),
        ] {
            database::write_app_setting(&database, key, value).await?;
        }
        Ok(settings)
    }
    .await;
    jobs.finish(&job_id, &result.as_ref().map(|_| ()).map_err(Clone::clone));
    result
}

#[tauri::command]
async fn set_app_setting(
    database: tauri::State<'_, sqlx::SqlitePool>,
    key: String,
    value: String,
) -> Result<(), String> {
    database::write_app_setting(&database, &key, &value).await?;
    if key == "close-to-tray" {
        desktop::set_close_to_tray(value == "true");
    }
    Ok(())
}

#[tauri::command]
async fn check_database_integrity(
    database: tauri::State<'_, sqlx::SqlitePool>,
    jobs: tauri::State<'_, jobs::JobManager>,
    job_id: String,
) -> Result<String, String> {
    let _permit = jobs.start(&job_id, "integrity-check").await?;
    let result = database::integrity_check(&database).await;
    if result.as_deref() == Ok("ok") {
        sqlx::query("INSERT INTO app_settings(key,value) VALUES('last-integrity-check',CURRENT_TIMESTAMP) ON CONFLICT(key) DO UPDATE SET value=excluded.value,updated_at=CURRENT_TIMESTAMP")
            .execute(&*database)
            .await
            .map_err(|error| error.to_string())?;
    }
    jobs.finish(&job_id, &result.as_ref().map(|_| ()).map_err(Clone::clone));
    result
}

#[tauri::command]
async fn get_profile_integrity_summary(
    database: tauri::State<'_, sqlx::SqlitePool>,
    profile_id: String,
) -> Result<database::ProfileIntegritySummary, String> {
    database::profile_integrity_summary(&database, &profile_id).await
}

#[tauri::command]
async fn preview_profile_statistics_rebuild(
    database: tauri::State<'_, sqlx::SqlitePool>,
    profile_id: String,
) -> Result<database::StatisticsRebuildPreview, String> {
    database::preview_profile_statistics_rebuild(&database, &profile_id).await
}

#[tauri::command]
async fn rebuild_profile_statistics(
    database: tauri::State<'_, sqlx::SqlitePool>,
    jobs: tauri::State<'_, jobs::JobManager>,
    profile_id: String,
    job_id: String,
) -> Result<(), String> {
    let _permit = jobs.start(&job_id, "statistics-rebuild").await?;
    let result = database::rebuild_profile_statistics(&database, &profile_id).await;
    jobs.finish(&job_id, &result.as_ref().map(|_| ()).map_err(Clone::clone));
    result
}

#[tauri::command]
async fn get_reconciliation_review(
    database: tauri::State<'_, sqlx::SqlitePool>,
    profile_id: String,
) -> Result<Vec<database::ReconciliationReviewItem>, String> {
    database::reconciliation_review(&database, &profile_id).await
}

#[tauri::command]
async fn get_suspected_duplicate_clusters(
    database: tauri::State<'_, sqlx::SqlitePool>,
    profile_id: String,
) -> Result<Vec<database::DuplicateCluster>, String> {
    database::suspected_duplicate_clusters(&database, &profile_id).await
}

#[tauri::command]
async fn preview_reconciliation(
    database: tauri::State<'_, sqlx::SqlitePool>,
    profile_id: String,
    official_stream_id: i64,
    estimated_stream_id: i64,
) -> Result<database::ReconciliationPreview, String> {
    database::preview_reconciliation(
        &database,
        &profile_id,
        official_stream_id,
        estimated_stream_id,
    )
    .await
}

#[tauri::command]
async fn confirm_reconciliation(
    database: tauri::State<'_, sqlx::SqlitePool>,
    preview: database::ReconciliationPreview,
) -> Result<(), String> {
    let profile_id = preview.profile_id.clone();
    let official_stream_id = preview.official_stream_id;
    let estimated_stream_id = preview.estimated_stream_id;
    database::confirm_reconciliation(&database, preview).await?;
    if let Err(error) = database::create_notification(
        &database,
        &profile_id,
        "reconciliation",
        "Listening history reconciled",
        "An imported listening record was matched to a tracked play.",
        Some("history"),
        Some(&format!(
            "reconciliation:{}:{}",
            official_stream_id, estimated_stream_id
        )),
    )
    .await
    {
        eprintln!("Failed to save reconciliation notification: {error}");
    }
    Ok(())
}

#[tauri::command]
async fn list_local_profiles(
    database: tauri::State<'_, sqlx::SqlitePool>,
) -> Result<Vec<database::LocalProfile>, String> {
    database::list_profiles(&database).await
}

#[tauri::command]
async fn create_local_profile(
    database: tauri::State<'_, sqlx::SqlitePool>,
    profile_id: String,
    name: String,
) -> Result<(), String> {
    database::create_profile(&database, &profile_id, &name).await
}

#[tauri::command]
async fn rename_local_profile(
    database: tauri::State<'_, sqlx::SqlitePool>,
    profile_id: String,
    name: String,
) -> Result<(), String> {
    database::rename_profile(&database, &profile_id, &name).await
}

#[tauri::command]
async fn delete_local_profile(
    database: tauri::State<'_, sqlx::SqlitePool>,
    jobs: tauri::State<'_, jobs::JobManager>,
    profile_id: String,
    job_id: String,
) -> Result<(), String> {
    let _permit = jobs.start(&job_id, "profile-delete").await?;
    let result = database::delete_profile(&database, &profile_id).await;
    jobs.finish(&job_id, &result);
    result
}

#[tauri::command]
async fn list_profile_imports(
    database: tauri::State<'_, sqlx::SqlitePool>,
    profile_id: String,
) -> Result<Vec<database::ManagedImport>, String> {
    database::list_imports(&database, &profile_id).await
}

#[tauri::command]
async fn delete_profile_import_file(
    database: tauri::State<'_, sqlx::SqlitePool>,
    jobs: tauri::State<'_, jobs::JobManager>,
    profile_id: String,
    import_id: String,
    filename: String,
    job_id: String,
) -> Result<(), String> {
    let _permit = jobs.start(&job_id, "import-delete").await?;
    let result = database::delete_import_file(&database, &profile_id, &import_id, &filename).await;
    jobs.finish(&job_id, &result);
    result
}

#[tauri::command]
async fn export_profile_history(
    database: tauri::State<'_, sqlx::SqlitePool>,
    jobs: tauri::State<'_, jobs::JobManager>,
    profile_id: String,
    path: String,
    job_id: String,
) -> Result<u64, String> {
    let _permit = jobs.start(&job_id, "json-export").await?;
    let result = async {
        let records = database::export_profile(&database, &profile_id).await?;
        let count = records.len() as u64;
        let bytes = tokio::task::spawn_blocking(move || serde_json::to_vec_pretty(&records))
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
        tokio::fs::write(path, &bytes)
            .await
            .map_err(|e| e.to_string())?;
        Ok(count)
    }
    .await;
    jobs.finish(&job_id, &result.as_ref().map(|_| ()).map_err(Clone::clone));
    result
}

#[tauri::command]
async fn export_profile_csv(
    database: tauri::State<'_, sqlx::SqlitePool>,
    jobs: tauri::State<'_, jobs::JobManager>,
    profile_id: String,
    path: String,
    job_id: String,
) -> Result<u64, String> {
    let _permit = jobs.start(&job_id, "csv-export").await?;
    let result = async {
        let records = database::export_profile(&database, &profile_id).await?;
        let count = records.len() as u64;
        let csv = tokio::task::spawn_blocking(move || format_profile_csv(&records))
            .await
            .map_err(|e| e.to_string())?;
        tokio::fs::write(path, csv.as_bytes())
            .await
            .map_err(|e| e.to_string())?;
        Ok(count)
    }
    .await;
    jobs.finish(&job_id, &result.as_ref().map(|_| ()).map_err(Clone::clone));
    result
}

#[tauri::command]
async fn export_profile_configured(
    database: tauri::State<'_, sqlx::SqlitePool>,
    jobs: tauri::State<'_, jobs::JobManager>,
    profile_id: String,
    path: String,
    format: String,
    options: database::ExportOptions,
    job_id: String,
) -> Result<u64, String> {
    if !["json", "csv"].contains(&format.as_str()) {
        return Err("Unsupported export format".into());
    }
    options.validate()?;
    let _permit = jobs.start(&job_id, "configured-export").await?;
    let result = async {
        let (total, listening_ms) =
            database::export_profile_summary(&database, &profile_id, &options).await?;
        let mut file = tokio::fs::File::create(path)
            .await
            .map_err(|e| e.to_string())?;
        let fields = options.fields.clone();
        if format == "json" {
            file.write_all(b"{\"summary\":")
                .await
                .map_err(|e| e.to_string())?;
            if options.include_summary {
                let summary = serde_json::json!({"recordCount":total,"listeningMs":listening_ms});
                file.write_all(
                    serde_json::to_string(&summary)
                        .map_err(|e| e.to_string())?
                        .as_bytes(),
                )
                .await
                .map_err(|e| e.to_string())?;
            } else {
                file.write_all(b"null").await.map_err(|e| e.to_string())?;
            }
            file.write_all(b",\"records\":[")
                .await
                .map_err(|e| e.to_string())?;
        } else {
            if options.include_summary {
                file.write_all(
                    format!("# recordCount,{total}\r\n# listeningMs,{listening_ms}\r\n").as_bytes(),
                )
                .await
                .map_err(|e| e.to_string())?;
            }
            let header = fields
                .iter()
                .map(|x| csv_field(x))
                .collect::<Vec<_>>()
                .join(",")
                + "\r\n";
            file.write_all(header.as_bytes())
                .await
                .map_err(|e| e.to_string())?;
        }
        let mut cursor: Option<(String, i64)> = None;
        let mut written = 0u64;
        loop {
            let page = database::export_profile_page(
                &database,
                &profile_id,
                &options,
                cursor.as_ref().map(|(t, id)| (t.as_str(), *id)),
            )
            .await?;
            if page.is_empty() {
                break;
            }
            let mut chunk = String::new();
            for row in &page {
                let value = database::export_record_fields(row, &fields)?;
                if format == "json" {
                    if written > 0 {
                        chunk.push(',');
                    }
                    chunk.push_str(&serde_json::to_string(&value).map_err(|e| e.to_string())?);
                } else {
                    let row = fields
                        .iter()
                        .map(|f| {
                            value
                                .get(f)
                                .map(|v| match v {
                                    serde_json::Value::Null => String::new(),
                                    serde_json::Value::String(s) => s.clone(),
                                    _ => v.to_string(),
                                })
                                .unwrap_or_default()
                        })
                        .map(|x| csv_field(&x))
                        .collect::<Vec<_>>()
                        .join(",");
                    chunk.push_str(&row);
                    chunk.push_str("\r\n");
                }
                written += 1;
            }
            file.write_all(chunk.as_bytes())
                .await
                .map_err(|e| e.to_string())?;
            let last = page.last().unwrap();
            cursor = Some((last.ended_at.clone(), last.id));
            if page.len() < 500 {
                break;
            }
        }
        if format == "json" {
            file.write_all(b"]}").await.map_err(|e| e.to_string())?;
        }
        Ok(written)
    }
    .await;
    jobs.finish(&job_id, &result.as_ref().map(|_| ()).map_err(Clone::clone));
    result
}

fn format_profile_csv(records: &[database::ExportedStream]) -> String {
    let mut csv = String::from(
        "ended_at,ms_played,title,artist,album,platform,skipped,shuffle,offline,status,source\r\n",
    );
    for record in records {
        let fields = [
            record.ended_at.clone(),
            record.ms_played.to_string(),
            record.title.clone().unwrap_or_default(),
            record.artist.clone().unwrap_or_default(),
            record.album.clone().unwrap_or_default(),
            record.platform.clone().unwrap_or_default(),
            record
                .skipped
                .map(|value| value.to_string())
                .unwrap_or_default(),
            record
                .shuffle
                .map(|value| value.to_string())
                .unwrap_or_default(),
            record
                .offline
                .map(|value| value.to_string())
                .unwrap_or_default(),
            record.status.clone(),
            record.source.clone(),
        ];
        csv.push_str(
            &fields
                .iter()
                .map(|field| csv_field(field))
                .collect::<Vec<_>>()
                .join(","),
        );
        csv.push_str("\r\n");
    }
    csv
}

fn csv_field(value: &str) -> String {
    if value.contains([',', '"', '\r', '\n']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_owned()
    }
}

#[cfg(test)]
mod csv_tests {
    use super::csv_field;

    #[test]
    fn csv_fields_quote_delimiters_and_double_quotes() {
        assert_eq!(csv_field("Plain"), "Plain");
        assert_eq!(csv_field("Artist, feat. Guest"), "\"Artist, feat. Guest\"");
        assert_eq!(
            csv_field("A \"quoted\" title"),
            "\"A \"\"quoted\"\" title\""
        );
        assert_eq!(csv_field("line one\nline two"), "\"line one\nline two\"");
    }
}

fn finished_naturally(
    previous_progress: u64,
    duration: u64,
    elapsed_ms: u64,
    current_progress: u64,
) -> bool {
    let remaining = duration.saturating_sub(previous_progress);
    elapsed_ms >= remaining && current_progress.abs_diff(elapsed_ms - remaining) <= 5_000
}

fn estimated_interval_ms(
    previous_uri: &str,
    previous_progress: u64,
    current_uri: &str,
    current_progress: u64,
    elapsed_ms: u64,
) -> Option<u64> {
    if previous_uri != current_uri {
        return None;
    }
    let progress_delta = current_progress.checked_sub(previous_progress)?;
    let estimated = progress_delta.min(elapsed_ms.min(60_000));
    (estimated > 0).then_some(estimated)
}

#[cfg(test)]
mod live_tracking_tests {
    use super::{estimated_interval_ms, finished_naturally};

    #[test]
    fn a_track_that_runs_out_is_finished_but_a_skip_is_not() {
        assert!(finished_naturally(200_000, 210_000, 30_000, 20_000));
        assert!(!finished_naturally(100_000, 210_000, 30_000, 2_000));
        assert!(!finished_naturally(200_000, 210_000, 5_000, 0));
    }

    #[test]
    fn estimates_only_same_track_progress_and_caps_long_poll_gaps() {
        assert_eq!(
            estimated_interval_ms("track", 100, "track", 30_100, 31_000),
            Some(30_000)
        );
        assert_eq!(
            estimated_interval_ms("track", 100, "track", 90_100, 120_000),
            Some(60_000)
        );
        assert_eq!(
            estimated_interval_ms("track", 100, "other", 20_100, 30_000),
            None
        );
        assert_eq!(
            estimated_interval_ms("track", 100, "track", 90, 30_000),
            None
        );
    }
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
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--autostart".into()]),
        ))
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_state_flags(
                    tauri_plugin_window_state::StateFlags::SIZE
                        | tauri_plugin_window_state::StateFlags::POSITION
                        | tauri_plugin_window_state::StateFlags::MAXIMIZED,
                )
                .with_denylist(&["tray"])
                .build(),
        )
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            desktop::show_main_window(app);
        }))
        .setup(|app| {
            let app_data = app.path().app_data_dir()?;
            std::fs::create_dir_all(&app_data)?;
            let database_path = app_data.join("spotlifetime.sqlite");
            let legacy_data_dir = app_data
                .parent()
                .unwrap_or(&app_data)
                .join("com.spotlifetime.app");
            backup::migrate_legacy_database(
                &legacy_data_dir.join("spotlifetime.sqlite"),
                &database_path,
            )
            .map_err(|error| std::io::Error::other(error))?;
            let managed_database_path = database_path.clone();
            let database =
                tauri::async_runtime::block_on(
                    async move { database::connect(&database_path).await },
                )?;
            let settings = tauri::async_runtime::block_on(database::read_app_settings(&database))?;
            desktop::set_close_to_tray(settings.close_to_tray);
            desktop::install_tray(app)?;
            desktop::create_tray_window(app)?;
            if std::env::args().any(|argument| argument == "--autostart") {
                if let Some(window) = app.get_webview_window("main") {
                    window.hide()?;
                }
            }
            tauri::async_runtime::block_on(sqlx::query("INSERT OR IGNORE INTO profiles(id,name) VALUES('default','My listening history')").execute(&database))?;
            let library_index_pool = database.clone();
            let backup_scheduler_pool = database.clone();
            let backup_scheduler_path = managed_database_path.clone();
            let background_jobs = jobs::JobManager::default();
            app.manage(database);
            app.manage(background_jobs.clone());
            automatic_backup::start_scheduler(
                backup_scheduler_pool,
                backup_scheduler_path,
                background_jobs,
            );
            tauri::async_runtime::spawn(async move {
                if let Err(error) = database::ensure_library_index(&library_index_pool).await {
                    eprintln!("Failed to build library index: {error}");
                }
                let profile_ids = match sqlx::query_scalar::<_, String>("SELECT id FROM profiles")
                    .fetch_all(&library_index_pool)
                    .await
                {
                    Ok(profile_ids) => profile_ids,
                    Err(error) => {
                        eprintln!("Failed to load profiles for analytics rollups: {error}");
                        return;
                    }
                };
                for profile_id in profile_ids {
                    if let Err(error) =
                        database::ensure_analytics_rollups(&library_index_pool, &profile_id).await
                    {
                        eprintln!("Failed to build analytics rollups: {error}");
                    }
                }
            });
            app.manage(managed_database_path);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            desktop_runtime,
            quit_app,
            desktop::tray_action,
            desktop::get_desktop_settings,
            desktop::set_launch_on_startup,
            import_history_file,
            import_history_folder,
            cancel_history_import,
            get_background_job,
            cancel_background_job,
            get_listening_statistics,
            get_overview_data_status,
            get_overview_daily_activity,
            get_top_tracks,
            get_advanced_analytics,
            get_replay_summary,
            get_period_totals,
            get_top_artists,
            get_top_albums
            ,search_library,
            get_catalog_page,
            get_history_page,
            get_notifications,
            get_unread_notification_count,
            mark_notification_read,
            delete_notifications,
            record_notification,
            connect_spotify,
            disconnect_spotify,
            get_spotify_playback,
            recover_spotify_recent_plays,
            enrich_spotify_artists,
            enrich_spotify_albums,
            get_app_settings,
            get_database_location,
            automatic_backup::get_automatic_backup_status,
            automatic_backup::configure_automatic_backups,
            automatic_backup::open_automatic_backup_folder,
            set_app_setting,
            check_database_integrity,
            get_profile_integrity_summary,
            preview_profile_statistics_rebuild,
            rebuild_profile_statistics,
            get_reconciliation_review,
            get_suspected_duplicate_clusters,
            preview_reconciliation,
            confirm_reconciliation,
            create_local_backup,
            restore_local_backup,
            list_local_profiles,
            create_local_profile,
            rename_local_profile,
            delete_local_profile,
            list_profile_imports,
            delete_profile_import_file,
            export_profile_history,
            export_profile_csv,
            export_profile_configured
        ])
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::Focused(false) = event {
                desktop::on_tray_blur(window);
            }
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if desktop::close_to_tray() {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, event| {
            if matches!(event, tauri::RunEvent::Exit) {
                app.state::<jobs::JobManager>().shutdown();
            }
        });
}

#[cfg(test)]
mod ipc_workflow_tests {
    use super::{create_local_backup, get_overview_data_status, restore_local_backup};
    use crate::{database, jobs};
    use serde_json::{Value, json};
    use sqlx::sqlite::SqlitePoolOptions;
    use tauri::{
        Manager,
        test::{INVOKE_KEY, mock_builder, mock_context, noop_assets},
    };

    fn invoke(
        window: &tauri::WebviewWindow<tauri::test::MockRuntime>,
        command: &str,
        args: Value,
    ) -> Result<Value, Value> {
        tauri::test::get_ipc_response(
            window,
            tauri::webview::InvokeRequest {
                cmd: command.into(),
                callback: tauri::ipc::CallbackFn(0),
                error: tauri::ipc::CallbackFn(1),
                url: if cfg!(windows) {
                    "http://tauri.localhost".parse().unwrap()
                } else {
                    "tauri://localhost".parse().unwrap()
                },
                body: tauri::ipc::InvokeBody::Json(args),
                headers: Default::default(),
                invoke_key: INVOKE_KEY.to_owned(),
            },
        )
        .map(|body| body.deserialize::<Value>().unwrap())
    }

    #[tokio::test]
    async fn native_ipc_backup_restore_reopen_preserves_imported_profile() {
        let directory = tempfile::tempdir().unwrap();
        let database_path = directory.path().join("workflow.sqlite");
        let pool = SqlitePoolOptions::new()
            .connect_with(
                sqlx::sqlite::SqliteConnectOptions::new()
                    .filename(&database_path)
                    .create_if_missing(true),
            )
            .await
            .unwrap();
        database::migrate(&pool).await.unwrap();
        database::create_profile(&pool, "fixture-profile", "Synthetic profile")
            .await
            .unwrap();

        let app = mock_builder()
            .manage(pool)
            .manage(database_path.clone())
            .manage(jobs::JobManager::default())
            .invoke_handler(tauri::generate_handler![
                get_overview_data_status,
                create_local_backup,
                restore_local_backup
            ])
            .build(mock_context(noop_assets()))
            .unwrap();
        let window = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
            .build()
            .unwrap();

        let history = directory.path().join("fixture.json");
        std::fs::write(
            &history,
            include_str!("../../fixtures/spotify-history/extended-audio.json"),
        )
        .unwrap();
        let raw = std::fs::read(&history).unwrap();
        let imported = database::import_history_cancellable(
            &app.state::<sqlx::SqlitePool>(),
            "fixture-profile",
            "fixture.json",
            &raw,
            || false,
        )
        .await
        .unwrap();
        assert_eq!(imported.inserted, 2);

        let overview = invoke(
            &window,
            "get_overview_data_status",
            json!({ "profileId": "fixture-profile" }),
        )
        .unwrap();
        assert_eq!(overview["confirmedRecords"], 1);

        let archive = directory.path().join("backup.zip");
        invoke(
            &window,
            "create_local_backup",
            json!({ "path": archive, "profileId": "fixture-profile", "jobId": "workflow-backup" }),
        )
        .unwrap();
        sqlx::query("DELETE FROM streams WHERE profile_id = 'fixture-profile'")
            .execute(app.state::<sqlx::SqlitePool>().inner())
            .await
            .unwrap();
        let restored = invoke(
            &window,
            "restore_local_backup",
            json!({ "path": archive, "jobId": "workflow-restore" }),
        )
        .unwrap();
        assert_eq!(restored["theme"], "dark");
        let overview = invoke(
            &window,
            "get_overview_data_status",
            json!({ "profileId": "fixture-profile" }),
        )
        .unwrap();
        assert_eq!(overview["confirmedRecords"], 1);

        drop(window);
        drop(app);
        let reopened_pool = database::connect(&database_path).await.unwrap();
        let reopened_app = mock_builder()
            .manage(reopened_pool)
            .invoke_handler(tauri::generate_handler![get_overview_data_status])
            .build(mock_context(noop_assets()))
            .unwrap();
        let reopened_window =
            tauri::WebviewWindowBuilder::new(&reopened_app, "main", Default::default())
                .build()
                .unwrap();
        let overview = invoke(
            &reopened_window,
            "get_overview_data_status",
            json!({ "profileId": "fixture-profile" }),
        )
        .unwrap();
        assert_eq!(overview["confirmedRecords"], 1);
    }
}
