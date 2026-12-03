use sqlx::{SqlitePool, sqlite::SqlitePoolOptions};

const INITIAL_SCHEMA: &str = r#"
CREATE TABLE profiles (id TEXT PRIMARY KEY, name TEXT NOT NULL, spotify_user_id TEXT, created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP, updated_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP);
CREATE TABLE artists (id INTEGER PRIMARY KEY, spotify_uri TEXT UNIQUE, name TEXT NOT NULL, normalized_name TEXT NOT NULL, image_path TEXT, created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP);
CREATE INDEX artists_normalized_name_idx ON artists(normalized_name);
CREATE TABLE albums (id INTEGER PRIMARY KEY, spotify_uri TEXT UNIQUE, name TEXT NOT NULL, image_path TEXT, release_date TEXT, total_tracks INTEGER CHECK(total_tracks IS NULL OR total_tracks >= 0));
CREATE TABLE media_items (id INTEGER PRIMARY KEY, spotify_uri TEXT UNIQUE, identity_key TEXT NOT NULL UNIQUE, album_id INTEGER REFERENCES albums(id), media_type TEXT NOT NULL CHECK(media_type IN ('MUSIC','PODCAST','UNKNOWN')), title TEXT NOT NULL, duration_ms INTEGER CHECK(duration_ms IS NULL OR duration_ms >= 0), image_path TEXT, metadata_status TEXT NOT NULL DEFAULT 'UNKNOWN');
CREATE TABLE media_artists (media_id INTEGER NOT NULL REFERENCES media_items(id) ON DELETE CASCADE, artist_id INTEGER NOT NULL REFERENCES artists(id), credit_order INTEGER NOT NULL DEFAULT 0, role TEXT NOT NULL DEFAULT 'ARTIST', is_primary INTEGER NOT NULL DEFAULT 0 CHECK(is_primary IN (0,1)), PRIMARY KEY(media_id,artist_id,role));
CREATE TABLE album_artists (album_id INTEGER NOT NULL REFERENCES albums(id) ON DELETE CASCADE, artist_id INTEGER NOT NULL REFERENCES artists(id), credit_order INTEGER NOT NULL DEFAULT 0, role TEXT NOT NULL DEFAULT 'ARTIST', is_primary INTEGER NOT NULL DEFAULT 0 CHECK(is_primary IN (0,1)), PRIMARY KEY(album_id,artist_id,role));
CREATE TABLE imports (id TEXT PRIMARY KEY, profile_id TEXT NOT NULL REFERENCES profiles(id), source TEXT NOT NULL CHECK(source IN ('SPOTIFY_EXTENDED_EXPORT','SPOTIFY_BASIC_EXPORT','LIVE_TRACKER')), started_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP, completed_at TEXT, total_count INTEGER NOT NULL DEFAULT 0, inserted_count INTEGER NOT NULL DEFAULT 0, duplicate_count INTEGER NOT NULL DEFAULT 0, error_count INTEGER NOT NULL DEFAULT 0, reconciled_count INTEGER NOT NULL DEFAULT 0, status TEXT NOT NULL);
CREATE TABLE import_files (id TEXT PRIMARY KEY, import_id TEXT NOT NULL REFERENCES imports(id) ON DELETE CASCADE, filename TEXT NOT NULL, sha256 TEXT NOT NULL, file_size INTEGER NOT NULL CHECK(file_size >= 0), detected_schema TEXT, processed_count INTEGER NOT NULL DEFAULT 0, status TEXT NOT NULL);
CREATE INDEX import_files_sha256_idx ON import_files(sha256);
CREATE TABLE streams (id INTEGER PRIMARY KEY, profile_id TEXT NOT NULL REFERENCES profiles(id), media_id INTEGER NOT NULL REFERENCES media_items(id), ended_at TEXT NOT NULL, started_at TEXT, ms_played INTEGER NOT NULL CHECK(ms_played >= 0), platform TEXT, original_platform TEXT, reason_start TEXT, reason_end TEXT, shuffle INTEGER CHECK(shuffle IS NULL OR shuffle IN (0,1)), skipped INTEGER CHECK(skipped IS NULL OR skipped IN (0,1)), offline INTEGER CHECK(offline IS NULL OR offline IN (0,1)), private_session INTEGER CHECK(private_session IS NULL OR private_session IN (0,1)), source TEXT NOT NULL CHECK(source IN ('SPOTIFY_EXTENDED_EXPORT','SPOTIFY_BASIC_EXPORT','LIVE_TRACKER')), status TEXT NOT NULL CHECK(status IN ('CONFIRMED','ESTIMATED','RECONCILED','CONFLICTED','EXCLUDED')), fingerprint TEXT NOT NULL, session_id TEXT, created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP);
CREATE INDEX streams_profile_ended_idx ON streams(profile_id,ended_at);
CREATE INDEX streams_profile_media_ended_idx ON streams(profile_id,media_id,ended_at);
CREATE INDEX streams_profile_source_status_idx ON streams(profile_id,source,status);
CREATE INDEX streams_profile_fingerprint_idx ON streams(profile_id,fingerprint);
CREATE INDEX streams_profile_platform_ended_idx ON streams(profile_id,platform,ended_at);
CREATE TABLE import_errors (id INTEGER PRIMARY KEY, import_id TEXT NOT NULL REFERENCES imports(id) ON DELETE CASCADE, import_file_id TEXT REFERENCES import_files(id) ON DELETE CASCADE, record_index INTEGER, error_code TEXT NOT NULL, message TEXT NOT NULL);
CREATE TABLE stream_imports (stream_id INTEGER NOT NULL REFERENCES streams(id) ON DELETE CASCADE, import_file_id TEXT NOT NULL REFERENCES import_files(id) ON DELETE CASCADE, occurrence_index INTEGER NOT NULL, PRIMARY KEY(stream_id,import_file_id,occurrence_index));
CREATE INDEX stream_imports_file_idx ON stream_imports(import_file_id);
"#;

