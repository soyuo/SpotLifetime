use rusqlite::{Connection, backup::Backup};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Cursor, Read, Write},
    path::Path,
};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

pub fn migrate_legacy_database(legacy_path: &Path, current_path: &Path) -> Result<bool, String> {
    if current_path.exists() || !legacy_path.exists() {
        return Ok(false);
    }

    let temporary_path = current_path.with_extension("sqlite.migrating");
    if temporary_path.exists() {
        fs::remove_file(&temporary_path).map_err(|error| error.to_string())?;
    }
    let result = (|| {
        let source = Connection::open(legacy_path).map_err(|error| error.to_string())?;
        let mut target = Connection::open(&temporary_path).map_err(|error| error.to_string())?;
        Backup::new(&source, &mut target)
            .map_err(|error| error.to_string())?
            .run_to_completion(100, std::time::Duration::from_millis(10), None)
            .map_err(|error| error.to_string())?;
        drop(target);
        fs::rename(&temporary_path, current_path).map_err(|error| error.to_string())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary_path);
    }
    result.map(|()| true)
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    backup_version: u32,
    schema_version: i64,
    app_version: String,
    created_at: String,
    files: std::collections::BTreeMap<String, String>,
    profile_count: i64,
    record_count: i64,
}

fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn sqlite_snapshot(source_path: &Path, target_path: &Path) -> Result<(), String> {
    if target_path.exists() {
        fs::remove_file(target_path).map_err(|e| e.to_string())?;
    }
    let source = Connection::open(source_path).map_err(|e| e.to_string())?;
    let mut target = Connection::open(target_path).map_err(|e| e.to_string())?;
    Backup::new(&source, &mut target)
        .and_then(|backup| {
            backup.run_to_completion(128, std::time::Duration::from_millis(10), None)
        })
        .map_err(|e| e.to_string())
}

pub fn create(source_path: &Path, settings_json: &str) -> Result<Vec<u8>, String> {
    let temp = tempfile::Builder::new()
        .suffix(".sqlite")
        .tempfile()
        .map_err(|e| e.to_string())?;
    sqlite_snapshot(source_path, temp.path())?;
    let database = fs::read(temp.path()).map_err(|e| e.to_string())?;
    let connection = Connection::open(temp.path()).map_err(|e| e.to_string())?;
    let schema_version = connection
        .query_row(
            "SELECT COALESCE(MAX(version),0) FROM schema_migrations",
            [],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    let profile_count = connection
        .query_row("SELECT COUNT(*) FROM profiles", [], |row| row.get(0))
        .map_err(|e| e.to_string())?;
    let record_count = connection
        .query_row("SELECT COUNT(*) FROM streams", [], |row| row.get(0))
        .map_err(|e| e.to_string())?;
    let settings: serde_json::Value =
        serde_json::from_str(settings_json).map_err(|e| e.to_string())?;
    let settings = serde_json::to_vec_pretty(&settings).map_err(|e| e.to_string())?;
    let mut files = std::collections::BTreeMap::new();
    files.insert("database.sqlite".into(), sha256(&database));
    files.insert("settings.json".into(), sha256(&settings));
    let manifest = Manifest {
        backup_version: 1,
        schema_version,
        app_version: env!("CARGO_PKG_VERSION").into(),
        created_at: time::OffsetDateTime::now_utc()
            .format(&time::format_description::well_known::Rfc3339)
            .map_err(|e| e.to_string())?,
        files,
        profile_count,
        record_count,
    };
    let manifest = serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?;
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in [
        ("manifest.json", manifest.as_slice()),
        ("database.sqlite", database.as_slice()),
        ("settings.json", settings.as_slice()),
    ] {
        zip.start_file(name, SimpleFileOptions::default())
            .map_err(|e| e.to_string())?;
        zip.write_all(bytes).map_err(|e| e.to_string())?;
    }
    zip.finish()
        .map(|cursor| cursor.into_inner())
        .map_err(|e| e.to_string())
}

pub fn validate(bytes: &[u8]) -> Result<(Vec<u8>, String), String> {
    let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
    if archive.len() != 3 {
        return Err("Backup must contain exactly three files".into());
    }
    let mut entries = std::collections::HashMap::new();
    for name in ["manifest.json", "database.sqlite", "settings.json"] {
        let mut entry = archive.by_name(name).map_err(|e| e.to_string())?;
        if entry.size() > 2_000_000_000 {
            return Err("Backup entry exceeds the supported size".into());
        }
        let mut value = Vec::with_capacity(entry.size() as usize);
        entry.read_to_end(&mut value).map_err(|e| e.to_string())?;
        entries.insert(name.to_string(), value);
    }
    let manifest: Manifest =
        serde_json::from_slice(&entries["manifest.json"]).map_err(|e| e.to_string())?;
    if manifest.backup_version != 1 {
        return Err("Unsupported backup version".into());
    }
    for name in ["database.sqlite", "settings.json"] {
        if manifest.files.get(name) != Some(&sha256(&entries[name])) {
            return Err(format!("Backup integrity check failed for {name}"));
        }
    }
    let database_check = tempfile::Builder::new()
        .suffix(".sqlite")
        .tempfile()
        .map_err(|e| e.to_string())?;
    fs::write(database_check.path(), &entries["database.sqlite"]).map_err(|e| e.to_string())?;
    let check = Connection::open(database_check.path()).map_err(|e| e.to_string())?;
    let integrity: String = check
        .query_row("PRAGMA integrity_check", [], |row| row.get(0))
        .map_err(|e| e.to_string())?;
    let schema_version: i64 = check
        .query_row(
            "SELECT COALESCE(MAX(version),0) FROM schema_migrations",
            [],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    let profile_count: i64 = check
        .query_row("SELECT COUNT(*) FROM profiles", [], |row| row.get(0))
        .map_err(|e| e.to_string())?;
    let record_count: i64 = check
        .query_row("SELECT COUNT(*) FROM streams", [], |row| row.get(0))
        .map_err(|e| e.to_string())?;
    if integrity != "ok"
        || schema_version != manifest.schema_version
        || profile_count != manifest.profile_count
        || record_count != manifest.record_count
    {
        return Err("Backup database integrity or manifest metadata does not match".into());
    }
    let settings =
        String::from_utf8(entries.remove("settings.json").unwrap()).map_err(|e| e.to_string())?;
    let database = entries.remove("database.sqlite").unwrap();
    Ok((database, settings))
}

pub fn restore(database_path: &Path, bytes: &[u8]) -> Result<String, String> {
    let (restored, settings) = validate(bytes)?;
    let restored_file = tempfile::Builder::new()
        .suffix(".sqlite")
        .tempfile()
        .map_err(|e| e.to_string())?;
    fs::write(restored_file.path(), &restored).map_err(|e| e.to_string())?;
    let version = Connection::open(restored_file.path())
        .and_then(|db| {
            db.query_row(
                "SELECT COALESCE(MAX(version),0) FROM schema_migrations",
                [],
                |row| row.get::<_, i64>(0),
            )
        })
        .map_err(|e| e.to_string())?;
    if !(2..=11).contains(&version) {
        return Err("Backup database schema is not supported by this app".into());
    }
    let _: crate::database::AppSettings =
        serde_json::from_str(&settings).map_err(|e| e.to_string())?;
    let mut connection = Connection::open(database_path).map_err(|e| e.to_string())?;
    connection
        .busy_timeout(std::time::Duration::from_secs(10))
        .map_err(|e| e.to_string())?;
    connection
        .execute("PRAGMA foreign_keys=OFF", [])
        .map_err(|e| e.to_string())?;
    connection
        .execute(
            "ATTACH DATABASE ? AS restored",
            [restored_file.path().to_string_lossy()],
        )
        .map_err(|e| e.to_string())?;
    let has_live_sessions: bool = connection
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM restored.sqlite_master WHERE type='table' AND name='live_sessions')",
            [],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    let has_reconciliations: bool = connection
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM restored.sqlite_master WHERE type='table' AND name='stream_reconciliations')",
            [],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    let has_analytics_rollups: bool = version >= 9 && connection
        .query_row(
            "SELECT COUNT(*)=4 FROM restored.sqlite_master WHERE type='table' AND name IN ('analytics_rollup_state','analytics_month_media','analytics_month_patterns','profile_media_stats')",
            [],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    let has_analytics_days: bool = version >= 9 && connection
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM restored.sqlite_master WHERE type='table' AND name='analytics_day_totals')",
            [],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    let main_has_analytics_days: bool = connection
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM main.sqlite_master WHERE type='table' AND name='analytics_day_totals')",
            [],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    if has_live_sessions && version < 5 {
        connection
            .execute_batch(
                "ALTER TABLE restored.live_sessions ADD COLUMN device_id TEXT NOT NULL DEFAULT ''",
            )
            .map_err(|e| e.to_string())?;
    }
    if version < 11 {
        connection
            .execute_batch("ALTER TABLE restored.albums ADD COLUMN album_type TEXT")
            .map_err(|e| e.to_string())?;
    }
    let transaction = connection
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(|e| e.to_string())?;
    let tables = [
        "profiles",
        "artists",
        "albums",
        "media_items",
        "media_artists",
        "album_artists",
        "imports",
        "import_files",
        "streams",
        "import_errors",
        "stream_imports",
        "app_settings",
        "live_sessions",
        "stream_reconciliations",
        "analytics_rollup_state",
        "analytics_month_media",
        "analytics_month_patterns",
        "profile_media_stats",
        "analytics_day_totals",
    ];
    for table in tables.iter().rev() {
        transaction
            .execute(&format!("DELETE FROM main.{table}"), [])
            .map_err(|e| e.to_string())?;
    }
    for table in tables {
        if (table == "live_sessions" && !has_live_sessions)
            || (table == "stream_reconciliations" && !has_reconciliations)
            || (matches!(
                table,
                "analytics_rollup_state"
                    | "analytics_month_media"
                    | "analytics_month_patterns"
                    | "profile_media_stats"
            ) && !has_analytics_rollups)
            || (table == "analytics_day_totals" && !has_analytics_days)
            || (table == "analytics_rollup_state" && !has_analytics_days)
        {
            continue;
        }
        transaction
            .execute(
                &format!("INSERT INTO main.{table} SELECT * FROM restored.{table}"),
                [],
            )
            .map_err(|e| e.to_string())?;
    }
    if !has_live_sessions {
        transaction
            .execute_batch("CREATE TABLE live_sessions (profile_id TEXT PRIMARY KEY REFERENCES profiles(id) ON DELETE CASCADE, spotify_uri TEXT NOT NULL, title TEXT NOT NULL, progress_ms INTEGER NOT NULL, observed_at TEXT NOT NULL, state TEXT NOT NULL, device_id TEXT NOT NULL DEFAULT ''); INSERT INTO schema_migrations(version) VALUES (3);")
            .map_err(|e| e.to_string())?;
    }
    if !has_reconciliations {
        transaction
            .execute_batch("CREATE TABLE stream_reconciliations (id INTEGER PRIMARY KEY, profile_id TEXT NOT NULL REFERENCES profiles(id) ON DELETE CASCADE, official_stream_id INTEGER NOT NULL REFERENCES streams(id) ON DELETE CASCADE, estimated_stream_id INTEGER REFERENCES streams(id) ON DELETE SET NULL, outcome TEXT NOT NULL CHECK(outcome IN ('MATCHED','POSSIBLE_MATCH','CONFLICT','UNMATCHED')), created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP, UNIQUE(official_stream_id)); CREATE INDEX idx_reconciliations_profile_outcome ON stream_reconciliations(profile_id,outcome,created_at); INSERT INTO schema_migrations(version) VALUES (4);")
            .map_err(|e| e.to_string())?;
    }
    transaction
        .execute(
            "INSERT OR IGNORE INTO schema_migrations(version) VALUES (7)",
            [],
        )
        .map_err(|e| e.to_string())?;
    if !main_has_analytics_days {
        transaction
            .execute(
                "CREATE TABLE analytics_day_totals (profile_id TEXT NOT NULL REFERENCES profiles(id) ON DELETE CASCADE, day TEXT NOT NULL, plays INTEGER NOT NULL, listening_ms INTEGER NOT NULL, PRIMARY KEY(profile_id,day))",
                [],
            )
            .map_err(|e| e.to_string())?;
    }
    transaction
        .execute(
            "INSERT OR IGNORE INTO schema_migrations(version) VALUES (8)",
            [],
        )
        .map_err(|e| e.to_string())?;
    transaction
        .execute(
            "INSERT OR IGNORE INTO schema_migrations(version) VALUES (9)",
            [],
        )
        .map_err(|e| e.to_string())?;
    transaction.commit().map_err(|e| e.to_string())?;
    connection
        .execute("DETACH DATABASE restored", [])
        .map_err(|e| e.to_string())?;
    Ok(settings)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn backup_round_trip_restores_database_and_detects_tampering() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("spotlifetime.sqlite");
        let pool = crate::database::connect(&path).await.unwrap();
        sqlx::query("INSERT INTO profiles(id,name) VALUES('backup-test','Backup test')")
            .execute(&pool)
            .await
            .unwrap();
        let media_id: i64 = sqlx::query_scalar("INSERT INTO media_items(identity_key,media_type,title) VALUES('backup-track','MUSIC','Backup track') RETURNING id")
            .fetch_one(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO streams(profile_id,media_id,ended_at,ms_played,source,status,fingerprint) VALUES('backup-test',?,'2024-02-01T00:00:00Z',60000,'SPOTIFY_EXTENDED_EXPORT','CONFIRMED','backup-stream')")
            .bind(media_id)
            .execute(&pool)
            .await
            .unwrap();
        crate::database::ensure_analytics_rollups(&pool, "backup-test")
            .await
            .unwrap();
        crate::database::write_app_setting(&pool, "theme", "light")
            .await
            .unwrap();
        crate::database::save_live_session(
            &pool,
            "backup-test",
            "device-1",
            "spotify:track:session",
            "Session track",
            17_000,
            "2026-12-04T00:00:00Z",
            "PLAYING",
        )
        .await
        .unwrap();
        let settings =
            serde_json::to_string(&crate::database::read_app_settings(&pool).await.unwrap())
                .unwrap();
        let archive = create(&path, &settings).unwrap();
        let restored_settings = restore(&path, &archive).unwrap();
        assert!(
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM profiles WHERE id='backup-test'")
                .fetch_one(&pool)
                .await
                .unwrap()
                == 1
        );
        assert_eq!(
            crate::database::read_app_settings(&pool)
                .await
                .unwrap()
                .theme,
            "light"
        );
        assert_eq!(
            crate::database::get_live_session(&pool, "backup-test")
                .await
                .unwrap()
                .unwrap()
                .progress_ms,
            17_000
        );
        assert_eq!(
            crate::database::get_live_session(&pool, "backup-test")
                .await
                .unwrap()
                .unwrap()
                .device_id,
            "device-1"
        );
        assert_eq!(
            serde_json::from_str::<crate::database::AppSettings>(&restored_settings)
                .unwrap()
                .theme,
            "light"
        );
        assert_eq!(
            crate::database::listening_statistics(&pool, "backup-test", 30_000)
                .await
                .unwrap()
                .total_ms,
            60_000
        );
        let activity = crate::database::overview_daily_activity(
            &pool,
            "backup-test",
            "2024-02-01T00:00:00Z",
            "2024-02-02T00:00:00Z",
        )
        .await
        .unwrap();
        assert_eq!(activity.listening_days, 1);
        assert_eq!(activity.days[0].listening_ms, 60_000);
        let mut tampered = archive.clone();
        tampered.truncate(tampered.len() / 2);
        assert!(validate(&tampered).is_err());
    }

    #[tokio::test]
    async fn version_seven_backup_rebuilds_new_daily_rollup_on_demand() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("spotlifetime.sqlite");
        let pool = crate::database::connect(&path).await.unwrap();
        sqlx::query("INSERT INTO profiles(id,name) VALUES('legacy','Legacy')")
            .execute(&pool)
            .await
            .unwrap();
        let media_id: i64 = sqlx::query_scalar("INSERT INTO media_items(identity_key,media_type,title) VALUES('legacy-track','MUSIC','Legacy track') RETURNING id")
            .fetch_one(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO streams(profile_id,media_id,ended_at,ms_played,source,status,fingerprint) VALUES('legacy',?,'2024-02-01T01:00:00Z',60000,'SPOTIFY_EXTENDED_EXPORT','CONFIRMED','legacy-stream')")
            .bind(media_id)
            .execute(&pool)
            .await
            .unwrap();
        crate::database::ensure_analytics_rollups(&pool, "legacy")
            .await
            .unwrap();
        let settings =
            serde_json::to_string(&crate::database::read_app_settings(&pool).await.unwrap())
                .unwrap();
        pool.close().await;

        let legacy = Connection::open(&path).unwrap();
        legacy
            .execute_batch(
                "DROP TABLE analytics_day_totals; DELETE FROM schema_migrations WHERE version=8;",
            )
            .unwrap();
        drop(legacy);
        let archive = create(&path, &settings).unwrap();
        let target_path = directory.path().join("restored.sqlite");
        let target_pool = crate::database::connect(&target_path).await.unwrap();
        target_pool.close().await;
        let restored_settings = restore(&target_path, &archive).unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&restored_settings).unwrap(),
            serde_json::from_str::<serde_json::Value>(&settings).unwrap()
        );

        let restored_pool = crate::database::connect(&target_path).await.unwrap();
        let activity = crate::database::overview_daily_activity(
            &restored_pool,
            "legacy",
            "2024-02-01T00:00:00Z",
            "2024-02-02T00:00:00Z",
        )
        .await
        .unwrap();
        assert_eq!(activity.listening_days, 1);
        assert_eq!(activity.days[0].listening_ms, 60_000);
    }

    #[test]
    fn legacy_database_migrates_once_with_sqlite_backup() {
        let directory = tempfile::tempdir().unwrap();
        let legacy = directory.path().join("old/spotlifetime.sqlite");
        let current = directory.path().join("new/spotlifetime.sqlite");
        fs::create_dir_all(legacy.parent().unwrap()).unwrap();
        fs::create_dir_all(current.parent().unwrap()).unwrap();
        let source = Connection::open(&legacy).unwrap();
        source
            .execute_batch(
                "CREATE TABLE preserved(value TEXT); INSERT INTO preserved VALUES ('history');",
            )
            .unwrap();
        drop(source);

        assert!(migrate_legacy_database(&legacy, &current).unwrap());
        let migrated = Connection::open(&current).unwrap();
        let value: String = migrated
            .query_row("SELECT value FROM preserved", [], |row| row.get(0))
            .unwrap();
        assert_eq!(value, "history");
        assert!(legacy.exists());
        assert!(!migrate_legacy_database(&legacy, &current).unwrap());
    }
}