pub async fn connect(path: &std::path::Path) -> Result<SqlitePool, sqlx::Error> {
    let options = sqlx::sqlite::SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true)
        .foreign_keys(true)
        .journal_mode(sqlx::sqlite::SqliteJournalMode::Wal);
    let pool = SqlitePoolOptions::new().max_connections(5).connect_with(options).await?;
    migrate(&pool).await?;
    Ok(pool)
}

async fn migrate(pool: &SqlitePool) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::query("CREATE TABLE IF NOT EXISTS schema_migrations (version INTEGER PRIMARY KEY, applied_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP)")
        .execute(&mut *tx).await?;
    let current: Option<i64> = sqlx::query_scalar("SELECT version FROM schema_migrations ORDER BY version DESC LIMIT 1")
        .fetch_optional(&mut *tx).await?;
    if current.unwrap_or(0) < 1 {
        sqlx::raw_sql(INITIAL_SCHEMA).execute(&mut *tx).await?;
        sqlx::query("INSERT INTO schema_migrations(version) VALUES (1)").execute(&mut *tx).await?;
    }
    tx.commit().await
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn memory_db() -> SqlitePool {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::query("CREATE TABLE schema_migrations (version INTEGER PRIMARY KEY, applied_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP)")
            .execute(&pool).await.unwrap();
        pool
    }

    #[tokio::test]
    async fn migration_is_repeatable_and_enforces_domain_constraints() {
        let pool = memory_db().await;
        migrate(&pool).await.unwrap();
        migrate(&pool).await.unwrap();
        let version: i64 = sqlx::query_scalar("SELECT MAX(version) FROM schema_migrations")
            .fetch_one(&pool).await.unwrap();
        assert_eq!(version, 1);

        let profile = sqlx::query("INSERT INTO profiles(id,name) VALUES ('p1','Local')")
            .execute(&pool).await.unwrap();
        assert_eq!(profile.rows_affected(), 1);
        let invalid_stream = sqlx::query("INSERT INTO streams(profile_id,media_id,ended_at,ms_played,source,status,fingerprint) VALUES ('missing',999,'2025-01-01T00:00:00Z',-1,'SPOTIFY_BASIC_EXPORT','CONFIRMED','x')")
            .execute(&pool).await;
        assert!(invalid_stream.is_err());
    }

    #[tokio::test]
    async fn failed_migration_rolls_back_schema_and_version() {
        let pool = memory_db().await;
        let invalid_schema = "CREATE TABLE temporary_table(id INTEGER); INSERT INTO absent_table VALUES (1);";
        let result = async {
            let mut tx = pool.begin().await?;
            sqlx::raw_sql(invalid_schema).execute(&mut *tx).await?;
            sqlx::query("INSERT INTO schema_migrations(version) VALUES (1)").execute(&mut *tx).await?;
            tx.commit().await
        }.await;
        assert!(result.is_err());
        let exists: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='temporary_table'")
            .fetch_one(&pool).await.unwrap();
        assert_eq!(exists, 0);
        let versions: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM schema_migrations")
            .fetch_one(&pool).await.unwrap();
        assert_eq!(versions, 0);
    }
}
