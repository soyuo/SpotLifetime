use sqlx::{SqlitePool, sqlite::SqlitePoolOptions};

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub theme: String,
    pub time_format: String,
    pub listening_unit: String,
    pub language: String,
    pub spotify_client_id: String,
    pub spotify_live_tracking: bool,
    pub close_to_tray: bool,
    pub onboarding_complete: bool,
    pub appearance_options: String,
}

#[derive(serde::Serialize, serde::Deserialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct Notification {
    pub id: String,
    pub profile_id: String,
    pub category: String,
    pub title: String,
    pub message: String,
    pub related_route: Option<String>,
    pub created_at: String,
    pub read_at: Option<String>,
}

pub async fn read_app_settings(pool: &SqlitePool) -> Result<AppSettings, String> {
    let settings = sqlx::query_as::<_, (String, String)>(
        "SELECT key, value FROM app_settings WHERE key IN ('theme','time-format','listening-unit','language','spotify-client-id','spotify-live-tracking','close-to-tray','onboarding-complete','appearance-options')",
    )
    .fetch_all(pool)
    .await
    .map_err(|error| error.to_string())?
    .into_iter()
    .collect::<std::collections::HashMap<_, _>>();
    Ok(AppSettings {
        theme: settings
            .get("theme")
            .cloned()
            .unwrap_or_else(|| "dark".into()),
        time_format: settings
            .get("time-format")
            .cloned()
            .unwrap_or_else(|| "24h".into()),
        listening_unit: settings
            .get("listening-unit")
            .cloned()
            .unwrap_or_else(|| "minutes".into()),
        language: settings
            .get("language")
            .cloned()
            .unwrap_or_else(|| "en".into()),
        spotify_client_id: settings
            .get("spotify-client-id")
            .cloned()
            .unwrap_or_default(),
        spotify_live_tracking: settings
            .get("spotify-live-tracking")
            .is_some_and(|value| value == "true"),
        close_to_tray: settings
            .get("close-to-tray")
            .is_some_and(|value| value == "true"),
        onboarding_complete: settings
            .get("onboarding-complete")
            .is_some_and(|value| value == "true"),
        appearance_options: settings.get("appearance-options").cloned().unwrap_or_else(|| r#"{"accent":"green","scale":100,"reducedMotion":false,"density":"comfortable","albumCovers":true,"dashboard":["activity","rankings","heatmap","highlights","recent"]}"#.into()),
    })
}

pub async fn write_app_setting(pool: &SqlitePool, key: &str, value: &str) -> Result<(), String> {
    if !matches!(
        key,
        "theme"
            | "time-format"
            | "listening-unit"
            | "language"
            | "spotify-client-id"
            | "spotify-live-tracking"
            | "close-to-tray"
            | "onboarding-complete"
            | "appearance-options"
            | "last-integrity-check"
    ) {
        return Err("Unsupported application setting".into());
    }
    sqlx::query("INSERT INTO app_settings(key,value) VALUES(?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value, updated_at=CURRENT_TIMESTAMP")
        .bind(key).bind(value).execute(pool).await.map_err(|error| error.to_string())?;
    Ok(())
}

pub async fn integrity_check(pool: &SqlitePool) -> Result<String, String> {
    sqlx::query_scalar("PRAGMA integrity_check")
        .fetch_one(pool)
        .await
        .map_err(|error| error.to_string())
}

#[derive(serde::Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct ProfileIntegritySummary {
    pub confirmed_records: i64,
    pub estimated_records: i64,
    pub reconciled_records: i64,
    pub conflicted_records: i64,
    pub suspected_duplicate_records: i64,
    pub missing_title_records: i64,
    pub unknown_media_records: i64,
    pub first_listened: Option<String>,
    pub last_listened: Option<String>,
    pub database_size_bytes: i64,
    pub integrity_result: String,
    pub last_integrity_check: Option<String>,
}

#[derive(serde::Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct StatisticsRebuildPreview {
    pub stream_records: i64,
    pub confirmed_records: i64,
    pub estimated_records: i64,
}

pub async fn preview_profile_statistics_rebuild(
    pool: &SqlitePool,
    profile_id: &str,
) -> Result<StatisticsRebuildPreview, String> {
    sqlx::query_as::<_, StatisticsRebuildPreview>(
        "SELECT COUNT(*) AS stream_records, COALESCE(SUM(CASE WHEN status='CONFIRMED' THEN 1 ELSE 0 END),0) AS confirmed_records, COALESCE(SUM(CASE WHEN status='ESTIMATED' THEN 1 ELSE 0 END),0) AS estimated_records FROM streams WHERE profile_id=?",
    )
    .bind(profile_id)
    .fetch_one(pool)
    .await
    .map_err(|error| error.to_string())
}

pub async fn rebuild_profile_statistics(pool: &SqlitePool, profile_id: &str) -> Result<(), String> {
    let mut tx = pool.begin().await.map_err(|error| error.to_string())?;
    refresh_analytics_rollups_tx(&mut tx, profile_id).await?;
    tx.commit().await.map_err(|error| error.to_string())?;
    Ok(())
}

#[derive(serde::Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct ReconciliationReviewItem {
    pub outcome: String,
    pub official_stream_id: i64,
    pub estimated_stream_id: Option<i64>,
    pub official_title: String,
    pub estimated_title: Option<String>,
    pub official_ended_at: String,
    pub estimated_ended_at: Option<String>,
    pub official_duration_ms: i64,
    pub estimated_duration_ms: Option<i64>,
    pub official_source: String,
    pub estimated_source: Option<String>,
}

pub async fn reconciliation_review(
    pool: &SqlitePool,
    profile_id: &str,
) -> Result<Vec<ReconciliationReviewItem>, String> {
    sqlx::query_as("SELECT r.outcome,r.official_stream_id,es.id AS estimated_stream_id,om.title AS official_title,em.title AS estimated_title,os.ended_at AS official_ended_at,es.ended_at AS estimated_ended_at,os.ms_played AS official_duration_ms,es.ms_played AS estimated_duration_ms,os.source AS official_source,es.source AS estimated_source FROM stream_reconciliations r JOIN streams os ON os.id=r.official_stream_id JOIN media_items om ON om.id=os.media_id LEFT JOIN streams es ON es.id=r.estimated_stream_id OR (r.outcome='CONFLICT' AND r.estimated_stream_id IS NULL AND es.profile_id=os.profile_id AND es.media_id=os.media_id AND es.source='LIVE_TRACKER' AND es.status='CONFLICTED' AND ABS((julianday(es.ended_at)-julianday(os.ended_at))*86400000)<=300000) LEFT JOIN media_items em ON em.id=es.media_id WHERE r.profile_id=? AND r.outcome IN ('MATCHED','POSSIBLE_MATCH','CONFLICT','UNMATCHED') ORDER BY CASE r.outcome WHEN 'CONFLICT' THEN 0 WHEN 'POSSIBLE_MATCH' THEN 1 WHEN 'UNMATCHED' THEN 2 ELSE 3 END,r.created_at DESC,r.id DESC LIMIT 100")
        .bind(profile_id).fetch_all(pool).await.map_err(|error| error.to_string())
}

#[derive(serde::Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateCluster {
    pub profile_id: String,
    pub fingerprint: String,
    pub occurrence_count: i64,
    pub first_seen: String,
    pub last_seen: String,
    pub sources: String,
    pub provenance: String,
}

pub async fn suspected_duplicate_clusters(
    pool: &SqlitePool,
    profile_id: &str,
) -> Result<Vec<DuplicateCluster>, String> {
    sqlx::query_as("SELECT s.profile_id,s.fingerprint,COUNT(*) AS occurrence_count,MIN(s.ended_at) AS first_seen,MAX(s.ended_at) AS last_seen,group_concat(DISTINCT s.source) AS sources,COALESCE(group_concat(DISTINCT f.filename),'No imported-file provenance') AS provenance FROM streams s LEFT JOIN stream_imports si ON si.stream_id=s.id LEFT JOIN import_files f ON f.id=si.import_file_id WHERE s.profile_id=? AND s.fingerprint IS NOT NULL GROUP BY s.profile_id,s.fingerprint HAVING COUNT(*)>1 ORDER BY occurrence_count DESC,last_seen DESC LIMIT 50")
        .bind(profile_id).fetch_all(pool).await.map_err(|e|e.to_string())
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReconciliationPreview {
    pub profile_id: String,
    pub official_stream_id: i64,
    pub estimated_stream_id: i64,
    pub outcome: String,
    pub confirmed_before: i64,
    pub estimated_before: i64,
    pub reconciled_before: i64,
    pub confirmed_after: i64,
    pub estimated_after: i64,
    pub reconciled_after: i64,
}

pub async fn preview_reconciliation(
    pool: &SqlitePool,
    profile_id: &str,
    official_id: i64,
    estimated_id: i64,
) -> Result<ReconciliationPreview, String> {
    let row: Option<(String, String, String, String, i64, i64)> = sqlx::query_as("SELECT r.outcome,os.profile_id,es.profile_id,es.status,os.ms_played,es.ms_played FROM stream_reconciliations r JOIN streams os ON os.id=r.official_stream_id JOIN streams es ON es.id=? AND es.media_id=os.media_id AND es.profile_id=os.profile_id AND (es.id=r.estimated_stream_id OR (r.outcome='CONFLICT' AND r.estimated_stream_id IS NULL AND es.status='CONFLICTED')) WHERE r.profile_id=? AND r.official_stream_id=? AND os.status='CONFIRMED' AND r.outcome IN ('POSSIBLE_MATCH','CONFLICT')")
        .bind(estimated_id).bind(profile_id).bind(official_id).fetch_optional(pool).await.map_err(|e|e.to_string())?;
    let (outcome, official_profile, estimated_profile, estimated_status, _, _) =
        row.ok_or_else(|| "Reconciliation candidate is stale or unavailable".to_owned())?;
    if official_profile != profile_id
        || estimated_profile != profile_id
        || estimated_status != "ESTIMATED" && estimated_status != "CONFLICTED"
    {
        return Err("Reconciliation candidate is stale or belongs to another profile".to_owned());
    }
    let (confirmed, estimated, reconciled): (i64,i64,i64) = sqlx::query_as("SELECT COALESCE(SUM(status='CONFIRMED'),0),COALESCE(SUM(status='ESTIMATED'),0),COALESCE(SUM(status='RECONCILED'),0) FROM streams WHERE profile_id=?").bind(profile_id).fetch_one(pool).await.map_err(|e|e.to_string())?;
    let after_confirmed = confirmed;
    let after_estimated = estimated - i64::from(estimated_status == "ESTIMATED");
    let after_reconciled = reconciled + 1;
    Ok(ReconciliationPreview {
        profile_id: profile_id.to_owned(),
        official_stream_id: official_id,
        estimated_stream_id: estimated_id,
        outcome,
        confirmed_before: confirmed,
        estimated_before: estimated,
        reconciled_before: reconciled,
        confirmed_after: after_confirmed,
        estimated_after: after_estimated,
        reconciled_after: after_reconciled,
    })
}

pub async fn confirm_reconciliation(
    pool: &SqlitePool,
    preview: ReconciliationPreview,
) -> Result<(), String> {
    let mut tx = pool.begin().await.map_err(|e| e.to_string())?;
    let affected=sqlx::query("UPDATE stream_reconciliations SET outcome='MATCHED',estimated_stream_id=? WHERE profile_id=? AND official_stream_id=? AND (estimated_stream_id=? OR (outcome='CONFLICT' AND estimated_stream_id IS NULL)) AND outcome=? AND outcome IN ('POSSIBLE_MATCH','CONFLICT')")
        .bind(preview.estimated_stream_id).bind(&preview.profile_id).bind(preview.official_stream_id).bind(preview.estimated_stream_id).bind(&preview.outcome).execute(&mut *tx).await.map_err(|e|e.to_string())?.rows_affected();
    if affected != 1 {
        return Err("Reconciliation candidate changed after preview".into());
    }
    let changed=sqlx::query("UPDATE streams SET status='RECONCILED' WHERE id=? AND profile_id=? AND status IN ('ESTIMATED','CONFLICTED')")
        .bind(preview.estimated_stream_id).bind(&preview.profile_id).execute(&mut *tx).await.map_err(|e|e.to_string())?.rows_affected();
    if changed != 1 {
        return Err("Estimated record changed after preview".into());
    }
    tx.commit().await.map_err(|e| e.to_string())
}

pub async fn profile_integrity_summary(
    pool: &SqlitePool,
    profile_id: &str,
) -> Result<ProfileIntegritySummary, String> {
    let row = sqlx::query_as::<_, (i64, i64, i64, i64, i64, i64, i64, Option<String>, Option<String>)>(
        "SELECT COALESCE(SUM(status='CONFIRMED'),0),COALESCE(SUM(status='ESTIMATED'),0),COALESCE(SUM(status='RECONCILED'),0),COALESCE(SUM(status='CONFLICTED'),0),COALESCE(SUM(CASE WHEN title IS NULL OR trim(title)='' THEN 1 ELSE 0 END),0),COALESCE(SUM(CASE WHEN media_type='UNKNOWN' THEN 1 ELSE 0 END),0),COUNT(*),MIN(ended_at),MAX(ended_at) FROM streams s JOIN media_items m ON m.id=s.media_id WHERE s.profile_id=?",
    )
    .bind(profile_id)
    .fetch_one(pool)
    .await
    .map_err(|error| error.to_string())?;
    let suspected_duplicate_records: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(duplicate_count-1),0) FROM (SELECT COUNT(*) AS duplicate_count FROM streams WHERE profile_id=? GROUP BY fingerprint HAVING COUNT(*)>1)",
    )
    .bind(profile_id)
    .fetch_one(pool)
    .await
    .map_err(|error| error.to_string())?;
    let (page_count, page_size): (i64, i64) = sqlx::query_as("SELECT (SELECT page_count FROM pragma_page_count),(SELECT page_size FROM pragma_page_size)")
        .fetch_one(pool)
        .await
        .map_err(|error| error.to_string())?;
    let integrity_result = integrity_check(pool).await?;
    let last_integrity_check = sqlx::query_scalar::<_, String>(
        "SELECT value FROM app_settings WHERE key='last-integrity-check'",
    )
    .fetch_optional(pool)
    .await
    .map_err(|error| error.to_string())?;
    Ok(ProfileIntegritySummary {
        confirmed_records: row.0,
        estimated_records: row.1,
        reconciled_records: row.2,
        conflicted_records: row.3,
        suspected_duplicate_records,
        missing_title_records: row.4,
        unknown_media_records: row.5,
        first_listened: row.7,
        last_listened: row.8,
        database_size_bytes: page_count.saturating_mul(page_size),
        integrity_result,
        last_integrity_check,
    })
}

#[derive(serde::Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct LocalProfile {
    pub id: String,
    pub name: String,
}

#[derive(serde::Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct ManagedImport {
    pub id: String,
    pub filename: String,
    pub imported_at: String,
    pub record_count: i64,
    pub total_count: i64,
    pub inserted_count: i64,
    pub duplicate_count: i64,
    pub error_count: i64,
    pub reconciled_count: i64,
    pub status: String,
    pub error_details: Option<String>,
}

#[derive(serde::Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct ExportedStream {
    #[serde(skip_serializing)]
    pub id: i64,
    pub ended_at: String,
    pub ms_played: i64,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub platform: Option<String>,
    pub skipped: Option<bool>,
    pub shuffle: Option<bool>,
    pub offline: Option<bool>,
    pub status: String,
    pub source: String,
}

#[derive(Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportOptions {
    pub start_inclusive: Option<String>,
    pub end_exclusive: Option<String>,
    pub media_type: String,
    pub fields: Vec<String>,
    pub include_summary: bool,
}

impl ExportOptions {
    pub fn validate(&self) -> Result<(), String> {
        const FIELDS: &[&str] = &[
            "endedAt", "msPlayed", "title", "artist", "album", "platform", "skipped", "shuffle",
            "offline", "status", "source",
        ];
        if !["ALL", "MUSIC", "PODCAST"].contains(&self.media_type.as_str()) {
            return Err("Unsupported export media type".into());
        }
        if self.fields.is_empty()
            || self
                .fields
                .iter()
                .any(|field| !FIELDS.contains(&field.as_str()))
        {
            return Err("Choose at least one supported export field".into());
        }
        if let (Some(start), Some(end)) = (&self.start_inclusive, &self.end_exclusive) {
            time::OffsetDateTime::parse(start, &time::format_description::well_known::Rfc3339)
                .map_err(|_| "Export dates must use RFC 3339 timestamps".to_owned())?;
            time::OffsetDateTime::parse(end, &time::format_description::well_known::Rfc3339)
                .map_err(|_| "Export dates must use RFC 3339 timestamps".to_owned())?;
            let parsed_start =
                time::OffsetDateTime::parse(start, &time::format_description::well_known::Rfc3339)
                    .map_err(|_| "Export dates must use RFC 3339 timestamps".to_owned())?;
            let parsed_end =
                time::OffsetDateTime::parse(end, &time::format_description::well_known::Rfc3339)
                    .map_err(|_| "Export dates must use RFC 3339 timestamps".to_owned())?;
            if parsed_start >= parsed_end {
                return Err("Export start must precede its exclusive end".into());
            }
        }
        for value in [&self.start_inclusive, &self.end_exclusive]
            .into_iter()
            .flatten()
        {
            time::OffsetDateTime::parse(value, &time::format_description::well_known::Rfc3339)
                .map_err(|_| "Export dates must use RFC 3339 timestamps".to_owned())?;
        }
        Ok(())
    }
}

pub fn export_record_fields(
    record: &ExportedStream,
    fields: &[String],
) -> Result<serde_json::Value, String> {
    let value = serde_json::to_value(record).map_err(|e| e.to_string())?;
    let mut selected = serde_json::Map::new();
    for field in fields {
        let Some(value) = value.get(field) else {
            return Err("Unsupported export field".into());
        };
        selected.insert(field.clone(), value.clone());
    }
    Ok(serde_json::Value::Object(selected))
}

pub async fn export_profile_page(
    pool: &SqlitePool,
    profile_id: &str,
    options: &ExportOptions,
    cursor: Option<(&str, i64)>,
) -> Result<Vec<ExportedStream>, String> {
    options.validate()?;
    let (cursor_time, cursor_id) =
        cursor.map_or((String::new(), 0), |(time, id)| (time.to_owned(), id));
    sqlx::query_as("SELECT s.id,s.ended_at,s.ms_played,m.title,(SELECT group_concat(a.name, ', ') FROM media_artists ma JOIN artists a ON a.id=ma.artist_id WHERE ma.media_id=m.id ORDER BY ma.credit_order) AS artist,al.name AS album,s.platform,s.skipped,s.shuffle,s.offline,s.status,s.source FROM streams s JOIN media_items m ON m.id=s.media_id LEFT JOIN albums al ON al.id=m.album_id WHERE s.profile_id=? AND (?='ALL' OR m.media_type=?) AND (? IS NULL OR s.ended_at>=?) AND (? IS NULL OR s.ended_at<?) AND (?='' OR s.ended_at>? OR (s.ended_at=? AND s.id>?)) ORDER BY s.ended_at,s.id LIMIT 500")
        .bind(profile_id).bind(&options.media_type).bind(&options.media_type).bind(&options.start_inclusive).bind(&options.start_inclusive).bind(&options.end_exclusive).bind(&options.end_exclusive).bind(&cursor_time).bind(&cursor_time).bind(&cursor_time).bind(cursor_id).fetch_all(pool).await.map_err(|e|e.to_string())
}

pub async fn export_profile_summary(
    pool: &SqlitePool,
    profile_id: &str,
    options: &ExportOptions,
) -> Result<(i64, i64), String> {
    options.validate()?;
    sqlx::query_as("SELECT COUNT(*),COALESCE(SUM(s.ms_played),0) FROM streams s JOIN media_items m ON m.id=s.media_id WHERE s.profile_id=? AND (?='ALL' OR m.media_type=?) AND (? IS NULL OR s.ended_at>=?) AND (? IS NULL OR s.ended_at<?)")
        .bind(profile_id).bind(&options.media_type).bind(&options.media_type).bind(&options.start_inclusive).bind(&options.start_inclusive).bind(&options.end_exclusive).bind(&options.end_exclusive).fetch_one(pool).await.map_err(|e|e.to_string())
}

pub async fn list_profiles(pool: &SqlitePool) -> Result<Vec<LocalProfile>, String> {
    sqlx::query_as("SELECT id,name FROM profiles ORDER BY created_at,id")
        .fetch_all(pool)
        .await
        .map_err(|e| e.to_string())
}

pub async fn create_profile(pool: &SqlitePool, id: &str, name: &str) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() || name.len() > 80 {
        return Err("Profile name must contain 1–80 characters.".into());
    }
    sqlx::query("INSERT INTO profiles(id,name) VALUES(?,?)")
        .bind(id)
        .bind(name)
        .execute(pool)
        .await
        .map(|_| ())
        .map_err(|e| e.to_string())
}

pub async fn rename_profile(pool: &SqlitePool, id: &str, name: &str) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() || name.len() > 80 {
        return Err("Profile name must contain 1–80 characters.".into());
    }
    let result = sqlx::query("UPDATE profiles SET name=?,updated_at=CURRENT_TIMESTAMP WHERE id=?")
        .bind(name)
        .bind(id)
        .execute(pool)
        .await
        .map_err(|e| e.to_string())?;
    if result.rows_affected() == 0 {
        return Err("Profile not found.".into());
    }
    Ok(())
}

pub async fn delete_profile(pool: &SqlitePool, id: &str) -> Result<(), String> {
    let mut tx = pool.begin().await.map_err(|e| e.to_string())?;
    let profile_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM profiles")
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
    let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM profiles WHERE id=?)")
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
    if !exists {
        return Err("Profile not found.".into());
    }
    if profile_count <= 1 {
        return Err("At least one local profile must remain.".into());
    }
    sqlx::query("DELETE FROM streams WHERE profile_id=?")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
    sqlx::query("DELETE FROM imports WHERE profile_id=?")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
    sqlx::query("DELETE FROM profiles WHERE id=?")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
    tx.commit().await.map_err(|e| e.to_string())
}

pub async fn export_profile(
    pool: &SqlitePool,
    profile_id: &str,
) -> Result<Vec<ExportedStream>, String> {
    sqlx::query_as("SELECT s.id,s.ended_at,s.ms_played,m.title,(SELECT group_concat(a.name, ', ') FROM media_artists ma JOIN artists a ON a.id=ma.artist_id WHERE ma.media_id=m.id ORDER BY ma.credit_order) AS artist,al.name AS album,s.platform,s.skipped,s.shuffle,s.offline,s.status,s.source FROM streams s JOIN media_items m ON m.id=s.media_id LEFT JOIN albums al ON al.id=m.album_id WHERE s.profile_id=? ORDER BY s.ended_at,s.id")
        .bind(profile_id).fetch_all(pool).await.map_err(|e| e.to_string())
}

pub async fn list_imports(
    pool: &SqlitePool,
    profile_id: &str,
) -> Result<Vec<ManagedImport>, String> {
    sqlx::query_as("SELECT i.id,ifile.filename,COALESCE(i.completed_at,i.started_at) AS imported_at,ifile.processed_count AS record_count,i.total_count,i.inserted_count,i.duplicate_count,i.error_count,i.reconciled_count,i.status,(SELECT group_concat(e.message, '; ') FROM import_errors e WHERE e.import_id=i.id AND e.import_file_id=ifile.id) AS error_details FROM imports i JOIN import_files ifile ON ifile.import_id=i.id WHERE i.profile_id=? ORDER BY i.started_at DESC,ifile.filename")
        .bind(profile_id).fetch_all(pool).await.map_err(|e| e.to_string())
}

pub async fn delete_import_file(
    pool: &SqlitePool,
    profile_id: &str,
    import_id: &str,
    filename: &str,
) -> Result<(), String> {
    let mut tx = pool.begin().await.map_err(|e| e.to_string())?;
    let file_id: String = sqlx::query_scalar("SELECT f.id FROM imports i JOIN import_files f ON f.import_id=i.id WHERE i.id=? AND i.profile_id=? AND f.filename=?")
        .bind(import_id).bind(profile_id).bind(filename).fetch_optional(&mut *tx).await.map_err(|e| e.to_string())?
        .ok_or("Import file not found in this profile.")?;
    let stream_ids: Vec<i64> =
        sqlx::query_scalar("SELECT stream_id FROM stream_imports WHERE import_file_id=?")
            .bind(&file_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
    sqlx::query("DELETE FROM import_files WHERE id=?")
        .bind(&file_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
    for stream_id in stream_ids {
        sqlx::query("DELETE FROM streams WHERE id=? AND NOT EXISTS(SELECT 1 FROM stream_imports WHERE stream_id=?)")
            .bind(stream_id).bind(stream_id).execute(&mut *tx).await.map_err(|e| e.to_string())?;
    }
    sqlx::query("DELETE FROM imports WHERE id=? AND profile_id=? AND NOT EXISTS(SELECT 1 FROM import_files WHERE import_id=?)")
        .bind(import_id).bind(profile_id).bind(import_id).execute(&mut *tx).await.map_err(|e| e.to_string())?;
    refresh_analytics_rollups_tx(&mut tx, profile_id).await?;
    tx.commit().await.map_err(|e| e.to_string())
}

pub async fn set_live_platform(
    pool: &SqlitePool,
    spotify_uri: &str,
    platform: &str,
) -> Result<(), String> {
    sqlx::query("UPDATE streams SET platform=?1 WHERE id=(SELECT s.id FROM streams s JOIN media_items m ON m.id=s.media_id WHERE m.spotify_uri=?2 AND s.source='LIVE_TRACKER' ORDER BY s.ended_at DESC LIMIT 1)")
        .bind(platform)
        .bind(spotify_uri)
        .execute(pool)
        .await
        .map(|_| ())
        .map_err(|e| e.to_string())
}

pub async fn record_live_estimate(
    pool: &SqlitePool,
    profile_id: &str,
    spotify_uri: &str,
    title: &str,
    ended_at: &str,
    started_at: &str,
    ms_played: u64,
) -> Result<(), String> {
    let mut tx = pool.begin().await.map_err(|e| e.to_string())?;
    let fingerprint = format!("live:{profile_id}:{spotify_uri}:{ended_at}:{ms_played}");
    let exists: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM streams WHERE profile_id=? AND fingerprint=?)",
    )
    .bind(profile_id)
    .bind(&fingerprint)
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| e.to_string())?;
    if exists {
        return tx.commit().await.map_err(|e| e.to_string());
    }
    sqlx::query("INSERT INTO media_items(spotify_uri,identity_key,media_type,title) VALUES(?,?,'MUSIC',?) ON CONFLICT(identity_key) DO UPDATE SET title=excluded.title, media_type='MUSIC'")
        .bind(spotify_uri).bind(spotify_uri).bind(title).execute(&mut *tx).await.map_err(|e| e.to_string())?;
    let media_id: i64 = sqlx::query_scalar("SELECT id FROM media_items WHERE identity_key=?")
        .bind(spotify_uri)
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
    let extended = sqlx::query("UPDATE streams SET ended_at=?1,ms_played=ms_played+?2,fingerprint=?3 WHERE id=(SELECT id FROM streams WHERE profile_id=?4 AND media_id=?5 AND source='LIVE_TRACKER' AND status='ESTIMATED' AND ABS(julianday(?6)-julianday(ended_at))<=5.0/86400 ORDER BY ended_at DESC LIMIT 1)")
        .bind(ended_at).bind(ms_played as i64).bind(&fingerprint).bind(profile_id).bind(media_id).bind(started_at)
        .execute(&mut *tx).await.map_err(|e| e.to_string())?;
    if extended.rows_affected() == 0 {
        sqlx::query("INSERT INTO streams(profile_id,media_id,ended_at,started_at,ms_played,platform,source,status,fingerprint) VALUES(?,?,?,?,?,'SPOTIFY_API','LIVE_TRACKER','ESTIMATED',?)")
            .bind(profile_id).bind(media_id).bind(ended_at).bind(started_at).bind(ms_played as i64).bind(fingerprint)
            .execute(&mut *tx).await.map_err(|e| e.to_string())?;
        refresh_analytics_rollups_tx(&mut tx, profile_id).await?;
    }
    tx.commit().await.map_err(|e| e.to_string())
}

pub async fn complete_live_play(
    pool: &SqlitePool,
    profile_id: &str,
    spotify_uri: &str,
    duration_ms: u64,
) -> Result<(), String> {
    sqlx::query("UPDATE streams SET ms_played=MAX(ms_played,?1) WHERE id=(SELECT s.id FROM streams s JOIN media_items m ON m.id=s.media_id WHERE s.profile_id=?2 AND m.spotify_uri=?3 AND s.source='LIVE_TRACKER' AND s.status='ESTIMATED' AND julianday('now')-julianday(s.ended_at)<=120.0/86400 ORDER BY s.ended_at DESC LIMIT 1)")
        .bind(duration_ms as i64)
        .bind(profile_id)
        .bind(spotify_uri)
        .execute(pool)
        .await
        .map_err(|e| e.to_string())?;
    rebuild_profile_statistics(pool, profile_id).await
}

pub async fn save_album_metadata(
    tx: &mut sqlx::SqliteConnection,
    track_uri: &str,
    album: &crate::spotify_auth::PlaybackAlbum,
) -> Result<(), String> {
    let updated = sqlx::query("UPDATE albums SET spotify_uri=?1, album_type=?2, image_path=?4 WHERE spotify_uri=?1 OR (spotify_uri IS NULL AND name=?3)")
        .bind(&album.uri).bind(&album.album_type).bind(&album.name).bind(&album.image_url)
        .execute(&mut *tx).await.map_err(|e| e.to_string())?;
    if updated.rows_affected() == 0 {
        sqlx::query("INSERT INTO albums(spotify_uri,name,album_type,image_path) VALUES(?,?,?,?)")
            .bind(&album.uri)
            .bind(&album.name)
            .bind(&album.album_type)
            .bind(&album.image_url)
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
    }
    sqlx::query("UPDATE media_items SET album_id=(SELECT id FROM albums WHERE spotify_uri=?) WHERE identity_key=? AND album_id IS NULL")
        .bind(&album.uri).bind(track_uri)
        .execute(&mut *tx).await.map_err(|e| e.to_string())?;
    Ok(())
}

pub async fn tracks_without_album_images(
    pool: &SqlitePool,
    limit: i64,
) -> Result<Vec<String>, String> {
    sqlx::query_scalar("SELECT m.spotify_uri FROM media_items m LEFT JOIN albums a ON a.id=m.album_id WHERE m.spotify_uri LIKE 'spotify:track:%' AND (a.id IS NULL OR a.image_path IS NULL) GROUP BY COALESCE(m.album_id,-m.id) ORDER BY MIN(m.id) LIMIT ?")
        .bind(limit)
        .fetch_all(pool)
        .await
        .map_err(|e| e.to_string())
}

pub async fn artists_without_images(
    pool: &SqlitePool,
    limit: i64,
) -> Result<Vec<(i64, String)>, String> {
    sqlx::query_as("SELECT a.id,a.name FROM artists a LEFT JOIN (SELECT ma.artist_id,SUM(s.ms_played) AS total FROM media_artists ma JOIN streams s ON s.media_id=ma.media_id GROUP BY ma.artist_id) t ON t.artist_id=a.id WHERE a.spotify_uri IS NULL ORDER BY t.total DESC,a.id LIMIT ?")
        .bind(limit)
        .fetch_all(pool)
        .await
        .map_err(|e| e.to_string())
}

pub async fn save_artist_images(
    pool: &SqlitePool,
    images: &[(i64, Option<(String, Option<String>)>)],
) -> Result<(), String> {
    let mut tx = pool.begin().await.map_err(|e| e.to_string())?;
    for (id, found) in images {
        let Some((uri, url)) = found else {
            sqlx::query("UPDATE artists SET image_path=COALESCE(image_path,'') WHERE id=?")
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(|e| e.to_string())?;
            continue;
        };
        let url = url.as_deref().unwrap_or("");
        let other: Option<(i64, Option<String>)> =
            sqlx::query_as("SELECT id,image_path FROM artists WHERE spotify_uri=? AND id<>?")
                .bind(uri)
                .bind(id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(|e| e.to_string())?;
        let mut keep = *id;
        if let Some((other_id, other_image)) = other {
            let other_has_image = other_image.is_some_and(|image| !image.is_empty());
            let (kept, dropped) = if other_has_image || url.is_empty() {
                (other_id, *id)
            } else {
                (*id, other_id)
            };
            for table in ["media_artists", "album_artists"] {
                sqlx::query(&format!(
                    "UPDATE OR IGNORE {table} SET artist_id=? WHERE artist_id=?"
                ))
                .bind(kept)
                .bind(dropped)
                .execute(&mut *tx)
                .await
                .map_err(|e| e.to_string())?;
                sqlx::query(&format!("DELETE FROM {table} WHERE artist_id=?"))
                    .bind(dropped)
                    .execute(&mut *tx)
                    .await
                    .map_err(|e| e.to_string())?;
            }
            sqlx::query("DELETE FROM artists WHERE id=?")
                .bind(dropped)
                .execute(&mut *tx)
                .await
                .map_err(|e| e.to_string())?;
            keep = kept;
        }
        sqlx::query(
            "UPDATE artists SET spotify_uri=?,image_path=COALESCE(NULLIF(image_path,''),?) WHERE id=?",
        )
        .bind(uri)
        .bind(url)
        .bind(keep)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
    }
    tx.commit().await.map_err(|e| e.to_string())
}

pub async fn record_recent_plays(
    pool: &SqlitePool,
    profile_id: &str,
    plays: &[crate::spotify_auth::RecentPlay],
) -> Result<u64, String> {
    let mut tx = pool.begin().await.map_err(|e| e.to_string())?;
    let newest: Option<String> = sqlx::query_scalar(
        "SELECT ended_at FROM streams WHERE profile_id=? ORDER BY julianday(ended_at) DESC LIMIT 1",
    )
    .bind(profile_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|e| e.to_string())?;
    let mut inserted = 0;
    let mut newest_first: Vec<_> = plays.iter().collect();
    newest_first.sort_by(|a, b| b.played_at.cmp(&a.played_at));
    for (index, play) in newest_first.iter().copied().enumerate() {
        let previous_end = newest_first
            .get(index + 1)
            .map(|previous| previous.played_at.clone())
            .or_else(|| newest.clone());
        let gap_ms: Option<i64> = match previous_end {
            Some(previous_end) => sqlx::query_scalar(
                "SELECT CAST(ROUND((julianday(?1)-julianday(?2))*86400000) AS INTEGER)",
            )
            .bind(&play.played_at)
            .bind(previous_end)
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| e.to_string())?,
            None => None,
        };
        let duration = play.duration_ms.map(|ms| ms as i64);
        let played_ms = match (duration, gap_ms) {
            (Some(duration), Some(gap)) => duration.min(gap.max(0)),
            (Some(duration), None) => duration,
            (None, gap) => gap.unwrap_or(0).max(0),
        };
        let fingerprint = format!("recent:{profile_id}:{}:{}", play.uri, play.played_at);
        let skip: bool = sqlx::query_scalar(
            "SELECT (?1 IS NOT NULL AND julianday(?2) <= julianday(?1)) OR EXISTS(SELECT 1 FROM streams WHERE profile_id=?3 AND fingerprint=?4) OR EXISTS(SELECT 1 FROM streams s JOIN media_items m ON m.id=s.media_id WHERE s.profile_id=?3 AND m.identity_key=?5 AND ABS(julianday(s.ended_at)-julianday(?2))*86400 <= 300)",
        )
        .bind(&newest)
        .bind(&play.played_at)
        .bind(profile_id)
        .bind(&fingerprint)
        .bind(&play.uri)
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
        if skip {
            continue;
        }
        sqlx::query("INSERT INTO media_items(spotify_uri,identity_key,media_type,title) VALUES(?,?,'MUSIC',?) ON CONFLICT(identity_key) DO UPDATE SET title=excluded.title, media_type='MUSIC'")
            .bind(&play.uri).bind(&play.uri).bind(&play.title).execute(&mut *tx).await.map_err(|e| e.to_string())?;
        let media_id: i64 = sqlx::query_scalar("SELECT id FROM media_items WHERE identity_key=?")
            .bind(&play.uri)
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
        sqlx::query("INSERT INTO streams(profile_id,media_id,ended_at,ms_played,platform,source,status,fingerprint) VALUES(?,?,?,?,'SPOTIFY_API','LIVE_TRACKER','ESTIMATED',?)")
            .bind(profile_id).bind(media_id).bind(&play.played_at).bind(played_ms).bind(fingerprint)
            .execute(&mut *tx).await.map_err(|e| e.to_string())?;
        if let Some(album) = &play.album {
            save_album_metadata(&mut tx, &play.uri, album).await?;
        }
        inserted += 1;
    }
    tx.commit().await.map_err(|e| e.to_string())?;
    Ok(inserted)
}

#[derive(Clone, sqlx::FromRow)]
pub struct LiveSession {
    pub spotify_uri: String,
    pub progress_ms: i64,
    pub observed_at: String,
    pub device_id: String,
}

pub async fn get_live_session(
    pool: &SqlitePool,
    profile_id: &str,
) -> Result<Option<LiveSession>, String> {
    sqlx::query_as(
        "SELECT spotify_uri,progress_ms,observed_at,device_id FROM live_sessions WHERE profile_id=?",
    )
    .bind(profile_id)
    .fetch_optional(pool)
    .await
    .map_err(|error| error.to_string())
}

pub async fn save_live_session(
    pool: &SqlitePool,
    profile_id: &str,
    device_id: &str,
    spotify_uri: &str,
    title: &str,
    progress_ms: u64,
    observed_at: &str,
    state: &str,
) -> Result<(), String> {
    sqlx::query("INSERT INTO live_sessions(profile_id,spotify_uri,title,progress_ms,observed_at,state,device_id) VALUES(?,?,?,?,?,?,?) ON CONFLICT(profile_id) DO UPDATE SET spotify_uri=excluded.spotify_uri,title=excluded.title,progress_ms=excluded.progress_ms,observed_at=excluded.observed_at,state=excluded.state,device_id=excluded.device_id")
        .bind(profile_id)
        .bind(spotify_uri)
        .bind(title)
        .bind(progress_ms as i64)
        .bind(observed_at)
        .bind(state)
        .bind(device_id)
        .execute(pool)
        .await
        .map_err(|error| error.to_string())?;
    Ok(())
}

pub async fn clear_live_session(pool: &SqlitePool, profile_id: &str) -> Result<(), String> {
    sqlx::query("DELETE FROM live_sessions WHERE profile_id=?")
        .bind(profile_id)
        .execute(pool)
        .await
        .map_err(|error| error.to_string())?;
    Ok(())
}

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
    let pool = SqlitePoolOptions::new()
        .max_connections(5)
        .connect_with(options)
        .await?;
    migrate(&pool).await?;
    Ok(pool)
}

pub async fn import_history(
    pool: &SqlitePool,
    profile_id: &str,
    filename: &str,
    bytes: &[u8],
) -> Result<ImportSummary, String> {
    import_history_cancellable(pool, profile_id, filename, bytes, || false).await
}

pub async fn import_history_cancellable(
    pool: &SqlitePool,
    profile_id: &str,
    filename: &str,
    bytes: &[u8],
    mut is_cancelled: impl FnMut() -> bool,
) -> Result<ImportSummary, String> {
    use crate::history::{HistorySchema, parse_history_report};
    use sha2::{Digest, Sha256};
    let content = std::str::from_utf8(bytes).map_err(|_| "File is not UTF-8".to_owned())?;
    let content = content.to_owned();
    let (schema, records, row_errors) =
        tokio::task::spawn_blocking(move || parse_history_report(&content))
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| format!("Invalid history JSON: {e:?}"))?;
    let hash = format!("{:x}", Sha256::digest(bytes));
    let source = match schema {
        HistorySchema::Extended => "SPOTIFY_EXTENDED_EXPORT",
        HistorySchema::Standard => "SPOTIFY_BASIC_EXPORT",
    };
    let import_id = uuid::Uuid::new_v4().to_string();
    let file_id = uuid::Uuid::new_v4().to_string();
    let mut tx = pool.begin().await.map_err(|e| e.to_string())?;
    if sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM profiles WHERE id=?")
        .bind(profile_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| e.to_string())?
        == 0
    {
        return Err("Profile does not exist".to_owned());
    }
    if sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM import_files f JOIN imports i ON i.id=f.import_id WHERE i.profile_id=? AND f.sha256=? AND f.status='COMPLETED'").bind(profile_id).bind(&hash).fetch_one(&mut *tx).await.map_err(|e| e.to_string())? > 0 {
        tx.rollback().await.map_err(|e| e.to_string())?;
        return Ok(ImportSummary { import_id, file_id, schema: schema.as_str().to_owned(), total: records.len() as i64 + row_errors.len() as i64, inserted: 0, errors: row_errors.len() as i64, skipped: true });
    }
    sqlx::query("INSERT INTO imports(id,profile_id,source,status) VALUES(?,?,?,'PROCESSING')")
        .bind(&import_id)
        .bind(profile_id)
        .bind(source)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
    sqlx::query("INSERT INTO import_files(id,import_id,filename,sha256,file_size,detected_schema,status) VALUES(?,?,?,?,?,?,'COMPLETED')")
        .bind(&file_id).bind(&import_id).bind(filename).bind(&hash).bind(bytes.len() as i64).bind(schema.as_str()).execute(&mut *tx).await.map_err(|e| e.to_string())?;
    let mut seen_in_file = std::collections::HashMap::<String, i64>::new();
    let mut media_ids = std::collections::HashMap::<String, i64>::new();
    let mut artist_ids = std::collections::HashMap::<String, i64>::new();
    let mut linked_artists = std::collections::HashSet::<(i64, i64)>::new();
    let mut album_ids = std::collections::HashMap::<String, i64>::new();
    let mut linked_albums = std::collections::HashSet::<i64>::new();
    let mut duplicate_count = 0_i64;
    let mut inserted_count = 0_i64;
    for (i, record) in records.iter().enumerate() {
        if is_cancelled() {
            return Err("Import cancelled".to_owned());
        }
        let identity = record
            .media_uri
            .clone()
            .unwrap_or_else(|| format!("unknown:{}", record.title.as_deref().unwrap_or("")));
        let media_id = if let Some(media_id) = media_ids.get(&identity) {
            *media_id
        } else {
            sqlx::query(
                "INSERT OR IGNORE INTO media_items(spotify_uri,identity_key,media_type,title) VALUES(?, ?, ?, ?)",
            )
            .bind(&record.media_uri)
            .bind(&identity)
            .bind(if record.media_uri.is_some() {
                "MUSIC"
            } else {
                "UNKNOWN"
            })
            .bind(record.title.as_deref().unwrap_or("Unknown media"))
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
            let media_id: i64 =
                sqlx::query_scalar("SELECT id FROM media_items WHERE identity_key=?")
                    .bind(&identity)
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(|e| e.to_string())?;
            media_ids.insert(identity.clone(), media_id);
            media_id
        };
        if let Some(artist) = record.artist.as_deref().filter(|v| !v.is_empty()) {
            let artist_id = if let Some(artist_id) = artist_ids.get(artist) {
                *artist_id
            } else {
                sqlx::query("INSERT OR IGNORE INTO artists(name,normalized_name) VALUES(?,?)")
                    .bind(artist)
                    .bind(artist.to_lowercase())
                    .execute(&mut *tx)
                    .await
                    .map_err(|e| e.to_string())?;
                let artist_id: i64 = sqlx::query_scalar(
                    "SELECT id FROM artists WHERE normalized_name=? AND name=? ORDER BY id LIMIT 1",
                )
                .bind(artist.to_lowercase())
                .bind(artist)
                .fetch_one(&mut *tx)
                .await
                .map_err(|e| e.to_string())?;
                artist_ids.insert(artist.to_owned(), artist_id);
                artist_id
            };
            if linked_artists.insert((media_id, artist_id)) {
                sqlx::query(
                    "INSERT OR IGNORE INTO media_artists(media_id,artist_id,is_primary) VALUES(?,?,1)",
                )
                .bind(media_id)
                .bind(artist_id)
                .execute(&mut *tx)
                .await
                .map_err(|e| e.to_string())?;
            }
        }
        if let Some(album) = record.album.as_deref().filter(|v| !v.is_empty()) {
            let album_id = if let Some(album_id) = album_ids.get(album) {
                *album_id
            } else {
                sqlx::query("INSERT INTO albums(name) SELECT ? WHERE NOT EXISTS(SELECT 1 FROM albums WHERE name=?)")
                    .bind(album).bind(album).execute(&mut *tx).await.map_err(|e| e.to_string())?;
                let album_id: i64 =
                    sqlx::query_scalar("SELECT id FROM albums WHERE name=? ORDER BY id LIMIT 1")
                        .bind(album)
                        .fetch_one(&mut *tx)
                        .await
                        .map_err(|e| e.to_string())?;
                album_ids.insert(album.to_owned(), album_id);
                album_id
            };
            if linked_albums.insert(media_id) {
                sqlx::query("UPDATE media_items SET album_id=? WHERE id=? AND album_id IS NULL")
                    .bind(album_id)
                    .bind(media_id)
                    .execute(&mut *tx)
                    .await
                    .map_err(|e| e.to_string())?;
            }
        }
        let ended = record
            .ended_at
            .format(&time::format_description::well_known::Rfc3339)
            .map_err(|e| e.to_string())?;
        let fingerprint = format!(
            "{}:{}:{}:{}:{}",
            profile_id,
            ended,
            record.ms_played,
            identity,
            record.platform.as_deref().unwrap_or("")
        );
        let occurrence = seen_in_file.entry(fingerprint.clone()).or_default();
        *occurrence += 1;
        let prior_count: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM streams WHERE profile_id=? AND fingerprint=?")
                .bind(profile_id)
                .bind(&fingerprint)
                .fetch_one(&mut *tx)
                .await
                .map_err(|e| e.to_string())?;
        let stream_id = if *occurrence <= prior_count {
            duplicate_count += 1;
            sqlx::query_scalar("SELECT id FROM streams WHERE profile_id=? AND fingerprint=? ORDER BY id LIMIT 1 OFFSET ?")
                .bind(profile_id).bind(&fingerprint).bind(*occurrence - 1).fetch_one(&mut *tx).await.map_err(|e| e.to_string())?
        } else {
            let result = sqlx::query("INSERT INTO streams(profile_id,media_id,ended_at,ms_played,platform,shuffle,skipped,offline,source,status,fingerprint) VALUES(?,?,?,?,?,?,?,?,?,'CONFIRMED',?)")
                .bind(profile_id).bind(media_id).bind(&ended).bind(record.ms_played).bind(&record.platform).bind(record.shuffle).bind(record.skipped).bind(record.offline).bind(source).bind(&fingerprint).execute(&mut *tx).await.map_err(|e| e.to_string())?;
            inserted_count += 1;
            result.last_insert_rowid()
        };
        sqlx::query(
            "INSERT INTO stream_imports(stream_id,import_file_id,occurrence_index) VALUES(?,?,?)",
        )
        .bind(stream_id)
        .bind(&file_id)
        .bind(i as i64)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
        reconcile_estimated_streams(
            &mut tx,
            profile_id,
            stream_id,
            media_id,
            &ended,
            record.ms_played,
        )
        .await?;
    }
    let count = records.len() as i64 + row_errors.len() as i64;
    let error_count = row_errors.len() as i64;
    sqlx::query("UPDATE imports SET completed_at=CURRENT_TIMESTAMP,total_count=?,inserted_count=?,duplicate_count=?,error_count=?,status=? WHERE id=?").bind(count).bind(inserted_count).bind(duplicate_count).bind(error_count).bind(if error_count == 0 { "COMPLETED" } else { "PARTIALLY_COMPLETED" }).bind(&import_id).execute(&mut *tx).await.map_err(|e| e.to_string())?;
    for (row_number, error) in &row_errors {
        sqlx::query("INSERT INTO import_errors(import_id,import_file_id,row_number,error_code,message) VALUES(?,?,?,?,?)")
            .bind(&import_id).bind(&file_id).bind(*row_number as i64).bind(format!("{error:?}")).bind(format!("Invalid history row: {error:?}"))
            .execute(&mut *tx).await.map_err(|e| e.to_string())?;
    }
    sqlx::query("UPDATE import_files SET processed_count=? WHERE id=?")
        .bind(count)
        .bind(&file_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
    if inserted_count > 0 {
        refresh_analytics_rollups_tx(&mut tx, profile_id).await?;
    }
    tx.commit().await.map_err(|e| e.to_string())?;
    Ok(ImportSummary {
        import_id,
        file_id,
        schema: schema.as_str().to_owned(),
        total: count,
        inserted: inserted_count,
        errors: error_count,
        skipped: false,
    })
}

async fn reconcile_estimated_streams(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    profile_id: &str,
    official_id: i64,
    media_id: i64,
    ended_at: &str,
    duration_ms: i64,
) -> Result<(), String> {
    let candidates: Vec<(i64, i64, f64)> = sqlx::query_as(
        "SELECT id, ms_played, ABS((julianday(ended_at)-julianday(?))*86400000) FROM streams WHERE profile_id=? AND media_id=? AND source='LIVE_TRACKER' AND status='ESTIMATED' AND ABS((julianday(ended_at)-julianday(?))*86400000)<=300000 ORDER BY id",
    )
    .bind(ended_at)
    .bind(profile_id)
    .bind(media_id)
    .bind(ended_at)
    .fetch_all(&mut **tx)
    .await
    .map_err(|error| error.to_string())?;
    let (outcome, estimated_id) = match candidates.as_slice() {
        [] => ("UNMATCHED", None),
        [(id, estimated_ms, time_delta_ms)] => {
            let close_duration =
                (estimated_ms - duration_ms).abs() <= (duration_ms.abs() / 10).max(10_000);
            if close_duration && *time_delta_ms <= 30_000.0 {
                sqlx::query("UPDATE streams SET status='RECONCILED' WHERE id=?")
                    .bind(id)
                    .execute(&mut **tx)
                    .await
                    .map_err(|error| error.to_string())?;
                ("MATCHED", Some(*id))
            } else {
                ("POSSIBLE_MATCH", Some(*id))
            }
        }
        candidates => {
            for (id, _, _) in candidates {
                sqlx::query("UPDATE streams SET status='CONFLICTED' WHERE id=?")
                    .bind(id)
                    .execute(&mut **tx)
                    .await
                    .map_err(|error| error.to_string())?;
            }
            ("CONFLICT", None)
        }
    };
    sqlx::query("INSERT OR IGNORE INTO stream_reconciliations(profile_id,official_stream_id,estimated_stream_id,outcome) VALUES(?,?,?,?)")
        .bind(profile_id)
        .bind(official_id)
        .bind(estimated_id)
        .bind(outcome)
        .execute(&mut **tx)
        .await
        .map_err(|error| error.to_string())?;
    Ok(())
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportSummary {
    pub import_id: String,
    pub file_id: String,
    pub schema: String,
    pub total: i64,
    pub inserted: i64,
    pub errors: i64,
    pub skipped: bool,
}

#[derive(Debug, serde::Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ListeningStatistics {
    pub total_ms: i64,
    pub total_records: i64,
    pub valid_streams: i64,
    pub unique_tracks: i64,
    pub unique_artists: i64,
    pub unique_albums: i64,
}

#[derive(Debug, serde::Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OverviewDataStatus {
    pub first_listened: Option<String>,
    pub last_listened: Option<String>,
    pub confirmed_records: i64,
    pub estimated_records: i64,
    pub last_imported: Option<String>,
    pub listening_days: i64,
}

#[derive(Debug, serde::Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OverviewDailyActivity {
    pub listening_days: i64,
    pub days: Vec<PeriodTotal>,
}

pub async fn overview_data_status(
    pool: &SqlitePool,
    profile_id: &str,
) -> Result<OverviewDataStatus, String> {
    ensure_analytics_rollups(pool, profile_id).await?;
    let row = sqlx::query_as::<_, (Option<String>, Option<String>, i64, i64, Option<String>)>(
        "SELECT MIN(first_day),MAX(last_day),COALESCE(SUM(confirmed_records),0),COALESCE(SUM(estimated_records),0),(SELECT MAX(COALESCE(i.completed_at,i.started_at)) FROM imports i WHERE i.profile_id=?) FROM (SELECT MIN(day) AS first_day,MAX(day) AS last_day,SUM(plays)-(SELECT COUNT(*) FROM streams s JOIN media_items m ON m.id=s.media_id WHERE s.profile_id=? AND s.status='ESTIMATED' AND m.media_type='MUSIC') AS confirmed_records,0 AS estimated_records FROM analytics_day_totals WHERE profile_id=? UNION ALL SELECT MIN(s.ended_at),MAX(s.ended_at),0,COUNT(*) FROM streams s JOIN media_items m ON m.id=s.media_id WHERE s.profile_id=? AND s.status='ESTIMATED' AND m.media_type='MUSIC')",
    )
    .bind(profile_id)
    .bind(profile_id)
    .bind(profile_id)
    .bind(profile_id)
    .fetch_one(pool)
    .await
    .map_err(|error| error.to_string())?;
    let listening_days = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM analytics_day_totals WHERE profile_id=?",
    )
    .bind(profile_id)
    .fetch_one(pool)
    .await
    .map_err(|error| error.to_string())?;
    Ok(OverviewDataStatus {
        first_listened: row.0,
        last_listened: row.1,
        confirmed_records: row.2,
        estimated_records: row.3,
        last_imported: row.4,
        listening_days,
    })
}

pub async fn overview_daily_activity(
    pool: &SqlitePool,
    profile_id: &str,
    start_inclusive: &str,
    end_exclusive: &str,
) -> Result<OverviewDailyActivity, String> {
    ensure_analytics_rollups(pool, profile_id).await?;
    let days = sqlx::query_as::<_, (String, i64, i64)>(
        "SELECT day,plays,listening_ms FROM analytics_day_totals WHERE profile_id=? AND day>=substr(?,1,10) AND day<substr(?,1,10) ORDER BY day",
    )
    .bind(profile_id)
    .bind(start_inclusive)
    .bind(end_exclusive)
    .fetch_all(pool)
    .await
    .map_err(|error| error.to_string())?
    .into_iter()
    .map(|(period, plays, listening_ms)| PeriodTotal {
        period,
        plays,
        listening_ms,
    })
    .collect();
    let listening_days = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM analytics_day_totals WHERE profile_id=?",
    )
    .bind(profile_id)
    .fetch_one(pool)
    .await
    .map_err(|error| error.to_string())?;
    Ok(OverviewDailyActivity {
        listening_days,
        days,
    })
}

#[derive(Debug, serde::Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RankedMedia {
    pub media_id: i64,
    pub title: String,
    pub plays: i64,
    pub listening_ms: i64,
    pub image_url: Option<String>,
}

#[derive(Debug, serde::Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PeriodTotal {
    pub period: String,
    pub plays: i64,
    pub listening_ms: i64,
}

#[derive(Debug, serde::Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AnalyticsBucket {
    pub label: String,
    pub plays: i64,
    pub listening_ms: i64,
}

#[derive(Debug, serde::Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AdvancedAnalytics {
    pub total_ms: i64,
    pub average_daily_ms: i64,
    pub previous_period_ms: i64,
    pub skip_rate_percent: i64,
    pub by_hour: Vec<AnalyticsBucket>,
    pub by_weekday: Vec<AnalyticsBucket>,
    pub by_platform: Vec<AnalyticsBucket>,
    pub by_weekday_hour: Vec<AnalyticsBucket>,
    pub track_rank_trends: Vec<TrackRankTrend>,
}

#[derive(Debug, serde::Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ReplaySummary {
    pub period: String,
    pub total_ms: i64,
    pub play_count: i64,
    pub skipped_count: i64,
    pub track_count: i64,
    pub top_track: Option<String>,
}

pub async fn replay_summary(
    pool: &SqlitePool,
    profile_id: &str,
    period: &str,
    year: Option<i32>,
    month: Option<u32>,
) -> Result<ReplaySummary, String> {
    let (start, end) = match period {
        "lifetime" => (
            "0000-01-01T00:00:00Z".to_string(),
            "9999-12-31T23:59:59Z".to_string(),
        ),
        "year" => {
            let y = year.ok_or("year is required")?;
            (
                format!("{y:04}-01-01T00:00:00Z"),
                format!("{:04}-01-01T00:00:00Z", y + 1),
            )
        }
        "month" => {
            let y = year.ok_or("year is required")?;
            let m = month
                .filter(|m| (1..=12).contains(m))
                .ok_or("month must be between 1 and 12")?;
            let next = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
            (
                format!("{y:04}-{m:02}-01T00:00:00Z"),
                format!("{:04}-{:02}-01T00:00:00Z", next.0, next.1),
            )
        }
        _ => return Err("period must be lifetime, year, or month".into()),
    };
    let row = sqlx::query_as::<_, (i64, i64, i64, i64)>("SELECT COALESCE(SUM(s.ms_played),0),COUNT(*),SUM(CASE WHEN s.skipped=1 THEN 1 ELSE 0 END),COUNT(DISTINCT m.id) FROM streams s JOIN media_items m ON m.id=s.media_id WHERE s.profile_id=? AND s.status IN ('CONFIRMED','ESTIMATED') AND m.media_type='MUSIC' AND s.ended_at>=? AND s.ended_at<?")
        .bind(profile_id).bind(&start).bind(&end).fetch_one(pool).await.map_err(|e| e.to_string())?;
    let top_track = sqlx::query_scalar::<_, String>("SELECT m.title FROM streams s JOIN media_items m ON m.id=s.media_id WHERE s.profile_id=? AND s.status IN ('CONFIRMED','ESTIMATED') AND m.media_type='MUSIC' AND s.ended_at>=? AND s.ended_at<? GROUP BY m.id ORDER BY SUM(s.ms_played) DESC,m.title LIMIT 1")
        .bind(profile_id).bind(&start).bind(&end).fetch_optional(pool).await.map_err(|e| e.to_string())?;
    Ok(ReplaySummary {
        period: period.into(),
        total_ms: row.0,
        play_count: row.1,
        skipped_count: row.2,
        track_count: row.3,
        top_track,
    })
}

#[derive(Debug, serde::Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TrackRankTrend {
    pub title: String,
    pub current_rank: Option<i64>,
    pub previous_rank: Option<i64>,
}

fn month_key(value: time::OffsetDateTime) -> String {
    format!("{:04}-{:02}", value.year(), value.month() as u8)
}

fn month_key_after(value: time::OffsetDateTime) -> Result<String, String> {
    let (year, month) = if value.month() == time::Month::December {
        (value.year() + 1, time::Month::January)
    } else {
        (
            value.year(),
            time::Month::try_from(value.month() as u8 + 1).map_err(|e| e.to_string())?,
        )
    };
    let first_day = time::Date::from_calendar_date(year, month, 1).map_err(|e| e.to_string())?;
    Ok(format!(
        "{:04}-{:02}",
        first_day.year(),
        first_day.month() as u8
    ))
}

fn is_utc_month_boundary(value: time::OffsetDateTime) -> bool {
    value.offset() == time::UtcOffset::UTC
        && value.day() == 1
        && value.hour() == 0
        && value.minute() == 0
        && value.second() == 0
        && value.nanosecond() == 0
}

async fn advanced_analytics_from_month_rollups(
    pool: &SqlitePool,
    profile_id: &str,
    current_start_month: &str,
    current_end_month: &str,
    previous_start_inclusive: &str,
    days: i64,
) -> Result<AdvancedAnalytics, String> {
    use std::collections::HashMap;

    let ensure_started = std::time::Instant::now();
    ensure_analytics_rollups(pool, profile_id).await?;
    let ensure_ms = ensure_started.elapsed().as_millis();
    let previous_start = time::OffsetDateTime::parse(
        previous_start_inclusive,
        &time::format_description::well_known::Rfc3339,
    )
    .map_err(|error| error.to_string())?;
    let previous_start_month = if is_utc_month_boundary(previous_start) {
        month_key(previous_start)
    } else {
        month_key_after(previous_start)?
    };
    let pattern_started = std::time::Instant::now();
    let pattern_rows = sqlx::query_as::<_, (String, String, String, i64, i64, i64)>(
        "SELECT weekday,hour,platform,SUM(plays),SUM(listening_ms),SUM(skipped) FROM analytics_month_patterns WHERE profile_id=? AND month>=? AND month<? GROUP BY weekday,hour,platform",
    )
    .bind(profile_id)
    .bind(current_start_month)
    .bind(current_end_month)
    .fetch_all(pool)
    .await
    .map_err(|error| error.to_string())?;
    let pattern_ms = pattern_started.elapsed().as_millis();
    let mut by_hour = vec![(0_i64, 0_i64); 24];
    let mut by_weekday = vec![(0_i64, 0_i64); 7];
    let mut by_weekday_hour = vec![vec![(0_i64, 0_i64); 24]; 7];
    let mut by_platform = HashMap::<String, (i64, i64)>::new();
    let mut total_ms = 0_i64;
    let mut all_plays = 0_i64;
    let mut skipped = 0_i64;
    for (weekday, hour, platform, plays, listening_ms, skipped_plays) in pattern_rows {
        let weekday = weekday
            .parse::<usize>()
            .map_err(|error| error.to_string())?;
        let hour = hour.parse::<usize>().map_err(|error| error.to_string())?;
        total_ms += listening_ms;
        all_plays += plays;
        skipped += skipped_plays;
        by_hour[hour].0 += plays;
        by_hour[hour].1 += listening_ms;
        by_weekday[weekday].0 += plays;
        by_weekday[weekday].1 += listening_ms;
        by_weekday_hour[weekday][hour].0 += plays;
        by_weekday_hour[weekday][hour].1 += listening_ms;
        let bucket = by_platform.entry(platform).or_default();
        bucket.0 += plays;
        bucket.1 += listening_ms;
    }

    let buckets = |values: Vec<(i64, i64)>, label: fn(usize) -> String| {
        values
            .into_iter()
            .enumerate()
            .filter(|(_, (plays, _))| *plays > 0)
            .map(|(index, (plays, listening_ms))| AnalyticsBucket {
                label: label(index),
                plays,
                listening_ms,
            })
            .collect::<Vec<_>>()
    };
    let by_hour = buckets(by_hour, |hour| format!("{hour:02}"));
    let by_weekday = buckets(by_weekday, |weekday| weekday.to_string());
    let by_weekday_hour = by_weekday_hour
        .into_iter()
        .enumerate()
        .flat_map(|(weekday, hours)| {
            hours
                .into_iter()
                .enumerate()
                .filter(|(_, (plays, _))| *plays > 0)
                .map(move |(hour, (plays, listening_ms))| AnalyticsBucket {
                    label: format!("{weekday}-{hour:02}"),
                    plays,
                    listening_ms,
                })
        })
        .collect::<Vec<_>>();
    let mut by_platform = by_platform
        .into_iter()
        .map(|(label, (plays, listening_ms))| AnalyticsBucket {
            label,
            plays,
            listening_ms,
        })
        .collect::<Vec<_>>();
    by_platform.sort_by(|left, right| {
        right
            .plays
            .cmp(&left.plays)
            .then_with(|| left.label.cmp(&right.label))
    });

    let previous_started = std::time::Instant::now();
    let previous_full_ms = sqlx::query_scalar::<_, i64>(
        "SELECT COALESCE(SUM(listening_ms),0) FROM analytics_month_patterns WHERE profile_id=? AND month>=? AND month<?",
    )
    .bind(profile_id)
    .bind(&previous_start_month)
    .bind(current_start_month)
    .fetch_one(pool)
    .await
    .map_err(|error| error.to_string())?;
    let previous_edge_end = format!("{}-01T00:00:00Z", previous_start_month);
    let previous_edge_ms = if is_utc_month_boundary(previous_start) {
        0
    } else {
        sqlx::query_scalar::<_, i64>(
            "SELECT COALESCE(SUM(s.ms_played),0) FROM streams s JOIN media_items m ON m.id=s.media_id WHERE s.profile_id=? AND s.status IN ('CONFIRMED','ESTIMATED') AND m.media_type='MUSIC' AND s.ended_at>=? AND s.ended_at<?",
        )
        .bind(profile_id)
        .bind(previous_start_inclusive)
        .bind(&previous_edge_end)
        .fetch_one(pool)
        .await
        .map_err(|error| error.to_string())?
    };
    let previous_period_ms = previous_full_ms + previous_edge_ms;
    let previous_ms = previous_started.elapsed().as_millis();
    async fn top_from_months(
        pool: &SqlitePool,
        profile_id: &str,
        start_month: &str,
        end_month: &str,
        limit: i64,
    ) -> Result<Vec<RankedMedia>, String> {
        let rows = sqlx::query_as::<_, (i64, String, i64, i64)>(
            "SELECT monthly.media_id,m.title,SUM(monthly.plays),SUM(monthly.listening_ms) FROM analytics_month_media monthly JOIN media_items m ON m.id=monthly.media_id WHERE monthly.profile_id=? AND monthly.month>=? AND monthly.month<? GROUP BY monthly.media_id,m.title ORDER BY SUM(monthly.listening_ms) DESC,m.title ASC LIMIT ?",
        )
        .bind(profile_id)
        .bind(start_month)
        .bind(end_month)
        .bind(limit)
        .fetch_all(pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(rows
            .into_iter()
            .map(|(media_id, title, plays, listening_ms)| RankedMedia {
                media_id,
                title,
                plays,
                listening_ms,
                image_url: None,
            })
            .collect())
    }
    let current_started = std::time::Instant::now();
    let current =
        top_from_months(pool, profile_id, current_start_month, current_end_month, 10).await?;
    let current_ms = current_started.elapsed().as_millis();
    let prior_started = std::time::Instant::now();
    let mut previous = top_from_months(
        pool,
        profile_id,
        &previous_start_month,
        current_start_month,
        i64::MAX,
    )
    .await?;
    if !is_utc_month_boundary(previous_start) {
        let edge_rows = sqlx::query_as::<_, (i64, String, i64, i64)>(
            "SELECT s.media_id,COALESCE(m.title,''),COUNT(*),SUM(s.ms_played) FROM streams s JOIN media_items m ON m.id=s.media_id WHERE s.profile_id=? AND s.status IN ('CONFIRMED','ESTIMATED') AND m.media_type='MUSIC' AND s.ended_at>=? AND s.ended_at<? GROUP BY s.media_id,m.title",
        )
        .bind(profile_id)
        .bind(previous_start_inclusive)
        .bind(&previous_edge_end)
        .fetch_all(pool)
        .await
        .map_err(|error| error.to_string())?;
        let mut previous_by_media = previous
            .into_iter()
            .map(|track| (track.media_id, track))
            .collect::<HashMap<_, _>>();
        for (media_id, title, plays, listening_ms) in edge_rows {
            let track = previous_by_media.entry(media_id).or_insert(RankedMedia {
                media_id,
                title,
                plays: 0,
                listening_ms: 0,
                image_url: None,
            });
            track.plays += plays;
            track.listening_ms += listening_ms;
        }
        previous = previous_by_media.into_values().collect();
        previous.sort_by(|left, right| {
            right
                .listening_ms
                .cmp(&left.listening_ms)
                .then_with(|| left.title.cmp(&right.title))
        });
        previous.truncate(10);
    }
    let prior_ms = prior_started.elapsed().as_millis();
    let mut track_rank_trends = Vec::new();
    for (index, track) in current.iter().enumerate() {
        let previous_rank = previous
            .iter()
            .position(|item| item.media_id == track.media_id)
            .map(|rank| rank as i64 + 1);
        track_rank_trends.push(TrackRankTrend {
            title: track.title.clone(),
            current_rank: Some(index as i64 + 1),
            previous_rank,
        });
    }
    for (index, track) in previous
        .iter()
        .enumerate()
        .filter(|(_, track)| !current.iter().any(|item| item.media_id == track.media_id))
    {
        track_rank_trends.push(TrackRankTrend {
            title: track.title.clone(),
            current_rank: None,
            previous_rank: Some(index as i64 + 1),
        });
    }
    if std::env::var_os("SPOTLIFETIME_BENCH_TRACE").is_some() {
        eprintln!(
            "ANALYTICS_TRACE: ensure={ensure_ms}ms patterns={pattern_ms}ms previous={previous_ms}ms current_rank={current_ms}ms previous_rank={prior_ms}ms"
        );
    }
    Ok(AdvancedAnalytics {
        total_ms,
        average_daily_ms: total_ms / days,
        previous_period_ms,
        skip_rate_percent: if all_plays == 0 {
            0
        } else {
            skipped * 100 / all_plays
        },
        by_hour,
        by_weekday,
        by_platform,
        by_weekday_hour,
        track_rank_trends,
    })
}

pub async fn advanced_analytics(
    pool: &SqlitePool,
    profile_id: &str,
    start_inclusive: &str,
    end_exclusive: &str,
) -> Result<AdvancedAnalytics, String> {
    use futures_util::TryStreamExt;
    use std::collections::HashMap;

    let start = time::OffsetDateTime::parse(
        start_inclusive,
        &time::format_description::well_known::Rfc3339,
    )
    .map_err(|e| e.to_string())?;
    let end = time::OffsetDateTime::parse(
        end_exclusive,
        &time::format_description::well_known::Rfc3339,
    )
    .map_err(|e| e.to_string())?;
    let days = (end - start).whole_days().max(1);
    let previous_start = (start - time::Duration::days(days))
        .format(&time::format_description::well_known::Rfc3339)
        .map_err(|e| e.to_string())?;
    if is_utc_month_boundary(start) && is_utc_month_boundary(end) {
        return advanced_analytics_from_month_rollups(
            pool,
            profile_id,
            &month_key(start),
            &month_key(end),
            &previous_start,
            days,
        )
        .await;
    }

    let titles = sqlx::query_as::<_, (i64, String)>(
        "SELECT id,title FROM media_items WHERE media_type='MUSIC'",
    )
    .fetch_all(pool)
    .await
    .map_err(|e| e.to_string())?
    .into_iter()
    .collect::<HashMap<_, _>>();

    let mut by_hour = vec![(0_i64, 0_i64); 24];
    let mut by_weekday = vec![(0_i64, 0_i64); 7];
    let mut by_weekday_hour = vec![vec![(0_i64, 0_i64); 24]; 7];
    let mut by_platform = HashMap::<String, (i64, i64)>::new();
    let mut current_tracks = HashMap::<i64, (i64, i64)>::new();
    let mut previous_tracks = HashMap::<i64, (i64, i64)>::new();
    let mut total_ms = 0_i64;
    let mut previous_period_ms = 0_i64;
    let mut all_plays = 0_i64;
    let mut skipped = 0_i64;

    let mut rows = sqlx::query_as::<_, (i64, String, String, i64, i64, String, i64)>(
        "SELECT s.media_id,COALESCE(strftime('%H',s.ended_at),'00'),COALESCE(strftime('%w',s.ended_at),'0'),s.ms_played,COALESCE(s.skipped,0),COALESCE(s.platform,'Unknown'),CASE WHEN s.ended_at>=? THEN 1 ELSE 0 END FROM streams s JOIN media_items m ON m.id=s.media_id WHERE s.profile_id=? AND s.status IN ('CONFIRMED','ESTIMATED') AND m.media_type='MUSIC' AND s.ended_at>=? AND s.ended_at<?",
    )
    .bind(start_inclusive)
    .bind(profile_id)
    .bind(&previous_start)
    .bind(end_exclusive)
    .fetch(pool);
    while let Some((media_id, hour, weekday, ms_played, is_skipped, platform, is_current)) =
        rows.try_next().await.map_err(|e| e.to_string())?
    {
        if is_current == 1 {
            total_ms += ms_played;
            all_plays += 1;
            skipped += i64::from(is_skipped == 1);

            let hour = hour.parse::<usize>().map_err(|e| e.to_string())?;
            let weekday = weekday.parse::<usize>().map_err(|e| e.to_string())?;
            by_hour[hour].0 += 1;
            by_hour[hour].1 += ms_played;
            by_weekday[weekday].0 += 1;
            by_weekday[weekday].1 += ms_played;
            by_weekday_hour[weekday][hour].0 += 1;
            by_weekday_hour[weekday][hour].1 += ms_played;

            let bucket = by_platform.entry(platform).or_default();
            bucket.0 += 1;
            bucket.1 += ms_played;
            let track = current_tracks.entry(media_id).or_default();
            track.0 += 1;
            track.1 += ms_played;
        } else {
            previous_period_ms += ms_played;
            let track = previous_tracks.entry(media_id).or_default();
            track.0 += 1;
            track.1 += ms_played;
        }
    }

    let buckets = |values: Vec<(i64, i64)>, label: fn(usize) -> String| {
        values
            .into_iter()
            .enumerate()
            .filter(|(_, (plays, _))| *plays > 0)
            .map(|(index, (plays, listening_ms))| AnalyticsBucket {
                label: label(index),
                plays,
                listening_ms,
            })
            .collect::<Vec<_>>()
    };
    let by_hour = buckets(by_hour, |hour| format!("{hour:02}"));
    let by_weekday = buckets(by_weekday, |weekday| weekday.to_string());
    let by_weekday_hour = by_weekday_hour
        .into_iter()
        .enumerate()
        .flat_map(|(weekday, hours)| {
            hours
                .into_iter()
                .enumerate()
                .filter(|(_, (plays, _))| *plays > 0)
                .map(move |(hour, (plays, listening_ms))| AnalyticsBucket {
                    label: format!("{weekday}-{hour:02}"),
                    plays,
                    listening_ms,
                })
        })
        .collect::<Vec<_>>();
    let mut by_platform = by_platform
        .into_iter()
        .map(|(label, (plays, listening_ms))| AnalyticsBucket {
            label,
            plays,
            listening_ms,
        })
        .collect::<Vec<_>>();
    by_platform.sort_by(|left, right| {
        right
            .plays
            .cmp(&left.plays)
            .then_with(|| left.label.cmp(&right.label))
    });

    let rank_tracks = |totals: HashMap<i64, (i64, i64)>| {
        let mut tracks = totals
            .into_iter()
            .map(|(media_id, (plays, listening_ms))| RankedMedia {
                media_id,
                title: titles.get(&media_id).cloned().unwrap_or_default(),
                plays,
                listening_ms,
                image_url: None,
            })
            .collect::<Vec<_>>();
        tracks.sort_by(|left, right| {
            right
                .listening_ms
                .cmp(&left.listening_ms)
                .then_with(|| left.title.cmp(&right.title))
                .then_with(|| left.media_id.cmp(&right.media_id))
        });
        tracks.truncate(10);
        tracks
    };
    let current = rank_tracks(current_tracks);
    let previous = rank_tracks(previous_tracks);
    let mut track_rank_trends = Vec::new();
    for (index, track) in current.iter().enumerate() {
        let previous_rank = previous
            .iter()
            .position(|item| item.media_id == track.media_id)
            .map(|rank| rank as i64 + 1);
        track_rank_trends.push(TrackRankTrend {
            title: track.title.clone(),
            current_rank: Some(index as i64 + 1),
            previous_rank,
        });
    }
    for (index, track) in previous
        .iter()
        .enumerate()
        .filter(|(_, track)| !current.iter().any(|item| item.media_id == track.media_id))
    {
        track_rank_trends.push(TrackRankTrend {
            title: track.title.clone(),
            current_rank: None,
            previous_rank: Some(index as i64 + 1),
        });
    }
    Ok(AdvancedAnalytics {
        total_ms,
        average_daily_ms: total_ms / days,
        previous_period_ms,
        skip_rate_percent: if all_plays == 0 {
            0
        } else {
            skipped * 100 / all_plays
        },
        by_hour,
        by_weekday,
        by_platform,
        by_weekday_hour,
        track_rank_trends,
    })
}

#[derive(Debug, serde::Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LibraryItem {
    pub media_id: i64,
    pub title: String,
    pub plays: i64,
    pub listening_ms: i64,
}

#[derive(Debug, serde::Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CatalogItem {
    pub media_id: i64,
    pub title: String,
    pub plays: i64,
    pub listening_ms: i64,
    pub album: Option<String>,
    pub artist: Option<String>,
    pub average_ms: Option<i64>,
    pub skip_rate_percent: Option<i64>,
    pub first_played: Option<String>,
    pub last_played: Option<String>,
    pub listening_days: Option<i64>,
    pub spotify_uri: Option<String>,
    pub album_type: Option<String>,
    pub image_url: Option<String>,
}

#[derive(Debug, serde::Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    pub stream_id: i64,
    pub ended_at: String,
    pub title: String,
    pub artist: Option<String>,
    pub ms_played: i64,
    pub platform: Option<String>,
    pub skipped: Option<bool>,
    pub shuffle: Option<bool>,
    pub offline: Option<bool>,
    pub source: String,
    pub status: String,
    pub reconciliation: Option<String>,
    pub image_url: Option<String>,
}

pub async fn history_page(
    pool: &SqlitePool,
    profile_id: &str,
    search: &str,
    platform: Option<&str>,
    source: Option<&str>,
    status: Option<&str>,
    skipped: Option<bool>,
    shuffle: Option<bool>,
    offline: Option<bool>,
    start_inclusive: Option<&str>,
    end_exclusive: Option<&str>,
    newest_first: bool,
    limit: i64,
    offset: i64,
) -> Result<Vec<HistoryEntry>, String> {
    let order = if newest_first { "DESC" } else { "ASC" };
    let sql = format!(
        "SELECT s.id,s.ended_at,m.title,a.name,s.ms_played,s.platform,s.skipped,s.shuffle,s.offline,COALESCE((SELECT group_concat(DISTINCT i.source) FROM stream_imports si JOIN import_files f ON f.id=si.import_file_id JOIN imports i ON i.id=f.import_id WHERE si.stream_id=s.id),s.source),s.status,(SELECT outcome FROM stream_reconciliations r WHERE r.official_stream_id=s.id OR r.estimated_stream_id=s.id ORDER BY r.id DESC LIMIT 1),NULLIF(al.image_path,'') FROM streams s JOIN media_items m ON m.id=s.media_id LEFT JOIN media_artists ma ON ma.media_id=m.id AND ma.is_primary=1 LEFT JOIN artists a ON a.id=ma.artist_id LEFT JOIN albums al ON al.id=m.album_id WHERE s.profile_id=? AND s.status IN ('CONFIRMED','ESTIMATED','RECONCILED') AND m.media_type='MUSIC' AND (?='' OR m.title LIKE ? OR COALESCE(a.name,'') LIKE ? OR COALESCE(al.name,'') LIKE ?) AND (? IS NULL OR s.platform=?) AND (? IS NULL OR EXISTS(SELECT 1 FROM stream_imports si JOIN import_files f ON f.id=si.import_file_id JOIN imports i ON i.id=f.import_id WHERE si.stream_id=s.id AND i.source=?) OR s.source=? ) AND (? IS NULL OR s.status=?) AND (? IS NULL OR s.skipped=?) AND (? IS NULL OR s.shuffle=?) AND (? IS NULL OR s.offline=?) AND (? IS NULL OR s.ended_at>=?) AND (? IS NULL OR s.ended_at<?) ORDER BY s.ended_at {order},s.id {order} LIMIT ? OFFSET ?"
    );
    sqlx::query_as::<
        _,
        (
            i64,
            String,
            String,
            Option<String>,
            i64,
            Option<String>,
            Option<bool>,
            Option<bool>,
            Option<bool>,
            String,
            String,
            Option<String>,
            Option<String>,
        ),
    >(&sql)
    .bind(profile_id)
    .bind(search)
    .bind(format!("%{search}%"))
    .bind(format!("%{search}%"))
    .bind(format!("%{search}%"))
    .bind(platform)
    .bind(platform)
    .bind(source)
    .bind(source)
    .bind(source)
    .bind(status)
    .bind(status)
    .bind(skipped)
    .bind(skipped)
    .bind(shuffle)
    .bind(shuffle)
    .bind(offline)
    .bind(offline)
    .bind(start_inclusive)
    .bind(start_inclusive)
    .bind(end_exclusive)
    .bind(end_exclusive)
    .bind(limit.clamp(1, 100))
    .bind(offset.max(0))
    .fetch_all(pool)
    .await
    .map(|rows| {
        rows.into_iter()
            .map(
                |(
                    stream_id,
                    ended_at,
                    title,
                    artist,
                    ms_played,
                    platform,
                    skipped,
                    shuffle,
                    offline,
                    source,
                    status,
                    reconciliation,
                    image_url,
                )| HistoryEntry {
                    stream_id,
                    ended_at,
                    title,
                    artist,
                    ms_played,
                    platform,
                    skipped,
                    shuffle,
                    offline,
                    source,
                    status,
                    reconciliation,
                    image_url,
                },
            )
            .collect()
    })
    .map_err(|error| error.to_string())
}

pub async fn ensure_library_index(pool: &SqlitePool) -> Result<(), String> {
    sqlx::query("CREATE INDEX IF NOT EXISTS streams_profile_confirmed_media_idx ON streams(profile_id,media_id,ms_played) WHERE status='CONFIRMED'")
        .execute(pool)
        .await
        .map_err(|error| error.to_string())?;
    sqlx::query("CREATE INDEX IF NOT EXISTS streams_profile_estimated_media_idx ON streams(profile_id,media_id,ms_played) WHERE status='ESTIMATED'")
        .execute(pool)
        .await
        .map_err(|error| error.to_string())?;
    sqlx::query("INSERT OR IGNORE INTO schema_migrations(version) VALUES (6)")
        .execute(pool)
        .await
        .map_err(|error| error.to_string())?;
    Ok(())
}

pub async fn ensure_analytics_rollups(pool: &SqlitePool, profile_id: &str) -> Result<(), String> {
    ensure_library_index(pool).await?;
    let mut tx = pool.begin().await.map_err(|error| error.to_string())?;
    let claimed = sqlx::query(
        "INSERT OR IGNORE INTO analytics_rollup_state(profile_id,built_at) VALUES(?,'')",
    )
    .bind(profile_id)
    .execute(&mut *tx)
    .await
    .map_err(|error| error.to_string())?
    .rows_affected();
    if claimed == 0 {
        tx.rollback().await.map_err(|error| error.to_string())?;
        return Ok(());
    }
    refresh_analytics_rollups_tx(&mut tx, profile_id).await?;
    tx.commit().await.map_err(|error| error.to_string())
}

async fn refresh_analytics_rollups_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    profile_id: &str,
) -> Result<(), String> {
    sqlx::query("DELETE FROM analytics_month_media WHERE profile_id=?")
        .bind(profile_id)
        .execute(&mut **tx)
        .await
        .map_err(|error| error.to_string())?;
    sqlx::query("DELETE FROM analytics_month_patterns WHERE profile_id=?")
        .bind(profile_id)
        .execute(&mut **tx)
        .await
        .map_err(|error| error.to_string())?;
    sqlx::query("DELETE FROM profile_media_stats WHERE profile_id=?")
        .bind(profile_id)
        .execute(&mut **tx)
        .await
        .map_err(|error| error.to_string())?;
    sqlx::query("DELETE FROM analytics_day_totals WHERE profile_id=?")
        .bind(profile_id)
        .execute(&mut **tx)
        .await
        .map_err(|error| error.to_string())?;
    sqlx::query("INSERT INTO analytics_month_media(profile_id,month,media_id,plays,listening_ms) SELECT s.profile_id,substr(s.ended_at,1,7),s.media_id,COUNT(*),COALESCE(SUM(s.ms_played),0) FROM streams s JOIN media_items m ON m.id=s.media_id WHERE s.profile_id=? AND s.status IN ('CONFIRMED','ESTIMATED') AND m.media_type='MUSIC' GROUP BY s.profile_id,substr(s.ended_at,1,7),s.media_id")
        .bind(profile_id)
        .execute(&mut **tx)
        .await
        .map_err(|error| error.to_string())?;
    sqlx::query("INSERT INTO analytics_month_patterns(profile_id,month,weekday,hour,platform,plays,listening_ms,skipped) SELECT s.profile_id,substr(s.ended_at,1,7),strftime('%w',s.ended_at),strftime('%H',s.ended_at),COALESCE(s.platform,'Unknown'),COUNT(*),COALESCE(SUM(s.ms_played),0),SUM(CASE WHEN s.skipped=1 THEN 1 ELSE 0 END) FROM streams s JOIN media_items m ON m.id=s.media_id WHERE s.profile_id=? AND s.status IN ('CONFIRMED','ESTIMATED') AND m.media_type='MUSIC' GROUP BY s.profile_id,substr(s.ended_at,1,7),strftime('%w',s.ended_at),strftime('%H',s.ended_at),COALESCE(s.platform,'Unknown')")
        .bind(profile_id)
        .execute(&mut **tx)
        .await
        .map_err(|error| error.to_string())?;
    sqlx::query("INSERT INTO profile_media_stats(profile_id,media_id,plays,listening_ms,valid_30s,skipped,first_played,last_played,listening_days) SELECT s.profile_id,s.media_id,COUNT(*),COALESCE(SUM(s.ms_played),0),SUM(CASE WHEN s.ms_played>=30000 THEN 1 ELSE 0 END),SUM(CASE WHEN s.skipped=1 THEN 1 ELSE 0 END),MIN(s.ended_at),MAX(s.ended_at),COUNT(DISTINCT substr(s.ended_at,1,10)) FROM streams s JOIN media_items m ON m.id=s.media_id WHERE s.profile_id=? AND s.status IN ('CONFIRMED','ESTIMATED') AND m.media_type='MUSIC' GROUP BY s.profile_id,s.media_id")
        .bind(profile_id)
        .execute(&mut **tx)
        .await
        .map_err(|error| error.to_string())?;
    sqlx::query("INSERT INTO analytics_day_totals(profile_id,day,plays,listening_ms) SELECT s.profile_id,substr(s.ended_at,1,10),COUNT(*),COALESCE(SUM(s.ms_played),0) FROM streams s JOIN media_items m ON m.id=s.media_id WHERE s.profile_id=? AND s.status IN ('CONFIRMED','ESTIMATED') AND m.media_type='MUSIC' GROUP BY s.profile_id,substr(s.ended_at,1,10)")
        .bind(profile_id)
        .execute(&mut **tx)
        .await
        .map_err(|error| error.to_string())?;
    sqlx::query("INSERT INTO analytics_rollup_state(profile_id,built_at) VALUES(?,CURRENT_TIMESTAMP) ON CONFLICT(profile_id) DO UPDATE SET built_at=CURRENT_TIMESTAMP")
        .bind(profile_id)
        .execute(&mut **tx)
        .await
        .map_err(|error| error.to_string())?;
    Ok(())
}

pub async fn search_library(
    pool: &SqlitePool,
    profile_id: &str,
    kind: &str,
    search: &str,
    order_by: &str,
    limit: i64,
    offset: i64,
) -> Result<Vec<LibraryItem>, String> {
    let sort = match order_by {
        "title" => "title COLLATE NOCASE ASC, id ASC",
        "plays" => "plays DESC, title COLLATE NOCASE ASC, id ASC",
        "listening" => "listening_ms DESC, title COLLATE NOCASE ASC, id ASC",
        _ => return Err("Unsupported library sort order".to_owned()),
    };
    if kind == "tracks" {
        ensure_library_index(pool).await?;
        let sql = if search.is_empty() {
            format!(
                "WITH media_totals AS MATERIALIZED (SELECT s.media_id,COUNT(*) AS plays,COALESCE(SUM(s.ms_played),0) AS listening_ms FROM streams s WHERE s.profile_id=? AND s.status='CONFIRMED' GROUP BY s.media_id) SELECT m.id AS id,m.title AS title,media_totals.plays AS plays,media_totals.listening_ms AS listening_ms FROM media_totals JOIN media_items m ON m.id=media_totals.media_id WHERE m.media_type='MUSIC' ORDER BY {sort} LIMIT ? OFFSET ?"
            )
        } else {
            format!(
                "WITH matched_media AS MATERIALIZED (SELECT id,title FROM media_items WHERE media_type='MUSIC' AND title LIKE ?) SELECT m.id AS id,m.title AS title,COUNT(s.id) AS plays,COALESCE(SUM(s.ms_played),0) AS listening_ms FROM matched_media m CROSS JOIN streams s WHERE s.profile_id=? AND s.status='CONFIRMED' AND s.media_id=m.id GROUP BY m.id,m.title ORDER BY {sort} LIMIT ? OFFSET ?"
            )
        };
        let rows = if search.is_empty() {
            sqlx::query_as::<_, (i64, String, i64, i64)>(&sql)
                .bind(profile_id)
                .bind(limit.clamp(1, 100))
                .bind(offset.max(0))
                .fetch_all(pool)
                .await
        } else {
            sqlx::query_as::<_, (i64, String, i64, i64)>(&sql)
                .bind(format!("%{search}%"))
                .bind(profile_id)
                .bind(limit.clamp(1, 100))
                .bind(offset.max(0))
                .fetch_all(pool)
                .await
        };
        return rows
            .map(|rows| {
                rows.into_iter()
                    .map(|(media_id, title, plays, listening_ms)| LibraryItem {
                        media_id,
                        title,
                        plays,
                        listening_ms,
                    })
                    .collect()
            })
            .map_err(|error| error.to_string());
    }
    let source = match kind {
        "artists" => {
            "SELECT a.id id,a.name title,COUNT(s.id) plays,COALESCE(SUM(s.ms_played),0) listening_ms FROM artists a JOIN media_artists ma ON ma.artist_id=a.id JOIN media_items m ON m.id=ma.media_id JOIN streams s ON s.media_id=m.id WHERE m.media_type='MUSIC' AND s.profile_id=? AND s.status='CONFIRMED' AND a.name LIKE ? GROUP BY a.id,a.name"
        }
        "albums" => {
            "SELECT a.id id,a.name title,COUNT(s.id) plays,COALESCE(SUM(s.ms_played),0) listening_ms FROM albums a JOIN media_items m ON m.album_id=a.id JOIN streams s ON s.media_id=m.id WHERE m.media_type='MUSIC' AND s.profile_id=? AND s.status='CONFIRMED' AND a.name LIKE ? GROUP BY a.id,a.name"
        }
        _ => return Err("Unsupported library category".to_owned()),
    };
    let sql = format!(
        "SELECT id,title,plays,listening_ms FROM ({source}) ORDER BY {sort} LIMIT ? OFFSET ?"
    );
    sqlx::query_as::<_, (i64, String, i64, i64)>(&sql)
        .bind(profile_id)
        .bind(format!("%{search}%"))
        .bind(limit.clamp(1, 100))
        .bind(offset.max(0))
        .fetch_all(pool)
        .await
        .map(|rows| {
            rows.into_iter()
                .map(|(media_id, title, plays, listening_ms)| LibraryItem {
                    media_id,
                    title,
                    plays,
                    listening_ms,
                })
                .collect()
        })
        .map_err(|error| error.to_string())
}

pub async fn catalog_page(
    pool: &SqlitePool,
    profile_id: &str,
    kind: &str,
    search: &str,
    order_by: &str,
    start_inclusive: Option<&str>,
    end_exclusive: Option<&str>,
    limit: i64,
    offset: i64,
) -> Result<Vec<CatalogItem>, String> {
    let sort = match order_by {
        "title" => "title COLLATE NOCASE ASC,1 ASC",
        "plays" => "plays DESC,title COLLATE NOCASE ASC,1 ASC",
        "listening" => "listening_ms DESC,title COLLATE NOCASE ASC,1 ASC",
        "first" => "first_played ASC,title COLLATE NOCASE ASC,1 ASC",
        "last" => "last_played DESC,title COLLATE NOCASE ASC,1 ASC",
        _ => return Err("Unsupported library sort order".into()),
    };
    if !matches!(kind, "tracks" | "artists" | "albums") {
        return Err("Unsupported library category".into());
    }
    let bounded = start_inclusive.is_some() || end_exclusive.is_some();
    let like = format!("%{search}%");
    let rows = if !bounded {
        ensure_analytics_rollups(pool, profile_id).await?;
        let sql = match kind {
            "tracks" => format!(
                "SELECT m.id,m.title,stats.plays,stats.listening_ms,al.name,(SELECT group_concat(a.name, ', ') FROM media_artists ma JOIN artists a ON a.id=ma.artist_id WHERE ma.media_id=m.id ORDER BY ma.credit_order),stats.listening_ms/NULLIF(stats.plays,0),stats.skipped*100/NULLIF(stats.plays,0),stats.first_played,stats.last_played,stats.listening_days,m.spotify_uri,NULL,al.image_path FROM profile_media_stats stats JOIN media_items m ON m.id=stats.media_id LEFT JOIN albums al ON al.id=m.album_id WHERE stats.profile_id=? AND m.media_type='MUSIC' AND m.title LIKE ? ORDER BY {sort} LIMIT ? OFFSET ?"
            ),
            "artists" => format!(
                "SELECT a.id,a.name AS title,SUM(stats.plays) AS plays,SUM(stats.listening_ms) AS listening_ms,NULL,NULL,SUM(stats.listening_ms)/NULLIF(SUM(stats.plays),0),SUM(stats.skipped)*100/NULLIF(SUM(stats.plays),0),MIN(stats.first_played) AS first_played,MAX(stats.last_played) AS last_played,(SELECT COUNT(DISTINCT substr(s.ended_at,1,10)) FROM streams s JOIN media_artists x ON x.media_id=s.media_id WHERE s.profile_id=stats.profile_id AND s.status='CONFIRMED' AND x.artist_id=a.id),NULL,NULL,a.image_path FROM profile_media_stats stats JOIN media_artists ma ON ma.media_id=stats.media_id JOIN artists a ON a.id=ma.artist_id WHERE stats.profile_id=? AND a.name LIKE ? GROUP BY a.id,a.name ORDER BY {sort} LIMIT ? OFFSET ?"
            ),
            _ => format!(
                "SELECT a.id,a.name AS title,SUM(stats.plays) AS plays,SUM(stats.listening_ms) AS listening_ms,NULL,NULL,SUM(stats.listening_ms)/NULLIF(SUM(stats.plays),0),SUM(stats.skipped)*100/NULLIF(SUM(stats.plays),0),MIN(stats.first_played) AS first_played,MAX(stats.last_played) AS last_played,(SELECT COUNT(DISTINCT substr(s.ended_at,1,10)) FROM streams s JOIN media_items m2 ON m2.id=s.media_id WHERE s.profile_id=stats.profile_id AND s.status='CONFIRMED' AND m2.album_id=a.id),NULL,a.album_type,a.image_path FROM profile_media_stats stats JOIN media_items m ON m.id=stats.media_id JOIN albums a ON a.id=m.album_id WHERE stats.profile_id=? AND a.name LIKE ? GROUP BY a.id,a.name ORDER BY {sort} LIMIT ? OFFSET ?"
            ),
        };
        sqlx::query_as::<
            _,
            (
                i64,
                String,
                i64,
                i64,
                Option<String>,
                Option<String>,
                Option<i64>,
                Option<i64>,
                Option<String>,
                Option<String>,
                Option<i64>,
                Option<String>,
                Option<String>,
                Option<String>,
            ),
        >(&sql)
        .bind(profile_id)
        .bind(&like)
        .bind(limit.clamp(1, 100))
        .bind(offset.max(0))
        .fetch_all(pool)
        .await
        .map_err(|error| error.to_string())?
    } else {
        let entity = match kind {
            "tracks" => "m.id,m.title",
            "artists" => "a.id,a.name",
            _ => "al.id,al.name",
        };
        let joins = match kind {
            "tracks" => {
                "JOIN media_items m ON m.id=s.media_id LEFT JOIN albums al ON al.id=m.album_id LEFT JOIN media_artists ma ON ma.media_id=m.id AND ma.is_primary=1 LEFT JOIN artists a ON a.id=ma.artist_id"
            }
            "artists" => {
                "JOIN media_items m ON m.id=s.media_id JOIN media_artists ma ON ma.media_id=m.id JOIN artists a ON a.id=ma.artist_id"
            }
            _ => "JOIN media_items m ON m.id=s.media_id JOIN albums al ON al.id=m.album_id",
        };
        let search_expression = match kind {
            "tracks" => {
                "m.title LIKE ? OR COALESCE(a.name,'') LIKE ? OR COALESCE(al.name,'') LIKE ?"
            }
            "artists" => "a.name LIKE ?",
            _ => "al.name LIKE ?",
        };
        let extra = if kind == "tracks" {
            "MAX(al.name) AS album,(SELECT group_concat(ar.name, ', ') FROM media_artists x JOIN artists ar ON ar.id=x.artist_id WHERE x.media_id=m.id ORDER BY x.credit_order) AS artist,CAST(AVG(s.ms_played) AS INTEGER) AS average_ms,SUM(CASE WHEN s.skipped=1 THEN 1 ELSE 0 END)*100/NULLIF(COUNT(*),0) AS skip_rate_percent,MIN(s.ended_at) AS first_played,MAX(s.ended_at) AS last_played,COUNT(DISTINCT substr(s.ended_at,1,10)) AS listening_days,MAX(m.spotify_uri) AS spotify_uri"
        } else {
            "NULL AS album,NULL AS artist,CAST(AVG(s.ms_played) AS INTEGER) AS average_ms,SUM(CASE WHEN s.skipped=1 THEN 1 ELSE 0 END)*100/NULLIF(COUNT(*),0) AS skip_rate_percent,MIN(s.ended_at) AS first_played,MAX(s.ended_at) AS last_played,COUNT(DISTINCT substr(s.ended_at,1,10)) AS listening_days,NULL AS spotify_uri"
        };
        let extra = format!(
            "{extra},{} AS album_type,{} AS image_url",
            if kind == "albums" {
                "MAX(al.album_type)"
            } else {
                "NULL"
            },
            if kind == "artists" {
                "MAX(a.image_path)"
            } else {
                "MAX(al.image_path)"
            }
        );
        let sql = format!(
            "SELECT {entity},COUNT(*) AS plays,SUM(s.ms_played) AS listening_ms,{extra} FROM streams s {joins} WHERE s.profile_id=? AND s.status='CONFIRMED' AND m.media_type='MUSIC' AND ({search_expression}) AND (? IS NULL OR s.ended_at>=?) AND (? IS NULL OR s.ended_at<?) GROUP BY {entity} ORDER BY {sort} LIMIT ? OFFSET ?"
        );
        let mut query = sqlx::query_as::<
            _,
            (
                i64,
                String,
                i64,
                i64,
                Option<String>,
                Option<String>,
                Option<i64>,
                Option<i64>,
                Option<String>,
                Option<String>,
                Option<i64>,
                Option<String>,
                Option<String>,
                Option<String>,
            ),
        >(&sql)
        .bind(profile_id);
        match kind {
            "tracks" => {
                query = query.bind(&like).bind(&like).bind(&like);
            }
            _ => {
                query = query.bind(&like);
            }
        }
        query
            .bind(start_inclusive)
            .bind(start_inclusive)
            .bind(end_exclusive)
            .bind(end_exclusive)
            .bind(limit.clamp(1, 100))
            .bind(offset.max(0))
            .fetch_all(pool)
            .await
            .map_err(|error| error.to_string())?
    };
    Ok(rows
        .into_iter()
        .map(
            |(
                media_id,
                title,
                plays,
                listening_ms,
                album,
                artist,
                average_ms,
                skip_rate_percent,
                first_played,
                last_played,
                listening_days,
                spotify_uri,
                album_type,
                image_url,
            )| CatalogItem {
                media_id,
                title,
                plays,
                listening_ms,
                album,
                artist,
                average_ms,
                skip_rate_percent,
                first_played,
                last_played,
                listening_days,
                spotify_uri,
                album_type,
                image_url,
            },
        )
        .collect())
}

pub async fn period_totals(
    pool: &SqlitePool,
    profile_id: &str,
    start_inclusive: &str,
    end_exclusive: &str,
    granularity: &str,
) -> Result<Vec<PeriodTotal>, String> {
    let format = match granularity {
        "day" => "%Y-%m-%d",
        "month" => "%Y-%m",
        "year" => "%Y",
        _ => return Err("Unsupported period granularity".to_owned()),
    };
    let sql = format!(
        "SELECT strftime('{format}',s.ended_at),COUNT(*),SUM(s.ms_played) FROM streams s JOIN media_items m ON m.id=s.media_id WHERE s.profile_id=? AND s.status='CONFIRMED' AND m.media_type='MUSIC' AND s.ended_at>=? AND s.ended_at<? GROUP BY 1 ORDER BY 1"
    );
    sqlx::query_as::<_, (String, i64, i64)>(&sql)
        .bind(profile_id)
        .bind(start_inclusive)
        .bind(end_exclusive)
        .fetch_all(pool)
        .await
        .map(|rows| {
            rows.into_iter()
                .map(|(period, plays, listening_ms)| PeriodTotal {
                    period,
                    plays,
                    listening_ms,
                })
                .collect()
        })
        .map_err(|e| e.to_string())
}

pub async fn with_images(pool: &SqlitePool, mut rows: Vec<RankedMedia>, query: &str) -> Result<Vec<RankedMedia>, String> {
    for row in &mut rows {
        row.image_url = sqlx::query_scalar::<_, Option<String>>(query).bind(row.media_id).fetch_optional(pool).await.map_err(|e| e.to_string())?.flatten().filter(|url| !url.is_empty());
    }
    Ok(rows)
}

pub async fn top_artists(
    pool: &SqlitePool,
    profile_id: &str,
    start: &str,
    end: &str,
    limit: i64,
) -> Result<Vec<RankedMedia>, String> {
    if start <= "1900-01-01" && end >= "9999-01-01" {
        ensure_analytics_rollups(pool, profile_id).await?;
        return sqlx::query_as::<_, (i64, String, i64, i64)>("SELECT a.id,a.name,SUM(stats.plays),SUM(stats.listening_ms) FROM profile_media_stats stats JOIN media_artists ma ON ma.media_id=stats.media_id JOIN artists a ON a.id=ma.artist_id WHERE stats.profile_id=? GROUP BY a.id,a.name ORDER BY SUM(stats.listening_ms) DESC,SUM(stats.plays) DESC,a.name COLLATE NOCASE,a.id LIMIT ?")
            .bind(profile_id)
            .bind(limit.max(0))
            .fetch_all(pool)
            .await
            .map(|rows| rows.into_iter().map(|(media_id,title,plays,listening_ms)| RankedMedia{media_id,title,plays,listening_ms,image_url:None}).collect())
            .map_err(|error| error.to_string());
    }
    sqlx::query_as::<_, (i64,String,i64,i64)>("SELECT a.id,a.name,COUNT(*),SUM(s.ms_played) FROM streams s JOIN media_items m ON m.id=s.media_id JOIN media_artists ma ON ma.media_id=m.id JOIN artists a ON a.id=ma.artist_id WHERE s.profile_id=? AND s.status IN ('CONFIRMED','ESTIMATED') AND m.media_type='MUSIC' AND s.ended_at>=? AND s.ended_at<? GROUP BY a.id,a.name ORDER BY SUM(s.ms_played) DESC,COUNT(*) DESC,a.name COLLATE NOCASE,a.id LIMIT ?")
        .bind(profile_id).bind(start).bind(end).bind(limit.max(0)).fetch_all(pool).await.map(|rows| rows.into_iter().map(|(media_id,title,plays,listening_ms)| RankedMedia{media_id,title,plays,listening_ms,image_url:None}).collect()).map_err(|e|e.to_string())
}

pub async fn top_albums(
    pool: &SqlitePool,
    profile_id: &str,
    start: &str,
    end: &str,
    limit: i64,
) -> Result<Vec<RankedMedia>, String> {
    if start <= "1900-01-01" && end >= "9999-01-01" {
        ensure_analytics_rollups(pool, profile_id).await?;
        return sqlx::query_as::<_, (i64, String, i64, i64)>("SELECT a.id,a.name,SUM(stats.plays),SUM(stats.listening_ms) FROM profile_media_stats stats JOIN media_items m ON m.id=stats.media_id JOIN albums a ON a.id=m.album_id WHERE stats.profile_id=? GROUP BY a.id,a.name ORDER BY SUM(stats.listening_ms) DESC,SUM(stats.plays) DESC,a.name COLLATE NOCASE,a.id LIMIT ?")
            .bind(profile_id)
            .bind(limit.max(0))
            .fetch_all(pool)
            .await
            .map(|rows| rows.into_iter().map(|(media_id,title,plays,listening_ms)| RankedMedia{media_id,title,plays,listening_ms,image_url:None}).collect())
            .map_err(|error| error.to_string());
    }
    sqlx::query_as::<_, (i64,String,i64,i64)>("SELECT a.id,a.name,COUNT(*),SUM(s.ms_played) FROM streams s JOIN media_items m ON m.id=s.media_id JOIN albums a ON a.id=m.album_id WHERE s.profile_id=? AND s.status IN ('CONFIRMED','ESTIMATED') AND m.media_type='MUSIC' AND s.ended_at>=? AND s.ended_at<? GROUP BY a.id,a.name ORDER BY SUM(s.ms_played) DESC,COUNT(*) DESC,a.name COLLATE NOCASE,a.id LIMIT ?")
        .bind(profile_id).bind(start).bind(end).bind(limit.max(0)).fetch_all(pool).await.map(|rows| rows.into_iter().map(|(media_id,title,plays,listening_ms)| RankedMedia{media_id,title,plays,listening_ms,image_url:None}).collect()).map_err(|e|e.to_string())
}

pub async fn top_tracks(
    pool: &SqlitePool,
    profile_id: &str,
    start_inclusive: &str,
    end_exclusive: &str,
    limit: i64,
) -> Result<Vec<RankedMedia>, String> {
    sqlx::query_as::<_, (i64, String, i64, i64)>(
        "SELECT m.id,m.title,COUNT(*),SUM(s.ms_played) FROM streams s JOIN media_items m ON m.id=s.media_id WHERE s.profile_id=? AND s.status IN ('CONFIRMED','ESTIMATED') AND m.media_type='MUSIC' AND s.ended_at>=? AND s.ended_at<? GROUP BY m.id,m.title ORDER BY SUM(s.ms_played) DESC,COUNT(*) DESC,m.title COLLATE NOCASE,m.id LIMIT ?",
    )
    .bind(profile_id)
    .bind(start_inclusive)
    .bind(end_exclusive)
    .bind(limit.max(0))
    .fetch_all(pool)
    .await
    .map(|rows| rows.into_iter().map(|(media_id,title,plays,listening_ms)| RankedMedia { media_id,title,plays,listening_ms,image_url:None }).collect())
    .map_err(|e| e.to_string())
}

pub async fn listening_statistics(
    pool: &SqlitePool,
    profile_id: &str,
    minimum_valid_ms: i64,
) -> Result<ListeningStatistics, String> {
    if minimum_valid_ms == 30_000 {
        ensure_analytics_rollups(pool, profile_id).await?;
        let row = sqlx::query_as::<_, (i64, i64, i64, i64, i64, i64)>(
            "WITH profile_media AS MATERIALIZED (SELECT media_id FROM profile_media_stats WHERE profile_id=? UNION SELECT s.media_id FROM streams s JOIN media_items m ON m.id=s.media_id WHERE s.profile_id=? AND s.status='ESTIMATED' AND m.media_type='MUSIC'), totals AS (SELECT COALESCE(SUM(listening_ms),0) AS total_ms,COALESCE(SUM(plays),0) AS total_records,COALESCE(SUM(valid_30s),0) AS valid_streams FROM profile_media_stats WHERE profile_id=?), unique_media AS (SELECT COUNT(DISTINCT pm.media_id) AS unique_tracks,COUNT(DISTINCT ma.artist_id) AS unique_artists,COUNT(DISTINCT m.album_id) AS unique_albums FROM profile_media pm JOIN media_items m ON m.id=pm.media_id LEFT JOIN media_artists ma ON ma.media_id=pm.media_id) SELECT totals.total_ms,totals.total_records,totals.valid_streams,unique_media.unique_tracks,unique_media.unique_artists,unique_media.unique_albums FROM totals CROSS JOIN unique_media",
        )
        .bind(profile_id)
        .bind(profile_id)
        .bind(profile_id)
        .bind(minimum_valid_ms)
        .bind(profile_id)
        .fetch_one(pool)
        .await
        .map_err(|error| error.to_string())?;
        return Ok(ListeningStatistics {
            total_ms: row.0,
            total_records: row.1,
            valid_streams: row.2,
            unique_tracks: row.3,
            unique_artists: row.4,
            unique_albums: row.5,
        });
    }
    let row = sqlx::query_as::<_, (i64, i64, i64, i64, i64, i64)>(
        "WITH profile_streams AS MATERIALIZED (SELECT s.id,s.media_id,s.ms_played,s.status,m.album_id FROM streams s JOIN media_items m ON m.id=s.media_id WHERE s.profile_id=? AND s.status IN ('CONFIRMED','ESTIMATED') AND m.media_type='MUSIC'), stream_totals AS (SELECT COALESCE(SUM(CASE WHEN status='CONFIRMED' THEN ms_played ELSE 0 END),0) AS total_ms,COUNT(*) AS total_records,COALESCE(SUM(CASE WHEN ms_played>=? THEN 1 ELSE 0 END),0) AS valid_streams,COUNT(DISTINCT media_id) AS unique_tracks FROM profile_streams), artist_totals AS (SELECT COUNT(DISTINCT ma.artist_id) AS unique_artists FROM profile_streams ps JOIN media_artists ma ON ma.media_id=ps.media_id), album_totals AS (SELECT COUNT(DISTINCT album_id) AS unique_albums FROM profile_streams WHERE album_id IS NOT NULL) SELECT total_ms,total_records,valid_streams,unique_tracks,unique_artists,unique_albums FROM stream_totals CROSS JOIN artist_totals CROSS JOIN album_totals",
    )
    .bind(profile_id)
    .bind(minimum_valid_ms.max(0))
    .fetch_one(pool)
    .await
    .map_err(|e| e.to_string())?;
    Ok(ListeningStatistics {
        total_ms: row.0,
        total_records: row.1,
        valid_streams: row.2,
        unique_tracks: row.3,
        unique_artists: row.4,
        unique_albums: row.5,
    })
}

pub async fn list_notifications(
    pool: &SqlitePool,
    profile_id: &str,
) -> Result<Vec<Notification>, String> {
    sqlx::query_as::<_, Notification>("SELECT id, profile_id, category, title, message, related_route, created_at, read_at FROM notifications WHERE profile_id = ? ORDER BY created_at DESC, id DESC LIMIT 100")
        .bind(profile_id)
        .fetch_all(pool)
        .await
        .map_err(|error| error.to_string())
}

pub async fn unread_notification_count(pool: &SqlitePool, profile_id: &str) -> Result<i64, String> {
    sqlx::query_scalar(
        "SELECT COUNT(*) FROM notifications WHERE profile_id = ? AND read_at IS NULL",
    )
    .bind(profile_id)
    .fetch_one(pool)
    .await
    .map_err(|error| error.to_string())
}

pub async fn create_notification(
    pool: &SqlitePool,
    profile_id: &str,
    category: &str,
    title: &str,
    message: &str,
    related_route: Option<&str>,
    event_key: Option<&str>,
) -> Result<(), String> {
    sqlx::query("INSERT INTO notifications(id, profile_id, category, title, message, related_route, event_key) VALUES (?, ?, ?, ?, ?, ?, ?) ON CONFLICT(profile_id, event_key) WHERE event_key IS NOT NULL DO UPDATE SET category=excluded.category, title=excluded.title, message=excluded.message, related_route=excluded.related_route, created_at=CURRENT_TIMESTAMP, read_at=NULL")
        .bind(uuid::Uuid::new_v4().to_string())
        .bind(profile_id)
        .bind(category)
        .bind(title)
        .bind(message)
        .bind(related_route)
        .bind(event_key)
        .execute(pool)
        .await
        .map_err(|error| error.to_string())?;
    sqlx::query("DELETE FROM notifications WHERE profile_id = ? AND id NOT IN (SELECT id FROM notifications WHERE profile_id = ? ORDER BY created_at DESC, id DESC LIMIT 100)")
        .bind(profile_id)
        .bind(profile_id)
        .execute(pool)
        .await
        .map_err(|error| error.to_string())?;
    Ok(())
}

pub async fn set_notification_read(
    pool: &SqlitePool,
    profile_id: &str,
    id: Option<&str>,
) -> Result<(), String> {
    let result = if let Some(id) = id {
        sqlx::query("UPDATE notifications SET read_at = COALESCE(read_at, CURRENT_TIMESTAMP) WHERE profile_id = ? AND id = ?")
            .bind(profile_id).bind(id).execute(pool).await
    } else {
        sqlx::query("UPDATE notifications SET read_at = COALESCE(read_at, CURRENT_TIMESTAMP) WHERE profile_id = ? AND read_at IS NULL")
            .bind(profile_id).execute(pool).await
    };
    result.map(|_| ()).map_err(|error| error.to_string())
}

pub async fn delete_notifications(
    pool: &SqlitePool,
    profile_id: &str,
    id: Option<&str>,
) -> Result<(), String> {
    let result = if let Some(id) = id {
        sqlx::query("DELETE FROM notifications WHERE profile_id = ? AND id = ?")
            .bind(profile_id)
            .bind(id)
            .execute(pool)
            .await
    } else {
        sqlx::query("DELETE FROM notifications WHERE profile_id = ?")
            .bind(profile_id)
            .execute(pool)
            .await
    };
    result.map(|_| ()).map_err(|error| error.to_string())
}

pub async fn migrate(pool: &SqlitePool) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::query("CREATE TABLE IF NOT EXISTS schema_migrations (version INTEGER PRIMARY KEY, applied_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP)")
        .execute(&mut *tx).await?;
    let current: Option<i64> =
        sqlx::query_scalar("SELECT version FROM schema_migrations ORDER BY version DESC LIMIT 1")
            .fetch_optional(&mut *tx)
            .await?;
    if current.unwrap_or(0) < 1 {
        sqlx::raw_sql(INITIAL_SCHEMA).execute(&mut *tx).await?;
        sqlx::query("INSERT INTO schema_migrations(version) VALUES (1)")
            .execute(&mut *tx)
            .await?;
    }
    let version = current.unwrap_or(0).max(1);
    if version < 2 {
        sqlx::query("CREATE TABLE app_settings (key TEXT PRIMARY KEY, value TEXT NOT NULL, updated_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP)")
            .execute(&mut *tx).await?;
        sqlx::query("INSERT INTO schema_migrations(version) VALUES (2)")
            .execute(&mut *tx)
            .await?;
    }
    if version < 3 {
        sqlx::query("CREATE TABLE live_sessions (profile_id TEXT PRIMARY KEY REFERENCES profiles(id) ON DELETE CASCADE, spotify_uri TEXT NOT NULL, title TEXT NOT NULL, progress_ms INTEGER NOT NULL, observed_at TEXT NOT NULL, state TEXT NOT NULL)")
            .execute(&mut *tx).await?;
        sqlx::query("INSERT INTO schema_migrations(version) VALUES (3)")
            .execute(&mut *tx)
            .await?;
    }
    if version < 4 {
        sqlx::query("CREATE TABLE stream_reconciliations (id INTEGER PRIMARY KEY, profile_id TEXT NOT NULL REFERENCES profiles(id) ON DELETE CASCADE, official_stream_id INTEGER NOT NULL REFERENCES streams(id) ON DELETE CASCADE, estimated_stream_id INTEGER REFERENCES streams(id) ON DELETE SET NULL, outcome TEXT NOT NULL CHECK(outcome IN ('MATCHED','POSSIBLE_MATCH','CONFLICT','UNMATCHED')), created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP, UNIQUE(official_stream_id))")
            .execute(&mut *tx)
            .await?;
        sqlx::query("CREATE INDEX idx_reconciliations_profile_outcome ON stream_reconciliations(profile_id,outcome,created_at)")
            .execute(&mut *tx)
            .await?;
        sqlx::query("INSERT INTO schema_migrations(version) VALUES (4)")
            .execute(&mut *tx)
            .await?;
    }
    if version < 5 {
        sqlx::query("ALTER TABLE live_sessions ADD COLUMN device_id TEXT NOT NULL DEFAULT ''")
            .execute(&mut *tx)
            .await?;
        sqlx::query("INSERT INTO schema_migrations(version) VALUES (5)")
            .execute(&mut *tx)
            .await?;
    }
    if version < 7 {
        sqlx::raw_sql("CREATE TABLE analytics_rollup_state (profile_id TEXT PRIMARY KEY REFERENCES profiles(id) ON DELETE CASCADE, built_at TEXT NOT NULL); CREATE TABLE analytics_month_media (profile_id TEXT NOT NULL REFERENCES profiles(id) ON DELETE CASCADE, month TEXT NOT NULL, media_id INTEGER NOT NULL REFERENCES media_items(id), plays INTEGER NOT NULL, listening_ms INTEGER NOT NULL, PRIMARY KEY(profile_id,month,media_id)); CREATE TABLE analytics_month_patterns (profile_id TEXT NOT NULL REFERENCES profiles(id) ON DELETE CASCADE, month TEXT NOT NULL, weekday TEXT NOT NULL, hour TEXT NOT NULL, platform TEXT NOT NULL, plays INTEGER NOT NULL, listening_ms INTEGER NOT NULL, skipped INTEGER NOT NULL, PRIMARY KEY(profile_id,month,weekday,hour,platform)); CREATE TABLE profile_media_stats (profile_id TEXT NOT NULL REFERENCES profiles(id) ON DELETE CASCADE, media_id INTEGER NOT NULL REFERENCES media_items(id), plays INTEGER NOT NULL, listening_ms INTEGER NOT NULL, valid_30s INTEGER NOT NULL, PRIMARY KEY(profile_id,media_id))")
            .execute(&mut *tx)
            .await?;
        sqlx::query("INSERT INTO schema_migrations(version) VALUES (7)")
            .execute(&mut *tx)
            .await?;
    }
    if version < 8 {
        sqlx::query("CREATE TABLE analytics_day_totals (profile_id TEXT NOT NULL REFERENCES profiles(id) ON DELETE CASCADE, day TEXT NOT NULL, plays INTEGER NOT NULL, listening_ms INTEGER NOT NULL, PRIMARY KEY(profile_id,day))")
            .execute(&mut *tx)
            .await?;
        sqlx::query("INSERT INTO schema_migrations(version) VALUES (8)")
            .execute(&mut *tx)
            .await?;
    }
    if version < 9 {
        sqlx::raw_sql("ALTER TABLE profile_media_stats ADD COLUMN skipped INTEGER NOT NULL DEFAULT 0; ALTER TABLE profile_media_stats ADD COLUMN first_played TEXT; ALTER TABLE profile_media_stats ADD COLUMN last_played TEXT; ALTER TABLE profile_media_stats ADD COLUMN listening_days INTEGER NOT NULL DEFAULT 0; DELETE FROM analytics_rollup_state")
            .execute(&mut *tx)
            .await?;
        sqlx::query("INSERT INTO schema_migrations(version) VALUES (9)")
            .execute(&mut *tx)
            .await?;
    }
    if version < 10 {
        sqlx::query("CREATE TABLE notifications (id TEXT PRIMARY KEY NOT NULL, profile_id TEXT NOT NULL REFERENCES profiles(id) ON DELETE CASCADE, category TEXT NOT NULL, title TEXT NOT NULL, message TEXT NOT NULL, related_route TEXT, event_key TEXT, created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP, read_at TEXT)")
            .execute(&mut *tx)
            .await?;
        sqlx::query("CREATE INDEX notifications_profile_created ON notifications(profile_id, created_at DESC)")
            .execute(&mut *tx)
            .await?;
        sqlx::query("CREATE UNIQUE INDEX notifications_profile_event ON notifications(profile_id, event_key) WHERE event_key IS NOT NULL")
            .execute(&mut *tx)
            .await?;
        sqlx::query("INSERT INTO schema_migrations(version) VALUES (10)")
            .execute(&mut *tx)
            .await?;
    }
    if version < 11 {
        sqlx::query("ALTER TABLE albums ADD COLUMN album_type TEXT")
            .execute(&mut *tx)
            .await?;
        sqlx::query("INSERT INTO schema_migrations(version) VALUES (11)")
            .execute(&mut *tx)
            .await?;
    }
    if version < 12 {
        sqlx::query("DELETE FROM analytics_rollup_state")
            .execute(&mut *tx)
            .await?;
        sqlx::query("INSERT INTO schema_migrations(version) VALUES (12)")
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, time::Instant};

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
    #[ignore = "set SPOTLIFETIME_BENCH_FILE to generated JSON and run explicitly"]
    async fn benchmark_generated_history_dataset() {
        let input_path = std::env::var("SPOTLIFETIME_BENCH_FILE")
            .expect("SPOTLIFETIME_BENCH_FILE must name generated history JSON");
        let expected = std::env::var("SPOTLIFETIME_BENCH_RECORDS")
            .unwrap_or_else(|_| "1000000".into())
            .parse::<i64>()
            .unwrap();
        let input = fs::read(input_path).unwrap();
        let database_path = std::env::var_os("SPOTLIFETIME_BENCH_DB").map(std::path::PathBuf::from);
        let directory = if database_path.is_none() {
            Some(tempfile::tempdir().unwrap())
        } else {
            None
        };
        let database_path = database_path
            .or_else(|| {
                directory
                    .as_ref()
                    .map(|dir| dir.path().join("benchmark.sqlite"))
            })
            .unwrap();
        let skip_import = std::env::var_os("SPOTLIFETIME_BENCH_SKIP_IMPORT").is_some();
        assert_eq!(database_path.exists(), skip_import);

        if std::env::var_os("SPOTLIFETIME_BENCH_PROFILE_PARSER").is_some() {
            let text = std::str::from_utf8(&input).unwrap();
            let started = Instant::now();
            let (_, parsed, errors) = crate::history::parse_history_report(text).unwrap();
            println!(
                "BENCH_PROFILE: parser_ms={} parsed={} errors={}",
                started.elapsed().as_millis(),
                parsed.len(),
                errors.len()
            );
            assert_eq!(parsed.len() as i64, expected);
            assert!(errors.is_empty());
        }

        println!("BENCH_STAGE: database startup");
        let startup_started = Instant::now();
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(
                sqlx::sqlite::SqliteConnectOptions::new()
                    .filename(&database_path)
                    .create_if_missing(true)
                    .foreign_keys(true)
                    .journal_mode(sqlx::sqlite::SqliteJournalMode::Wal),
            )
            .await
            .unwrap();
        migrate(&pool).await.unwrap();
        if !skip_import {
            create_profile(&pool, "benchmark", "Synthetic benchmark")
                .await
                .unwrap();
        }
        let database_startup_ms = startup_started.elapsed().as_millis() as u64;
        let index_started = Instant::now();
        ensure_library_index(&pool).await.unwrap();
        let library_index_ms = index_started.elapsed().as_millis() as u64;

        let import_ms = if skip_import {
            let streams: i64 =
                sqlx::query_scalar("SELECT COUNT(*) FROM streams WHERE profile_id='benchmark'")
                    .fetch_one(&pool)
                    .await
                    .unwrap();
            assert_eq!(streams, expected);
            None
        } else {
            println!("BENCH_STAGE: importing {expected} records");
            let import_started = Instant::now();
            let imported = import_history_cancellable(
                &pool,
                "benchmark",
                "generated-history.json",
                &input,
                || false,
            )
            .await
            .unwrap();
            let import_ms = import_started.elapsed().as_millis() as u64;
            assert_eq!(imported.total, expected);
            assert_eq!(imported.inserted, expected);
            assert_eq!(imported.errors, 0);
            println!("BENCH_STAGE: import complete in {import_ms} ms");
            Some(import_ms)
        };

        let analytics_rollup_started = Instant::now();
        ensure_analytics_rollups(&pool, "benchmark").await.unwrap();
        let analytics_rollup_ms = analytics_rollup_started.elapsed().as_millis() as u64;
        println!("BENCH_STAGE: running five aggregate, search, and page samples");
        let mut statistics_ms = Vec::new();
        let mut aggregate_ms = Vec::new();
        let mut search_ms = Vec::new();
        let mut page_ms = Vec::new();
        let mut deep_page_ms = Vec::new();
        let mut deep_page_offset = 0;
        for _ in 0..5 {
            let started = Instant::now();
            let statistics = listening_statistics(&pool, "benchmark", 30_000)
                .await
                .unwrap();
            statistics_ms.push(started.elapsed().as_millis() as u64);
            assert_eq!(statistics.total_records, expected);
            deep_page_offset = statistics.unique_tracks.saturating_sub(100).max(0);

            let started = Instant::now();
            let analytics = advanced_analytics(
                &pool,
                "benchmark",
                "2024-01-01T00:00:00Z",
                "2025-01-01T00:00:00Z",
            )
            .await
            .unwrap();
            aggregate_ms.push(started.elapsed().as_millis() as u64);
            assert_eq!(analytics.total_ms, statistics.total_ms);

            let started = Instant::now();
            let search =
                search_library(&pool, "benchmark", "tracks", "Track 00001", "plays", 50, 0)
                    .await
                    .unwrap();
            search_ms.push(started.elapsed().as_millis() as u64);
            assert!(!search.is_empty());

            let started = Instant::now();
            let page = search_library(
                &pool,
                "benchmark",
                "tracks",
                "",
                "listening",
                100,
                expected / 100,
            )
            .await
            .unwrap();
            page_ms.push(started.elapsed().as_millis() as u64);
            assert_eq!(page.len(), 100);

            let started = Instant::now();
            let deep_page = search_library(
                &pool,
                "benchmark",
                "tracks",
                "",
                "listening",
                100,
                deep_page_offset,
            )
            .await
            .unwrap();
            deep_page_ms.push(started.elapsed().as_millis() as u64);
            assert_eq!(deep_page.len(), 100);
        }

        println!(
            "PERF_JSON:{}",
            serde_json::json!({
                "records": expected,
                "databaseStartupMs": database_startup_ms,
                "libraryIndexMs": library_index_ms,
                "analyticsRollupMs": analytics_rollup_ms,
                "importMs": import_ms,
                "statisticsMs": statistics_ms,
                "aggregateMs": aggregate_ms,
                "searchMs": search_ms,
                "pageMs": page_ms,
                "pageOffset": expected / 100,
                "deepPageMs": deep_page_ms,
                "deepPageOffset": deep_page_offset,
                "databasePath": database_path.display().to_string(),
            })
        );
        pool.close().await;
    }

    #[tokio::test]
    async fn live_session_survives_reopen_and_can_be_cleared() {
        let pool = memory_db().await;
        migrate(&pool).await.unwrap();
        sqlx::query("INSERT INTO profiles(id,name) VALUES('p','Profile')")
            .execute(&pool)
            .await
            .unwrap();
        save_live_session(
            &pool,
            "p",
            "device-1",
            "spotify:track:one",
            "Track One",
            12_000,
            "2026-12-04T00:00:00Z",
            "PLAYING",
        )
        .await
        .unwrap();
        let session = get_live_session(&pool, "p").await.unwrap().unwrap();
        assert_eq!(session.spotify_uri, "spotify:track:one");
        assert_eq!(session.progress_ms, 12_000);
        assert_eq!(session.observed_at, "2026-12-04T00:00:00Z");
        assert_eq!(session.device_id, "device-1");
        clear_live_session(&pool, "p").await.unwrap();
        assert!(get_live_session(&pool, "p").await.unwrap().is_none());
    }

    #[tokio::test]
    async fn analytics_rollups_keep_confirmed_totals_and_live_estimates_separate() {
        let pool = memory_db().await;
        migrate(&pool).await.unwrap();
        create_profile(&pool, "p", "Profile").await.unwrap();
        let json = br#"[{"ts":"2024-01-02T03:04:05Z","ms_played":60000,"master_metadata_track_name":"Track A","master_metadata_album_artist_name":"Artist A","master_metadata_album_album_name":"Album A","spotify_track_uri":"spotify:track:abc","skipped":false},{"ts":"2022-12-31T12:00:00Z","ms_played":30000,"master_metadata_track_name":"Track B","master_metadata_album_artist_name":"Artist B","master_metadata_album_album_name":"Album B","spotify_track_uri":"spotify:track:old","skipped":false}]"#;
        let imported = import_history(&pool, "p", "history.json", json)
            .await
            .unwrap();
        assert_eq!(imported.inserted, 2);

        record_live_estimate(
            &pool,
            "p",
            "spotify:track:abc",
            "Track A",
            "2024-01-02T03:05:05Z",
            "2024-01-02T03:04:35Z",
            30_000,
        )
        .await
        .unwrap();

        let statistics = listening_statistics(&pool, "p", 30_000).await.unwrap();
        assert_eq!(
            (
                statistics.total_ms,
                statistics.total_records,
                statistics.valid_streams,
                statistics.unique_tracks,
                statistics.unique_artists,
            ),
            (120_000, 3, 3, 2, 2)
        );
        let analytics =
            advanced_analytics(&pool, "p", "2024-01-01T00:00:00Z", "2025-01-01T00:00:00Z")
                .await
                .unwrap();
        assert_eq!(analytics.total_ms, 90_000);
        assert_eq!(analytics.previous_period_ms, 30_000);
        let trend = analytics.track_rank_trends.first().unwrap();
        assert_eq!(trend.title, "Track A");
        assert_eq!(trend.current_rank, Some(1));
        assert!(analytics.track_rank_trends.iter().any(|trend| {
            trend.title == "Track B"
                && trend.current_rank.is_none()
                && trend.previous_rank == Some(1)
        }));
    }

    #[tokio::test]
    async fn profile_media_rollup_keeps_detail_metrics_profile_scoped() {
        let pool = memory_db().await;
        migrate(&pool).await.unwrap();
        create_profile(&pool, "p", "Profile").await.unwrap();
        create_profile(&pool, "other", "Other").await.unwrap();
        let history = br#"[{"ts":"2024-01-02T03:04:05Z","ms_played":60000,"master_metadata_track_name":"Track A","master_metadata_album_artist_name":"Artist A","master_metadata_album_album_name":"Album A","spotify_track_uri":"spotify:track:a","skipped":false},{"ts":"2024-01-04T03:04:05Z","ms_played":30000,"master_metadata_track_name":"Track A","master_metadata_album_artist_name":"Artist A","master_metadata_album_album_name":"Album A","spotify_track_uri":"spotify:track:a","skipped":true}]"#;
        import_history(&pool, "p", "detail.json", history)
            .await
            .unwrap();
        ensure_analytics_rollups(&pool, "p").await.unwrap();

        let metrics = sqlx::query_as::<_, (i64, i64, i64, Option<String>, Option<String>, i64)>(
            "SELECT stats.plays,stats.listening_ms,stats.skipped,stats.first_played,stats.last_played,stats.listening_days FROM profile_media_stats stats JOIN media_items m ON m.id=stats.media_id WHERE stats.profile_id=? AND m.title=?",
        )
        .bind("p")
        .bind("Track A")
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(
            metrics,
            (
                2,
                90_000,
                1,
                Some("2024-01-02T03:04:05Z".to_owned()),
                Some("2024-01-04T03:04:05Z".to_owned()),
                2
            )
        );
        let other_count: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM profile_media_stats WHERE profile_id='other'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(other_count, 0);
    }

    #[tokio::test]
    async fn app_settings_survive_reads_and_reject_unknown_keys() {
        let pool = memory_db().await;
        migrate(&pool).await.unwrap();
        let defaults = read_app_settings(&pool).await.unwrap();
        assert_eq!(defaults.theme, "dark");
        write_app_setting(&pool, "theme", "light").await.unwrap();
        write_app_setting(&pool, "language", "ko").await.unwrap();
        write_app_setting(&pool, "close-to-tray", "true")
            .await
            .unwrap();
        let appearance = r#"{"accent":"purple","scale":115,"reducedMotion":true,"density":"compact","albumCovers":false,"dashboard":["recent","activity"]}"#;
        write_app_setting(&pool, "appearance-options", appearance)
            .await
            .unwrap();
        write_app_setting(&pool, "last-integrity-check", "2026-12-05 12:00:00")
            .await
            .unwrap();
        let settings = read_app_settings(&pool).await.unwrap();
        assert_eq!(settings.theme, "light");
        assert_eq!(settings.language, "ko");
        assert!(settings.close_to_tray);
        assert!(!settings.onboarding_complete);
        write_app_setting(&pool, "onboarding-complete", "true")
            .await
            .unwrap();
        assert!(read_app_settings(&pool).await.unwrap().onboarding_complete);
        assert_eq!(settings.appearance_options, appearance);
        assert!(
            write_app_setting(&pool, "spotify-token", "secret")
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn integrity_check_reports_healthy_database() {
        let pool = memory_db().await;
        assert_eq!(integrity_check(&pool).await.unwrap(), "ok");
    }

    #[tokio::test]
    async fn profile_integrity_summary_separates_statuses_and_reports_data_quality() {
        let pool = memory_db().await;
        migrate(&pool).await.unwrap();
        sqlx::query("INSERT INTO profiles(id,name) VALUES('p','Profile'),('other','Other')")
            .execute(&pool)
            .await
            .unwrap();
        write_app_setting(&pool, "last-integrity-check", "2026-12-05 12:00:00")
            .await
            .unwrap();
        let known: i64 = sqlx::query_scalar("INSERT INTO media_items(identity_key,media_type,title) VALUES('known','MUSIC','Known') RETURNING id")
            .fetch_one(&pool).await.unwrap();
        let unknown: i64 = sqlx::query_scalar("INSERT INTO media_items(identity_key,media_type,title) VALUES('unknown','UNKNOWN','') RETURNING id")
            .fetch_one(&pool).await.unwrap();
        sqlx::query("INSERT INTO streams(profile_id,media_id,ended_at,ms_played,source,status,fingerprint) VALUES('p',?,'2025-01-01T00:00:00Z',60000,'SPOTIFY_EXTENDED_EXPORT','CONFIRMED','dup'),('p',?,'2025-01-02T00:00:00Z',30000,'LIVE_TRACKER','ESTIMATED','est'),('p',?,'2025-01-03T00:00:00Z',60000,'SPOTIFY_EXTENDED_EXPORT','RECONCILED','rec'),('p',?,'2025-01-04T00:00:00Z',0,'SPOTIFY_EXTENDED_EXPORT','CONFLICTED','conf'),('p',?,'2025-01-05T00:00:00Z',60000,'SPOTIFY_EXTENDED_EXPORT','CONFIRMED','dup')")
            .bind(known).bind(known).bind(known).bind(known).bind(unknown).execute(&pool).await.unwrap();
        let summary = profile_integrity_summary(&pool, "p").await.unwrap();
        assert_eq!(
            (
                summary.confirmed_records,
                summary.estimated_records,
                summary.reconciled_records,
                summary.conflicted_records
            ),
            (2, 1, 1, 1)
        );
        assert_eq!(summary.suspected_duplicate_records, 1);
        assert_eq!(summary.missing_title_records, 1);
        assert_eq!(summary.unknown_media_records, 1);
        assert_eq!(
            summary.first_listened.as_deref(),
            Some("2025-01-01T00:00:00Z")
        );
        assert_eq!(
            summary.last_listened.as_deref(),
            Some("2025-01-05T00:00:00Z")
        );
        assert!(summary.database_size_bytes > 0);
        assert_eq!(summary.integrity_result, "ok");
        assert_eq!(
            summary.last_integrity_check.as_deref(),
            Some("2026-12-05 12:00:00")
        );
        let preview = preview_profile_statistics_rebuild(&pool, "p")
            .await
            .unwrap();
        assert_eq!(
            (
                preview.stream_records,
                preview.confirmed_records,
                preview.estimated_records
            ),
            (5, 2, 1)
        );
        sqlx::query("DELETE FROM profile_media_stats WHERE profile_id='p'")
            .execute(&pool)
            .await
            .unwrap();
        rebuild_profile_statistics(&pool, "p").await.unwrap();
        let rebuilt: i64 =
            sqlx::query_scalar("SELECT SUM(plays) FROM profile_media_stats WHERE profile_id='p'")
                .fetch_one(&pool)
                .await
                .unwrap();
        let expected: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM streams s JOIN media_items m ON m.id=s.media_id WHERE s.profile_id='p' AND s.status IN ('CONFIRMED','ESTIMATED') AND m.media_type='MUSIC'")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(rebuilt, expected);
    }

    #[tokio::test]
    async fn reconciliation_review_is_profile_scoped_and_prioritizes_conflicts() {
        let pool = memory_db().await;
        migrate(&pool).await.unwrap();
        sqlx::query("INSERT INTO profiles(id,name) VALUES('p','Profile'),('other','Other')")
            .execute(&pool)
            .await
            .unwrap();
        let media: i64 = sqlx::query_scalar("INSERT INTO media_items(identity_key,media_type,title) VALUES('review','MUSIC','Review track') RETURNING id")
            .fetch_one(&pool).await.unwrap();
        let official: i64 = sqlx::query_scalar("INSERT INTO streams(profile_id,media_id,ended_at,ms_played,source,status,fingerprint) VALUES('p',?,'2025-01-01T00:00:00Z',60000,'SPOTIFY_EXTENDED_EXPORT','CONFIRMED','official') RETURNING id")
            .bind(media).fetch_one(&pool).await.unwrap();
        let other: i64 = sqlx::query_scalar("INSERT INTO streams(profile_id,media_id,ended_at,ms_played,source,status,fingerprint) VALUES('other',?,'2025-01-01T00:00:00Z',60000,'SPOTIFY_EXTENDED_EXPORT','CONFIRMED','other') RETURNING id")
            .bind(media).fetch_one(&pool).await.unwrap();
        let matched: i64 = sqlx::query_scalar("INSERT INTO streams(profile_id,media_id,ended_at,ms_played,source,status,fingerprint) VALUES('p',?,'2025-01-02T00:00:00Z',60000,'SPOTIFY_EXTENDED_EXPORT','CONFIRMED','matched') RETURNING id")
            .bind(media).fetch_one(&pool).await.unwrap();
        sqlx::query("INSERT INTO stream_reconciliations(profile_id,official_stream_id,outcome) VALUES('p',?,'UNMATCHED'),('p',?,'MATCHED'),('other',?,'CONFLICT')")
            .bind(official).bind(matched).bind(other).execute(&pool).await.unwrap();
        let rows = reconciliation_review(&pool, "p").await.unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].outcome, "UNMATCHED");
        assert_eq!(rows[1].outcome, "MATCHED");
        assert_eq!(rows[0].official_title, "Review track");
    }

    #[tokio::test]
    async fn reconciliation_preview_is_profile_scoped_and_confirmation_updates_atomically() {
        let pool = memory_db().await;
        migrate(&pool).await.unwrap();
        sqlx::query("INSERT INTO profiles(id,name) VALUES('p','Profile'),('other','Other')")
            .execute(&pool)
            .await
            .unwrap();
        let media: i64 = sqlx::query_scalar("INSERT INTO media_items(identity_key,media_type,title) VALUES('preview','MUSIC','Preview track') RETURNING id").fetch_one(&pool).await.unwrap();
        let official: i64 = sqlx::query_scalar("INSERT INTO streams(profile_id,media_id,ended_at,ms_played,source,status,fingerprint) VALUES('p',?,'2025-01-01T00:00:00Z',60000,'SPOTIFY_EXTENDED_EXPORT','CONFIRMED','o') RETURNING id").bind(media).fetch_one(&pool).await.unwrap();
        let estimated: i64 = sqlx::query_scalar("INSERT INTO streams(profile_id,media_id,ended_at,ms_played,source,status,fingerprint) VALUES('p',?,'2025-01-01T00:00:05Z',58000,'LIVE_TRACKER','ESTIMATED','e') RETURNING id").bind(media).fetch_one(&pool).await.unwrap();
        sqlx::query("INSERT INTO stream_reconciliations(profile_id,official_stream_id,estimated_stream_id,outcome) VALUES('p',?,?,'POSSIBLE_MATCH')").bind(official).bind(estimated).execute(&pool).await.unwrap();
        let preview = preview_reconciliation(&pool, "p", official, estimated)
            .await
            .unwrap();
        assert_eq!(
            (
                preview.estimated_before,
                preview.estimated_after,
                preview.reconciled_after
            ),
            (1, 0, 1)
        );
        assert!(
            preview_reconciliation(&pool, "other", official, estimated)
                .await
                .is_err()
        );
        confirm_reconciliation(&pool, preview).await.unwrap();
        let status: String = sqlx::query_scalar("SELECT status FROM streams WHERE id=?")
            .bind(estimated)
            .fetch_one(&pool)
            .await
            .unwrap();
        let outcome: String = sqlx::query_scalar(
            "SELECT outcome FROM stream_reconciliations WHERE official_stream_id=?",
        )
        .bind(official)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(
            (status.as_str(), outcome.as_str()),
            ("RECONCILED", "MATCHED")
        );

        let conflict_official: i64 = sqlx::query_scalar("INSERT INTO streams(profile_id,media_id,ended_at,ms_played,source,status,fingerprint) VALUES('p',?,'2025-02-01T00:00:00Z',60000,'SPOTIFY_EXTENDED_EXPORT','CONFIRMED','official-conflict') RETURNING id").bind(media).fetch_one(&pool).await.unwrap();
        let conflict_estimated: i64 = sqlx::query_scalar("INSERT INTO streams(profile_id,media_id,ended_at,ms_played,source,status,fingerprint) VALUES('p',?,'2025-02-01T00:00:10Z',59000,'LIVE_TRACKER','CONFLICTED','estimated-conflict') RETURNING id").bind(media).fetch_one(&pool).await.unwrap();
        sqlx::query("INSERT INTO stream_reconciliations(profile_id,official_stream_id,estimated_stream_id,outcome) VALUES('p',?,NULL,'CONFLICT')").bind(conflict_official).execute(&pool).await.unwrap();
        let review = reconciliation_review(&pool, "p").await.unwrap();
        assert!(
            review
                .iter()
                .any(|item| item.official_stream_id == conflict_official
                    && item.estimated_stream_id == Some(conflict_estimated))
        );
        let conflict_preview =
            preview_reconciliation(&pool, "p", conflict_official, conflict_estimated)
                .await
                .unwrap();
        confirm_reconciliation(&pool, conflict_preview)
            .await
            .unwrap();
        let selected: i64 = sqlx::query_scalar(
            "SELECT estimated_stream_id FROM stream_reconciliations WHERE official_stream_id=?",
        )
        .bind(conflict_official)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(selected, conflict_estimated);
    }

    #[tokio::test]
    async fn suspected_duplicate_clusters_keep_occurrences_and_scope_to_profile() {
        let pool = memory_db().await;
        migrate(&pool).await.unwrap();
        create_profile(&pool, "p", "Profile").await.unwrap();
        create_profile(&pool, "other", "Other").await.unwrap();
        let media: i64 = sqlx::query_scalar("INSERT INTO media_items(identity_key,media_type,title) VALUES('cluster-test','MUSIC','Cluster') RETURNING id").fetch_one(&pool).await.unwrap();
        sqlx::query("INSERT INTO imports(id,profile_id,source,total_count,inserted_count,duplicate_count,error_count,reconciled_count,status) VALUES('cluster-import','p','SPOTIFY_EXTENDED_EXPORT',2,2,0,0,0,'COMPLETED')").execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO import_files(id,import_id,filename,sha256,file_size,processed_count,status) VALUES('cluster-file','cluster-import','history.json','hash',10,2,'COMPLETED')").execute(&pool).await.unwrap();
        for (profile, ending) in [
            ("p", "2025-01-01T00:00:00Z"),
            ("p", "2025-01-02T00:00:00Z"),
            ("other", "2025-01-03T00:00:00Z"),
        ] {
            let stream: i64 = sqlx::query_scalar("INSERT INTO streams(profile_id,media_id,ended_at,ms_played,source,status,fingerprint) VALUES(?,?,?,60000,'SPOTIFY_EXTENDED_EXPORT','CONFIRMED','same') RETURNING id").bind(profile).bind(media).bind(ending).fetch_one(&pool).await.unwrap();
            if profile == "p" {
                sqlx::query("INSERT INTO stream_imports(stream_id,import_file_id,occurrence_index) VALUES(?,? ,?)").bind(stream).bind("cluster-file").bind(if ending.starts_with("2025-01-01") { 0 } else { 1 }).execute(&pool).await.unwrap();
            }
        }
        let clusters = suspected_duplicate_clusters(&pool, "p").await.unwrap();
        assert_eq!(clusters.len(), 1);
        assert_eq!(clusters[0].occurrence_count, 2);
        assert!(clusters[0].provenance.contains("history.json"));
        assert!(
            suspected_duplicate_clusters(&pool, "other")
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[tokio::test]
    async fn import_history_lists_counts_status_and_file_errors() {
        let pool = memory_db().await;
        migrate(&pool).await.unwrap();
        create_profile(&pool, "p", "Profile").await.unwrap();
        sqlx::query("INSERT INTO imports(id,profile_id,source,total_count,inserted_count,duplicate_count,error_count,reconciled_count,status) VALUES('i','p','SPOTIFY_EXTENDED_EXPORT',4,2,1,1,0,'PARTIALLY_COMPLETED')")
            .execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO import_files(id,import_id,filename,sha256,file_size,processed_count,status) VALUES('f','i','history.json','hash',100,3,'PARTIALLY_COMPLETED')")
            .execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO import_errors(import_id,import_file_id,record_index,error_code,message) VALUES('i','f',3,'INVALID_ROW','Missing timestamp')")
            .execute(&pool).await.unwrap();

        let rows = list_imports(&pool, "p").await.unwrap();
        assert_eq!(rows.len(), 1);
        let row = &rows[0];
        assert_eq!(row.status, "PARTIALLY_COMPLETED");
        assert_eq!(
            (
                row.total_count,
                row.inserted_count,
                row.duplicate_count,
                row.error_count
            ),
            (4, 2, 1, 1)
        );
        assert_eq!(row.error_details.as_deref(), Some("Missing timestamp"));
    }

    #[tokio::test]
    async fn export_is_profile_scoped_and_import_file_deletion_keeps_shared_streams() {
        let pool = memory_db().await;
        migrate(&pool).await.unwrap();
        sqlx::query("INSERT INTO profiles(id,name) VALUES ('p1','One'),('p2','Two')")
            .execute(&pool)
            .await
            .unwrap();
        let media_id: i64 = sqlx::query_scalar("INSERT INTO media_items(identity_key,media_type,title) VALUES ('track','MUSIC','Track') RETURNING id")
            .fetch_one(&pool).await.unwrap();
        let first_stream: i64 = sqlx::query_scalar("INSERT INTO streams(profile_id,media_id,ended_at,ms_played,source,status,fingerprint) VALUES ('p1',?,'2025-01-01T00:00:00Z',60000,'SPOTIFY_EXTENDED_EXPORT','CONFIRMED','one') RETURNING id")
            .bind(media_id).fetch_one(&pool).await.unwrap();
        sqlx::query("INSERT INTO streams(profile_id,media_id,ended_at,ms_played,source,status,fingerprint) VALUES ('p2',?,'2025-01-02T00:00:00Z',90000,'SPOTIFY_EXTENDED_EXPORT','CONFIRMED','two')")
            .bind(media_id).execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO imports(id,profile_id,source,status) VALUES ('i1','p1','SPOTIFY_EXTENDED_EXPORT','COMPLETED'),('i2','p1','SPOTIFY_EXTENDED_EXPORT','COMPLETED')")
            .execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO import_files(id,import_id,filename,sha256,file_size,status) VALUES ('f1','i1','one.json','h1',1,'COMPLETED'),('f2','i2','two.json','h2',1,'COMPLETED')")
            .execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO stream_imports(stream_id,import_file_id,occurrence_index) VALUES (?, 'f1',0),(?,'f2',0)")
            .bind(first_stream).bind(first_stream).execute(&pool).await.unwrap();

        let exported = export_profile(&pool, "p1").await.unwrap();
        assert_eq!(exported.len(), 1);
        assert_eq!(exported[0].title.as_deref(), Some("Track"));
        assert_eq!(export_profile(&pool, "p2").await.unwrap().len(), 1);
        delete_import_file(&pool, "p1", "i1", "one.json")
            .await
            .unwrap();
        let remaining_links: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM stream_imports WHERE stream_id=?")
                .bind(first_stream)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(remaining_links, 1);
        let remaining_streams: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM streams WHERE id=?")
            .bind(first_stream)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(remaining_streams, 1);
        delete_import_file(&pool, "p1", "i2", "two.json")
            .await
            .unwrap();
        let deleted_streams: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM streams WHERE id=?")
            .bind(first_stream)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(deleted_streams, 0);
    }

    #[tokio::test]
    async fn configured_export_filters_profile_media_and_half_open_dates() {
        let pool = memory_db().await;
        migrate(&pool).await.unwrap();
        sqlx::query("INSERT INTO profiles(id,name) VALUES ('p1','One'),('p2','Two')")
            .execute(&pool)
            .await
            .unwrap();
        let music: i64 = sqlx::query_scalar("INSERT INTO media_items(identity_key,media_type,title) VALUES ('music','MUSIC','Music') RETURNING id")
            .fetch_one(&pool).await.unwrap();
        let podcast: i64 = sqlx::query_scalar("INSERT INTO media_items(identity_key,media_type,title) VALUES ('podcast','PODCAST','Podcast') RETURNING id")
            .fetch_one(&pool).await.unwrap();
        for (profile, media, ended, id) in [
            ("p1", music, "2024-01-01T00:00:00Z", "one"),
            ("p1", podcast, "2024-01-02T00:00:00Z", "two"),
            ("p2", music, "2024-01-01T12:00:00Z", "other"),
        ] {
            sqlx::query("INSERT INTO streams(profile_id,media_id,ended_at,ms_played,source,status,fingerprint) VALUES (?,?,?,60000,'SPOTIFY_EXTENDED_EXPORT','CONFIRMED',?)")
                .bind(profile).bind(media).bind(ended).bind(id).execute(&pool).await.unwrap();
        }
        let options = ExportOptions {
            start_inclusive: Some("2024-01-01T00:00:00Z".into()),
            end_exclusive: Some("2024-01-02T00:00:00Z".into()),
            media_type: "MUSIC".into(),
            fields: vec!["title".into(), "msPlayed".into()],
            include_summary: true,
        };
        let rows = export_profile_page(&pool, "p1", &options, None)
            .await
            .unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(
            export_record_fields(&rows[0], &options.fields).unwrap(),
            serde_json::json!({"title":"Music","msPlayed":60000})
        );
        assert_eq!(
            export_profile_summary(&pool, "p1", &options).await.unwrap(),
            (1, 60000)
        );
        assert!(
            export_profile_page(&pool, "p1", &options, Some((&rows[0].ended_at, rows[0].id)))
                .await
                .unwrap()
                .is_empty()
        );
        let empty = ExportOptions {
            start_inclusive: None,
            end_exclusive: None,
            media_type: "ALL".into(),
            fields: options.fields.clone(),
            include_summary: false,
        };
        assert!(
            export_profile_page(&pool, "missing", &empty, None)
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn configured_export_rejects_invalid_dates_and_fields() {
        let mut options = ExportOptions {
            start_inclusive: Some("tomorrow".into()),
            end_exclusive: None,
            media_type: "ALL".into(),
            fields: vec!["title".into()],
            include_summary: false,
        };
        assert!(options.validate().is_err());
        options.start_inclusive = Some("2024-02-01T00:00:00Z".into());
        options.end_exclusive = Some("2024-01-01T00:00:00Z".into());
        assert!(options.validate().is_err());
        options.start_inclusive = None;
        options.fields = vec!["password".into()];
        assert!(options.validate().is_err());
    }

    #[test]
    fn export_field_projection_never_emits_internal_identifiers() {
        let row = ExportedStream {
            id: 99,
            ended_at: "2024-01-01T00:00:00Z".into(),
            ms_played: 120000,
            title: Some("Title".into()),
            artist: None,
            album: None,
            platform: None,
            skipped: None,
            shuffle: None,
            offline: None,
            status: "CONFIRMED".into(),
            source: "SPOTIFY_EXTENDED_EXPORT".into(),
        };
        let output = export_record_fields(&row, &["title".into(), "msPlayed".into()]).unwrap();
        assert_eq!(
            output,
            serde_json::json!({"title":"Title","msPlayed":120000})
        );
        assert!(export_record_fields(&row, &["id".into()]).is_err());
    }

    #[tokio::test]
    async fn profile_deletion_removes_only_selected_profiles_and_preserves_one_profile() {
        let pool = memory_db().await;
        migrate(&pool).await.unwrap();
        create_profile(&pool, "p1", " Primary ").await.unwrap();
        create_profile(&pool, "p2", "Secondary").await.unwrap();
        rename_profile(&pool, "p2", "Renamed").await.unwrap();
        assert_eq!(list_profiles(&pool).await.unwrap()[1].name, "Renamed");
        delete_profile(&pool, "p2").await.unwrap();
        assert_eq!(list_profiles(&pool).await.unwrap().len(), 1);
        assert!(delete_profile(&pool, "p1").await.is_err());
    }

    #[tokio::test]
    async fn tracks_with_albums_missing_images_are_listed_once_per_album() {
        let pool = memory_db().await;
        migrate(&pool).await.unwrap();
        sqlx::query("INSERT INTO albums(id,name,image_path) VALUES(1,'No image',NULL),(2,'Has image','https://i.scdn.co/a'),(3,'Skipped','')")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO media_items(spotify_uri,identity_key,album_id,media_type,title) VALUES('spotify:track:a','a',1,'MUSIC','A'),('spotify:track:b','b',1,'MUSIC','B'),('spotify:track:c','c',2,'MUSIC','C'),('spotify:track:d','d',NULL,'MUSIC','D'),('spotify:track:e','e',3,'MUSIC','E')")
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(
            tracks_without_album_images(&pool, 10).await.unwrap(),
            ["spotify:track:a", "spotify:track:d"]
        );
    }

    #[tokio::test]
    async fn completing_a_live_play_stores_the_full_track_length() {
        let pool = memory_db().await;
        migrate(&pool).await.unwrap();
        sqlx::query("INSERT INTO profiles(id,name) VALUES ('default','Local')")
            .execute(&pool)
            .await
            .unwrap();
        let now = time::OffsetDateTime::now_utc();
        let fmt = &time::format_description::well_known::Rfc3339;
        let ended = now.format(fmt).unwrap();
        let started = (now - time::Duration::seconds(30)).format(fmt).unwrap();
        record_live_estimate(
            &pool,
            "default",
            "spotify:track:abc",
            "T",
            &ended,
            &started,
            30_000,
        )
        .await
        .unwrap();
        complete_live_play(&pool, "default", "spotify:track:abc", 210_000)
            .await
            .unwrap();
        complete_live_play(&pool, "default", "spotify:track:other", 999_000)
            .await
            .unwrap();
        let played: i64 = sqlx::query_scalar("SELECT ms_played FROM streams")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(played, 210_000);
    }

    #[tokio::test]
    async fn contiguous_live_samples_extend_one_play() {
        let pool = memory_db().await;
        migrate(&pool).await.unwrap();
        sqlx::query("INSERT INTO profiles(id,name) VALUES ('default','Local')")
            .execute(&pool)
            .await
            .unwrap();
        for (ended, started) in [
            ("2025-01-01T00:00:30Z", "2025-01-01T00:00:00Z"),
            ("2025-01-01T00:01:00Z", "2025-01-01T00:00:30Z"),
            ("2025-01-01T00:01:30Z", "2025-01-01T00:01:00Z"),
            ("2025-01-01T00:10:30Z", "2025-01-01T00:10:00Z"),
        ] {
            record_live_estimate(
                &pool,
                "default",
                "spotify:track:abc",
                "T",
                ended,
                started,
                30_000,
            )
            .await
            .unwrap();
        }
        let rows: Vec<(i64, String)> =
            sqlx::query_as("SELECT ms_played,ended_at FROM streams ORDER BY ended_at")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(
            rows,
            vec![
                (90_000, "2025-01-01T00:01:30Z".to_owned()),
                (30_000, "2025-01-01T00:10:30Z".to_owned())
            ]
        );
    }

    #[tokio::test]
    async fn live_samples_are_estimated_and_count_in_listening_total() {
        let pool = memory_db().await;
        migrate(&pool).await.unwrap();
        sqlx::query("INSERT INTO profiles(id,name) VALUES ('default','Local')")
            .execute(&pool)
            .await
            .unwrap();
        record_live_estimate(
            &pool,
            "default",
            "spotify:track:abc",
            "Local Track",
            "2025-01-01T00:00:30Z",
            "2025-01-01T00:00:00Z",
            30_000,
        )
        .await
        .unwrap();
        record_live_estimate(
            &pool,
            "default",
            "spotify:track:abc",
            "Local Track",
            "2025-01-01T00:00:30Z",
            "2025-01-01T00:00:00Z",
            30_000,
        )
        .await
        .unwrap();
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM streams")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(count, 1);
        let status: String = sqlx::query_scalar("SELECT status FROM streams LIMIT 1")
            .fetch_one(&pool)
            .await
            .unwrap();
        let total = listening_statistics(&pool, "default", 30_000)
            .await
            .unwrap();
        assert_eq!(status, "ESTIMATED");
        assert_eq!(total.total_ms, 30_000);
        assert_eq!(total.total_records, 1);
    }

    #[tokio::test]
    async fn migration_is_repeatable_and_enforces_domain_constraints() {
        let pool = memory_db().await;
        migrate(&pool).await.unwrap();
        let version_before_repeat: i64 =
            sqlx::query_scalar("SELECT MAX(version) FROM schema_migrations")
                .fetch_one(&pool)
                .await
                .unwrap();
        migrate(&pool).await.unwrap();
        let version: i64 = sqlx::query_scalar("SELECT MAX(version) FROM schema_migrations")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(version, version_before_repeat);
        assert!(version >= 9);

        let profile = sqlx::query("INSERT INTO profiles(id,name) VALUES ('p1','Local')")
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(profile.rows_affected(), 1);
        let invalid_stream = sqlx::query("INSERT INTO streams(profile_id,media_id,ended_at,ms_played,source,status,fingerprint) VALUES ('missing',999,'2025-01-01T00:00:00Z',-1,'SPOTIFY_BASIC_EXPORT','CONFIRMED','x')")
            .execute(&pool).await;
        assert!(invalid_stream.is_err());
    }

    #[tokio::test]
    async fn library_index_build_is_idempotent_and_versioned() {
        let pool = memory_db().await;
        migrate(&pool).await.unwrap();
        ensure_library_index(&pool).await.unwrap();
        ensure_library_index(&pool).await.unwrap();

        let index_count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='index' AND name='streams_profile_confirmed_media_idx'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        let version: i64 = sqlx::query_scalar("SELECT MAX(version) FROM schema_migrations")
            .fetch_one(&pool)
            .await
            .unwrap();

        assert_eq!(index_count, 1);
        assert_eq!(version, 12);
    }

    #[tokio::test]
    async fn failed_migration_rolls_back_schema_and_version() {
        let pool = memory_db().await;
        let invalid_schema =
            "CREATE TABLE temporary_table(id INTEGER); INSERT INTO absent_table VALUES (1);";
        let result = async {
            let mut tx = pool.begin().await?;
            sqlx::raw_sql(invalid_schema).execute(&mut *tx).await?;
            sqlx::query("INSERT INTO schema_migrations(version) VALUES (1)")
                .execute(&mut *tx)
                .await?;
            tx.commit().await
        }
        .await;
        assert!(result.is_err());
        let exists: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='temporary_table'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(exists, 0);
        let versions: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM schema_migrations")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(versions, 0);
    }

    #[tokio::test]
    async fn import_is_atomic_persistent_and_rejects_invalid_json() {
        let pool = memory_db().await;
        migrate(&pool).await.unwrap();
        sqlx::query("INSERT INTO profiles(id,name) VALUES('p','Local')")
            .execute(&pool)
            .await
            .unwrap();
        let invalid = import_history(&pool, "p", "bad.json", b"not json").await;
        assert!(invalid.is_err());
        assert!(
            import_history(&pool, "missing", "history.json", br#"[]"#)
                .await
                .is_err()
        );
        let imports: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM imports")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(imports, 0);
        let bytes = br#"[{"ts":"2024-01-02T03:04:05Z","ms_played":1200,"spotify_track_uri":"spotify:track:one","master_metadata_track_name":"Song"}]"#;
        let summary = import_history(&pool, "p", "history.json", bytes)
            .await
            .unwrap();
        assert_eq!(summary.inserted, 1);
        let rows: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM streams s JOIN stream_imports si ON si.stream_id=s.id WHERE si.import_file_id=?").bind(summary.file_id).fetch_one(&pool).await.unwrap();
        assert_eq!(rows, 1);
        let repeated = import_history(&pool, "p", "history-copy.json", bytes)
            .await
            .unwrap();
        assert_eq!(repeated.inserted, 0);
        assert!(repeated.skipped);
        let rows: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM streams")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(rows, 1);
    }

    #[tokio::test]
    async fn stream_write_failure_rolls_back_import_and_file_metadata() {
        let pool = memory_db().await;
        migrate(&pool).await.unwrap();
        sqlx::query("INSERT INTO profiles(id,name) VALUES('p','Local')")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("CREATE TRIGGER reject_stream BEFORE INSERT ON streams BEGIN SELECT RAISE(ABORT,'injected failure'); END")
            .execute(&pool).await.unwrap();
        let json = br#"[{"ts":"2024-01-02T03:04:05Z","ms_played":1200,"spotify_track_uri":"spotify:track:one","master_metadata_track_name":"Song"}]"#;
        assert!(
            import_history(&pool, "p", "history.json", json)
                .await
                .is_err()
        );
        let imports: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM imports")
            .fetch_one(&pool)
            .await
            .unwrap();
        let files: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM import_files")
            .fetch_one(&pool)
            .await
            .unwrap();
        let streams: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM streams")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!((imports, files, streams), (0, 0, 0));
    }

    #[tokio::test]
    async fn artists_without_images_start_with_the_most_listened() {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        migrate(&pool).await.unwrap();
        sqlx::query("INSERT INTO artists(name,normalized_name) VALUES('Quiet','quiet'),('Loud','loud')")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO profiles(id,name) VALUES('p','P') ON CONFLICT DO NOTHING")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO media_items(id,identity_key,media_type,title) VALUES(1,'q','MUSIC','Q'),(2,'l','MUSIC','L')")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO media_artists(media_id,artist_id) SELECT 1,id FROM artists WHERE name='Quiet' UNION ALL SELECT 2,id FROM artists WHERE name='Loud'")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO streams(profile_id,media_id,ended_at,ms_played,source,status,fingerprint) VALUES('p',1,'2026-01-01T00:00:00Z',1000,'SPOTIFY_EXTENDED_EXPORT','CONFIRMED','a'),('p',2,'2026-01-01T00:00:00Z',9000,'SPOTIFY_EXTENDED_EXPORT','CONFIRMED','b')")
            .execute(&pool)
            .await
            .unwrap();
        let missing = artists_without_images(&pool, 10).await.unwrap();
        assert_eq!(missing[0].1, "Loud");
    }

    #[tokio::test]
    async fn artists_with_the_same_spotify_id_are_merged_into_the_one_with_an_image() {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        migrate(&pool).await.unwrap();
        sqlx::query("INSERT INTO artists(id,name,normalized_name,image_path) VALUES(1,'LEE MU JIN','lee mu jin','https://i.scdn.co/image/a'),(2,'Lee Mujin','lee mujin',NULL)")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO media_items(id,identity_key,media_type,title) VALUES(1,'a','MUSIC','A'),(2,'b','MUSIC','B')")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO media_artists(media_id,artist_id) VALUES(1,1),(2,2),(1,2)")
            .execute(&pool)
            .await
            .unwrap();
        let uri = "spotify:artist:a".to_string();
        let image = Some("https://i.scdn.co/image/a".to_string());
        assert_eq!(artists_without_images(&pool, 10).await.unwrap().len(), 2);
        save_artist_images(&pool, &[(1, Some((uri.clone(), image.clone())))])
            .await
            .unwrap();
        save_artist_images(&pool, &[(2, Some((uri, image)))])
            .await
            .unwrap();
        let artists: Vec<(i64, String)> = sqlx::query_as("SELECT id,name FROM artists")
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(artists, vec![(1, "LEE MU JIN".to_string())]);
        let credits: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM media_artists WHERE artist_id=1")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(credits, 2);
        assert!(artists_without_images(&pool, 10).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn artist_images_are_saved_once_and_shown_in_the_catalog() {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        migrate(&pool).await.unwrap();
        sqlx::query(
            "INSERT INTO artists(name,normalized_name) VALUES('Artist','artist'),('Other','other')",
        )
        .execute(&pool)
        .await
        .unwrap();
        let missing = artists_without_images(&pool, 10).await.unwrap();
        assert_eq!(missing.len(), 2);
        save_artist_images(
            &pool,
            &[
                (
                    missing[0].0,
                    Some((
                        "spotify:artist:a".into(),
                        Some("https://i.scdn.co/image/a".into()),
                    )),
                ),
                (missing[1].0, None),
            ],
        )
        .await
        .unwrap();
        assert_eq!(artists_without_images(&pool, 10).await.unwrap().len(), 1);
        let image: String =
            sqlx::query_scalar("SELECT image_path FROM artists WHERE name='Artist'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(image, "https://i.scdn.co/image/a");
    }

    #[tokio::test]
    async fn recent_plays_fill_only_the_gap_after_the_newest_stream() {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        migrate(&pool).await.unwrap();
        sqlx::query("INSERT INTO profiles(id,name) VALUES('p','Profile')")
            .execute(&pool)
            .await
            .unwrap();
        record_live_estimate(
            &pool,
            "p",
            "spotify:track:old",
            "Old",
            "2024-01-02T03:04:00Z",
            "2024-01-02T03:02:00Z",
            120_000,
        )
        .await
        .unwrap();
        let play = |uri: &str, played_at: &str| crate::spotify_auth::RecentPlay {
            uri: uri.into(),
            title: "Title".into(),
            played_at: played_at.into(),
            duration_ms: Some(200_000),
            album: Some(crate::spotify_auth::PlaybackAlbum {
                uri: "spotify:album:a".into(),
                name: "Album".into(),
                album_type: "single".into(),
                image_url: Some("https://i.scdn.co/image/a".into()),
            }),
        };
        let plays = [
            play("spotify:track:old", "2024-01-02T03:04:00.000Z"),
            play("spotify:track:new", "2024-01-02T04:00:00.000Z"),
            play("spotify:track:skipped", "2024-01-02T04:01:00.000Z"),
        ];
        assert_eq!(record_recent_plays(&pool, "p", &plays).await.unwrap(), 2);
        assert_eq!(record_recent_plays(&pool, "p", &plays).await.unwrap(), 0);
        let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM streams")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(total, 3);
        let played: Vec<i64> = sqlx::query_scalar("SELECT s.ms_played FROM streams s JOIN media_items m ON m.id=s.media_id WHERE m.identity_key IN ('spotify:track:new','spotify:track:skipped') ORDER BY s.ended_at")
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(played, vec![200_000, 60_000]);
        let album_type: String = sqlx::query_scalar("SELECT a.album_type FROM media_items m JOIN albums a ON a.id=m.album_id WHERE m.identity_key='spotify:track:new'")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(album_type, "single");
    }

    #[tokio::test]
    async fn official_history_reconciles_matching_live_estimate() {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        migrate(&pool).await.unwrap();
        sqlx::query("INSERT INTO profiles(id,name) VALUES('p','Profile')")
            .execute(&pool)
            .await
            .unwrap();
        record_live_estimate(
            &pool,
            "p",
            "spotify:track:match",
            "Track",
            "2024-01-02T03:04:00Z",
            "2024-01-02T03:02:00Z",
            120_000,
        )
        .await
        .unwrap();
        let official = r#"[{"ts":"2024-01-02T03:04:00Z","ms_played":120000,"master_metadata_track_name":"Track","master_metadata_album_artist_name":"Artist","spotify_track_uri":"spotify:track:match"}]"#;
        import_history(&pool, "p", "official.json", official.as_bytes())
            .await
            .unwrap();
        let status: String =
            sqlx::query_scalar("SELECT status FROM streams WHERE source='LIVE_TRACKER'")
                .fetch_one(&pool)
                .await
                .unwrap();
        let outcome: String = sqlx::query_scalar("SELECT outcome FROM stream_reconciliations")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(status, "RECONCILED");
        assert_eq!(outcome, "MATCHED");
    }

    #[tokio::test]
    async fn overview_status_scopes_dates_counts_and_latest_import_to_profile() {
        let pool = memory_db().await;
        migrate(&pool).await.unwrap();
        sqlx::query("INSERT INTO profiles(id,name) VALUES('p','Primary'),('other','Other')")
            .execute(&pool)
            .await
            .unwrap();
        let confirmed = r#"[{"ts":"2024-01-02T03:04:00Z","ms_played":120000,"master_metadata_track_name":"Confirmed","master_metadata_album_artist_name":"Artist","spotify_track_uri":"spotify:track:confirmed"}]"#;
        import_history(&pool, "p", "history.json", confirmed.as_bytes())
            .await
            .unwrap();
        record_live_estimate(
            &pool,
            "p",
            "spotify:track:estimated",
            "Estimated",
            "2024-01-03T03:04:00Z",
            "2024-01-03T03:02:00Z",
            120_000,
        )
        .await
        .unwrap();
        sqlx::query("INSERT INTO imports(id,profile_id,source,started_at,completed_at,status) VALUES('manual','p','SPOTIFY_EXTENDED_EXPORT','2099-02-01T00:00:00Z','2099-02-01T00:00:00Z','COMPLETED')")
            .execute(&pool)
            .await
            .unwrap();

        let status = overview_data_status(&pool, "p").await.unwrap();
        assert_eq!(status.first_listened.as_deref(), Some("2024-01-02"));
        assert_eq!(
            status.last_listened.as_deref(),
            Some("2024-01-03T03:04:00Z")
        );
        assert_eq!((status.confirmed_records, status.estimated_records), (1, 1));
        assert_eq!(status.listening_days, 2);
        assert_eq!(
            status.last_imported.as_deref(),
            Some("2099-02-01T00:00:00Z")
        );

        let empty = overview_data_status(&pool, "other").await.unwrap();
        assert_eq!((empty.confirmed_records, empty.estimated_records), (0, 0));
        assert_eq!(empty.first_listened, None);
        assert_eq!(empty.last_imported, None);
        assert_eq!(empty.listening_days, 0);

        let activity =
            overview_daily_activity(&pool, "p", "2024-01-01T00:00:00Z", "2024-01-04T00:00:00Z")
                .await
                .unwrap();
        assert_eq!(activity.listening_days, 2);
        assert_eq!(activity.days.len(), 2);
        assert_eq!(activity.days[0].period, "2024-01-02");
        assert_eq!(
            (activity.days[0].plays, activity.days[0].listening_ms),
            (1, 120_000)
        );
        let later = r#"[{"ts":"2024-01-04T03:04:00Z","ms_played":180000,"master_metadata_track_name":"Later","master_metadata_album_artist_name":"Artist","spotify_track_uri":"spotify:track:later"}]"#;
        import_history(&pool, "p", "later.json", later.as_bytes())
            .await
            .unwrap();
        let refreshed =
            overview_daily_activity(&pool, "p", "2024-01-01T00:00:00Z", "2024-01-05T00:00:00Z")
                .await
                .unwrap();
        assert_eq!(refreshed.listening_days, 3);
        assert_eq!(refreshed.days.len(), 3);
        assert_eq!(refreshed.days[2].period, "2024-01-04");
        assert_eq!(refreshed.days[2].listening_ms, 180_000);
        let all_time_artists = top_artists(
            &pool,
            "p",
            "0001-01-01T00:00:00Z",
            "9999-12-31T23:59:59Z",
            5,
        )
        .await
        .unwrap();
        assert_eq!(all_time_artists.len(), 1);
        assert_eq!(all_time_artists[0].title, "Artist");
    }

    #[tokio::test]
    async fn official_history_reports_possible_conflict_and_unmatched_estimates() {
        let pool = memory_db().await;
        migrate(&pool).await.unwrap();
        sqlx::query("INSERT INTO profiles(id,name) VALUES('p','Local')")
            .execute(&pool)
            .await
            .unwrap();
        record_live_estimate(
            &pool,
            "p",
            "spotify:track:possible",
            "Possible",
            "2024-01-02T03:00:00Z",
            "2024-01-02T02:58:20Z",
            100_000,
        )
        .await
        .unwrap();
        for (end, start) in [
            ("2024-01-02T03:00:00Z", "2024-01-02T02:58:20Z"),
            ("2024-01-02T03:01:00Z", "2024-01-02T02:59:20Z"),
        ] {
            record_live_estimate(
                &pool,
                "p",
                "spotify:track:conflict",
                "Conflict",
                end,
                start,
                100_000,
            )
            .await
            .unwrap();
        }
        let official = r#"[
            {"ts":"2024-01-02T03:02:00Z","ms_played":100000,"master_metadata_track_name":"Possible","master_metadata_album_artist_name":"Artist","spotify_track_uri":"spotify:track:possible"},
            {"ts":"2024-01-02T03:00:30Z","ms_played":100000,"master_metadata_track_name":"Conflict","master_metadata_album_artist_name":"Artist","spotify_track_uri":"spotify:track:conflict"},
            {"ts":"2024-01-02T03:05:00Z","ms_played":100000,"master_metadata_track_name":"Missing","master_metadata_album_artist_name":"Artist","spotify_track_uri":"spotify:track:missing"}
        ]"#;
        import_history(&pool, "p", "official.json", official.as_bytes())
            .await
            .unwrap();
        let outcomes: Vec<(String, i64)> =
            sqlx::query_as("SELECT outcome, COUNT(*) FROM stream_reconciliations GROUP BY outcome")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(outcomes.len(), 3);
        for expected in ["CONFLICT", "POSSIBLE_MATCH", "UNMATCHED"] {
            assert!(
                outcomes
                    .iter()
                    .any(|(outcome, count)| outcome == expected && *count == 1)
            );
        }
    }

    #[tokio::test]
    async fn overlapping_exports_preserve_within_file_multiplicity() {
        let pool = memory_db().await;
        migrate(&pool).await.unwrap();
        sqlx::query("INSERT INTO profiles(id,name) VALUES('p','Local')")
            .execute(&pool)
            .await
            .unwrap();
        let play = r#"{"ts":"2024-01-02T03:04:05Z","ms_played":1200,"spotify_track_uri":"spotify:track:one","platform":"Web"}"#;
        let first = format!("[{play},{play}]");
        let first_summary = import_history(&pool, "p", "first.json", first.as_bytes())
            .await
            .unwrap();
        assert_eq!(first_summary.inserted, 2);
        let second = format!("[{play}]");
        let second_summary = import_history(&pool, "p", "second.json", second.as_bytes())
            .await
            .unwrap();
        assert_eq!(
            (second_summary.inserted, second_summary.skipped),
            (0, false)
        );
        let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM streams WHERE profile_id='p'")
            .fetch_one(&pool)
            .await
            .unwrap();
        let linked: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM stream_imports si JOIN import_files f ON f.id=si.import_file_id WHERE f.filename='second.json'").fetch_one(&pool).await.unwrap();
        let duplicates: i64 = sqlx::query_scalar("SELECT duplicate_count FROM imports WHERE id=?")
            .bind(second_summary.import_id)
            .fetch_one(&pool)
            .await
            .unwrap();
        let confirmed_ms: i64 = sqlx::query_scalar("SELECT COALESCE(SUM(s.ms_played),0) FROM streams s JOIN media_items m ON m.id=s.media_id WHERE s.profile_id='p' AND s.status='CONFIRMED' AND m.media_type='MUSIC'")
            .fetch_one(&pool).await.unwrap();
        assert_eq!((total, linked, duplicates, confirmed_ms), (2, 1, 1, 2400));
    }

    #[tokio::test]
    async fn statistics_do_not_multiply_multi_artist_streams() {
        let pool = memory_db().await;
        migrate(&pool).await.unwrap();
        sqlx::query("INSERT INTO profiles(id,name) VALUES('p','Local')")
            .execute(&pool)
            .await
            .unwrap();
        import_history(&pool, "p", "multi-artist.json", br#"[{"ts":"2024-01-02T03:04:05Z","ms_played":40000,"spotify_track_uri":"spotify:track:multi","master_metadata_track_name":"Song","master_metadata_album_artist_name":"Artist One","master_metadata_album_album_name":"Album"}]"#)
            .await
            .unwrap();
        sqlx::query("INSERT INTO artists(name,normalized_name) VALUES('Artist Two','artist two')")
            .execute(&pool)
            .await
            .unwrap();
        let media_id: i64 = sqlx::query_scalar("SELECT id FROM media_items LIMIT 1")
            .fetch_one(&pool)
            .await
            .unwrap();
        let artist_id: i64 = sqlx::query_scalar("SELECT id FROM artists WHERE name='Artist Two'")
            .fetch_one(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO media_artists(media_id,artist_id,credit_order) VALUES(?,?,1)")
            .bind(media_id)
            .bind(artist_id)
            .execute(&pool)
            .await
            .unwrap();

        let stats = listening_statistics(&pool, "p", 30_000).await.unwrap();

        assert_eq!(
            stats,
            ListeningStatistics {
                total_ms: 40_000,
                total_records: 1,
                valid_streams: 1,
                unique_tracks: 1,
                unique_artists: 2,
                unique_albums: 1,
            }
        );
    }

    #[tokio::test]
    async fn statistics_scope_confirmed_music_and_count_valid_plays() {
        let pool = memory_db().await;
        migrate(&pool).await.unwrap();
        sqlx::query("INSERT INTO profiles(id,name) VALUES('p','Local')")
            .execute(&pool)
            .await
            .unwrap();
        import_history(&pool, "p", "music.json", br#"[{"ts":"2024-01-02T03:04:05Z","ms_played":40000,"spotify_track_uri":"spotify:track:one","master_metadata_track_name":"Song","master_metadata_album_artist_name":"Artist","master_metadata_album_album_name":"Album"},{"ts":"2024-01-02T03:05:05Z","ms_played":10000,"spotify_track_uri":"spotify:track:two","master_metadata_album_artist_name":"Artist","master_metadata_album_album_name":"Album"}]"#).await.unwrap();
        sqlx::query("UPDATE streams SET status='ESTIMATED' WHERE ms_played=10000")
            .execute(&pool)
            .await
            .unwrap();
        let mut tx = pool.begin().await.unwrap();
        refresh_analytics_rollups_tx(&mut tx, "p").await.unwrap();
        tx.commit().await.unwrap();
        let stats = listening_statistics(&pool, "p", 30_000).await.unwrap();
        assert_eq!(
            stats,
            ListeningStatistics {
                total_ms: 50_000,
                total_records: 2,
                valid_streams: 1,
                unique_tracks: 2,
                unique_artists: 1,
                unique_albums: 1
            }
        );
        import_history(&pool, "p", "repeat.json", br#"[{"ts":"2024-01-02T03:04:05Z","ms_played":40000,"spotify_track_uri":"spotify:track:one","master_metadata_album_artist_name":"Artist","master_metadata_album_album_name":"Album"}]"#).await.unwrap();
        let stats = listening_statistics(&pool, "p", 30_000).await.unwrap();
        assert_eq!((stats.unique_artists, stats.unique_albums), (1, 1));
    }

    #[tokio::test]
    async fn top_tracks_respects_profile_period_and_stable_ranking() {
        let pool = memory_db().await;
        migrate(&pool).await.unwrap();
        sqlx::query("INSERT INTO profiles(id,name) VALUES('p','Local'),('other','Other')")
            .execute(&pool)
            .await
            .unwrap();
        import_history(&pool, "p", "plays.json", br#"[{"ts":"2024-01-02T03:04:05Z","ms_played":30000,"spotify_track_uri":"spotify:track:a","master_metadata_track_name":"A"},{"ts":"2024-01-03T03:04:05Z","ms_played":20000,"spotify_track_uri":"spotify:track:b","master_metadata_track_name":"B"}]"#).await.unwrap();
        import_history(&pool, "other", "other.json", br#"[{"ts":"2024-01-02T03:04:05Z","ms_played":90000,"spotify_track_uri":"spotify:track:c","master_metadata_track_name":"C"}]"#).await.unwrap();
        let ranked = top_tracks(
            &pool,
            "p",
            "2024-01-02T00:00:00Z",
            "2024-01-03T00:00:00Z",
            10,
        )
        .await
        .unwrap();
        assert_eq!(ranked.len(), 1);
        assert_eq!(
            (
                ranked[0].title.as_str(),
                ranked[0].plays,
                ranked[0].listening_ms
            ),
            ("A", 1, 30_000)
        );
    }

    #[tokio::test]
    async fn library_search_filters_sorts_pages_and_scopes_profile() {
        let pool = memory_db().await;
        migrate(&pool).await.unwrap();
        sqlx::query("INSERT INTO profiles(id,name) VALUES('p','Local'),('other','Other')")
            .execute(&pool)
            .await
            .unwrap();
        import_history(&pool, "p", "library.json", br#"[{"ts":"2024-01-02T03:04:05Z","ms_played":10000,"spotify_track_uri":"spotify:track:a","master_metadata_track_name":"Amber","master_metadata_album_artist_name":"Artist"},{"ts":"2024-01-03T03:04:05Z","ms_played":30000,"spotify_track_uri":"spotify:track:b","master_metadata_track_name":"Blue","master_metadata_album_artist_name":"Artist"}]"#).await.unwrap();
        import_history(&pool, "other", "other.json", br#"[{"ts":"2024-01-02T03:04:05Z","ms_played":90000,"spotify_track_uri":"spotify:track:c","master_metadata_track_name":"Amber"}]"#).await.unwrap();
        let page = search_library(&pool, "p", "tracks", "", "listening", 1, 0)
            .await
            .unwrap();
        assert_eq!(
            (page.len(), page[0].title.as_str(), page[0].listening_ms),
            (1, "Blue", 30_000)
        );
        let matches = search_library(&pool, "p", "tracks", "amb", "title", 50, 0)
            .await
            .unwrap();
        assert_eq!(
            matches
                .iter()
                .map(|item| item.title.as_str())
                .collect::<Vec<_>>(),
            ["Amber"]
        );
        assert_eq!(
            search_library(&pool, "p", "artists", "Artist", "plays", 50, 0)
                .await
                .unwrap()
                .len(),
            1
        );
        assert!(
            search_library(&pool, "p", "tracks", "", "random", 50, 0)
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn catalog_page_filters_period_and_returns_supported_track_metrics() {
        let pool = memory_db().await;
        migrate(&pool).await.unwrap();
        sqlx::query("INSERT INTO profiles(id,name) VALUES('p','Local'),('other','Other')")
            .execute(&pool)
            .await
            .unwrap();
        import_history(&pool, "p", "library.json", br#"[{"ts":"2024-01-02T03:04:05Z","ms_played":60000,"platform":"Android","spotify_track_uri":"spotify:track:a","master_metadata_track_name":"Amber","master_metadata_album_artist_name":"Artist","master_metadata_album_album_name":"Album A","skipped":false},{"ts":"2024-01-04T03:04:05Z","ms_played":30000,"platform":"Android","spotify_track_uri":"spotify:track:a","master_metadata_track_name":"Amber","master_metadata_album_artist_name":"Artist","master_metadata_album_album_name":"Album A","skipped":true}]"#)
            .await
            .unwrap();
        import_history(&pool, "other", "other.json", br#"[{"ts":"2024-01-03T03:04:05Z","ms_played":90000,"spotify_track_uri":"spotify:track:a","master_metadata_track_name":"Amber"}]"#)
            .await
            .unwrap();

        for kind in ["albums", "artists"] {
            let rows = catalog_page(&pool, "p", kind, "", "listening", None, None, 50, 0)
                .await
                .unwrap();
            assert_eq!(rows[0].listening_days, Some(2), "{kind}");
        }

        let all = catalog_page(
            &pool,
            "p",
            "tracks",
            "Amber",
            "listening",
            None,
            None,
            50,
            0,
        )
        .await
        .unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(
            (
                all[0].plays,
                all[0].listening_ms,
                all[0].average_ms,
                all[0].skip_rate_percent,
                all[0].listening_days,
                all[0].album.as_deref(),
                all[0].artist.as_deref(),
                all[0].spotify_uri.as_deref(),
            ),
            (
                2,
                90_000,
                Some(45_000),
                Some(50),
                Some(2),
                Some("Album A"),
                Some("Artist"),
                Some("spotify:track:a"),
            )
        );
        let period = catalog_page(
            &pool,
            "p",
            "tracks",
            "",
            "first",
            Some("2024-01-04T00:00:00Z"),
            Some("2024-01-05T00:00:00Z"),
            50,
            0,
        )
        .await
        .unwrap();
        assert_eq!(
            (period.len(), period[0].plays, period[0].skip_rate_percent),
            (1, 1, Some(100))
        );
        assert!(
            catalog_page(&pool, "p", "tracks", "", "unknown", None, None, 50, 0)
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn history_page_applies_profile_search_platform_dates_and_order() {
        let pool = memory_db().await;
        migrate(&pool).await.unwrap();
        sqlx::query("INSERT INTO profiles(id,name) VALUES('p','Local'),('other','Other')")
            .execute(&pool)
            .await
            .unwrap();
        import_history(&pool, "p", "history.json", br#"[{"ts":"2024-01-02T03:04:05Z","ms_played":10000,"platform":"Android","spotify_track_uri":"spotify:track:x","master_metadata_track_name":"X","spotify_track_uri":"spotify:track:a","master_metadata_track_name":"Amber"},{"ts":"2024-02-02T03:04:05Z","ms_played":20000,"platform":"Web Player","spotify_track_uri":"spotify:track:y","master_metadata_track_name":"Y","spotify_track_uri":"spotify:track:b","master_metadata_track_name":"Blue"}]"#).await.unwrap();
        import_history(&pool, "other", "other.json", br#"[{"ts":"2024-02-02T03:04:05Z","ms_played":30000,"platform":"Android","spotify_track_uri":"spotify:track:x","master_metadata_track_name":"X","spotify_track_uri":"spotify:track:c","master_metadata_track_name":"Amber"}]"#).await.unwrap();
        sqlx::query("INSERT INTO albums(id,name,image_path) VALUES(900,'Cover','https://i.scdn.co/c')")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("UPDATE media_items SET album_id=900 WHERE title='Amber'")
            .execute(&pool)
            .await
            .unwrap();
        let rows = history_page(
            &pool,
            "p",
            "",
            Some("Android"),
            Some("SPOTIFY_EXTENDED_EXPORT"),
            Some("CONFIRMED"),
            None,
            None,
            None,
            Some("2024-01-01T00:00:00Z"),
            Some("2024-02-01T00:00:00Z"),
            true,
            100,
            0,
        )
        .await
        .unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(
            (rows[0].title.as_str(), rows[0].platform.as_deref()),
            ("Amber", Some("Android"))
        );
        assert_eq!(rows[0].source, "SPOTIFY_EXTENDED_EXPORT");
        assert_eq!(rows[0].status, "CONFIRMED");
        assert_eq!(rows[0].image_url.as_deref(), Some("https://i.scdn.co/c"));
        sqlx::query("UPDATE streams SET skipped=1,shuffle=1,offline=0 WHERE profile_id='p' AND ended_at LIKE '2024-01-02%'")
            .execute(&pool)
            .await
            .unwrap();
        let playback_flags = history_page(
            &pool,
            "p",
            "Amber",
            Some("Android"),
            None,
            Some("CONFIRMED"),
            Some(true),
            Some(true),
            Some(false),
            Some("2024-01-01T00:00:00Z"),
            Some("2024-01-03T00:00:00Z"),
            true,
            20,
            0,
        )
        .await
        .unwrap();
        assert_eq!(playback_flags.len(), 1);
        assert_eq!(
            (playback_flags[0].shuffle, playback_flags[0].offline),
            (Some(true), Some(false))
        );
        let reconciled = history_page(
            &pool,
            "p",
            "Amber",
            Some("Android"),
            None,
            Some("CONFIRMED"),
            Some(true),
            Some(true),
            Some(false),
            Some("2024-01-01T00:00:00Z"),
            Some("2024-01-03T00:00:00Z"),
            true,
            20,
            0,
        )
        .await
        .unwrap();
        assert_eq!(reconciled[0].reconciliation.as_deref(), Some("UNMATCHED"));
        assert!(
            history_page(
                &pool, "p", "missing", None, None, None, None, None, None, None, None, true, 100, 0
            )
            .await
            .unwrap()
            .is_empty()
        );
        let newest = history_page(
            &pool, "p", "", None, None, None, None, None, None, None, None, true, 1, 0,
        )
        .await
        .unwrap();
        assert_eq!(newest[0].title, "Blue");
    }

    #[tokio::test]
    async fn period_and_catalog_rankings_aggregate_confirmed_music() {
        let pool = memory_db().await;
        migrate(&pool).await.unwrap();
        sqlx::query("INSERT INTO profiles(id,name) VALUES('p','Local')")
            .execute(&pool)
            .await
            .unwrap();
        import_history(&pool, "p", "rankings.json", br#"[{"ts":"2024-01-02T03:04:05Z","ms_played":30000,"spotify_track_uri":"spotify:track:a","master_metadata_track_name":"A","master_metadata_album_artist_name":"Artist","master_metadata_album_album_name":"Album"},{"ts":"2024-01-02T04:04:05Z","ms_played":20000,"spotify_track_uri":"spotify:track:b","master_metadata_track_name":"B","master_metadata_album_artist_name":"Artist","master_metadata_album_album_name":"Album"}]"#).await.unwrap();
        let period = period_totals(
            &pool,
            "p",
            "2024-01-01T00:00:00Z",
            "2024-02-01T00:00:00Z",
            "day",
        )
        .await
        .unwrap();
        assert_eq!(
            period,
            vec![PeriodTotal {
                period: "2024-01-02".into(),
                plays: 2,
                listening_ms: 50_000
            }]
        );
        let artists = top_artists(
            &pool,
            "p",
            "2024-01-01T00:00:00Z",
            "2024-02-01T00:00:00Z",
            10,
        )
        .await
        .unwrap();
        let albums = top_albums(
            &pool,
            "p",
            "2024-01-01T00:00:00Z",
            "2024-02-01T00:00:00Z",
            10,
        )
        .await
        .unwrap();
        assert_eq!(
            (
                artists.len(),
                artists[0].title.as_str(),
                artists[0].plays,
                artists[0].listening_ms
            ),
            (1, "Artist", 2, 50_000)
        );
        assert_eq!(
            (
                albums.len(),
                albums[0].title.as_str(),
                albums[0].plays,
                albums[0].listening_ms
            ),
            (1, "Album", 2, 50_000)
        );
        assert!(
            period_totals(
                &pool,
                "p",
                "2024-01-01T00:00:00Z",
                "2024-02-01T00:00:00Z",
                "week"
            )
            .await
            .is_err()
        );
    }

    #[tokio::test]
    async fn cancellation_rolls_back_import_transaction() {
        let pool = memory_db().await;
        migrate(&pool).await.unwrap();
        sqlx::query("INSERT INTO profiles(id,name) VALUES('p','Local')")
            .execute(&pool)
            .await
            .unwrap();
        let json = br#"[{"ts":"2024-01-02T03:04:05Z","ms_played":10},{"ts":"2024-01-02T03:05:05Z","ms_played":20}]"#;
        let result = import_history_cancellable(&pool, "p", "history.json", json, || true).await;
        assert_eq!(result.err().as_deref(), Some("Import cancelled"));
        let imports: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM imports")
            .fetch_one(&pool)
            .await
            .unwrap();
        let streams: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM streams")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!((imports, streams), (0, 0));
    }

    #[tokio::test]
    async fn advanced_analytics_aggregates_confirmed_music_in_profile_and_range() {
        let pool = memory_db().await;
        migrate(&pool).await.unwrap();
        sqlx::query("INSERT INTO profiles(id,name) VALUES('p','Local'),('q','Other')")
            .execute(&pool)
            .await
            .unwrap();
        import_history(&pool,"p","analytics.json",br#"[{"ts":"2024-01-02T03:04:05Z","ms_played":120000,"skipped":true,"platform":"Android","spotify_track_uri":"spotify:track:x","master_metadata_track_name":"X"},{"ts":"2024-01-02T03:10:05Z","ms_played":180000,"skipped":false,"platform":"Android","spotify_track_uri":"spotify:track:x","master_metadata_track_name":"X"},{"ts":"2024-02-02T03:10:05Z","ms_played":90000,"skipped":false,"platform":"Web Player","spotify_track_uri":"spotify:track:y","master_metadata_track_name":"Y"}]"#).await.unwrap();
        import_history(
            &pool,
            "q",
            "other.json",
            br#"[{"ts":"2024-01-02T03:04:05Z","ms_played":60000,"platform":"iOS","spotify_track_uri":"spotify:track:z","master_metadata_track_name":"Z"}]"#,
        )
        .await
        .unwrap();
        let result = advanced_analytics(&pool, "p", "2024-01-02T00:00:00Z", "2024-01-03T00:00:00Z")
            .await
            .unwrap();
        assert_eq!(
            (
                result.total_ms,
                result.average_daily_ms,
                result.previous_period_ms,
                result.skip_rate_percent
            ),
            (300_000, 300_000, 0, 50)
        );
        assert_eq!(
            result.by_hour,
            vec![AnalyticsBucket {
                label: "03".into(),
                plays: 2,
                listening_ms: 300_000
            }]
        );
        assert_eq!(
            result.by_weekday,
            vec![AnalyticsBucket {
                label: "2".into(),
                plays: 2,
                listening_ms: 300_000
            }]
        );
        assert_eq!(
            result.by_platform,
            vec![AnalyticsBucket {
                label: "Android".into(),
                plays: 2,
                listening_ms: 300_000
            }]
        );
        assert_eq!(result.by_weekday_hour.len(), 1);
        assert_eq!(result.track_rank_trends.len(), 1);
        assert_eq!(result.track_rank_trends[0].current_rank, Some(1));
        assert_eq!(result.track_rank_trends[0].previous_rank, None);
    }

    #[tokio::test]
    async fn replay_summary_selects_lifetime_year_and_month_and_scopes_profile() {
        let pool = memory_db().await;
        migrate(&pool).await.unwrap();
        sqlx::query("INSERT INTO profiles(id,name) VALUES('p','Local'),('q','Other')")
            .execute(&pool)
            .await
            .unwrap();
        let rows = br#"[{"ts":"2024-01-15T03:04:05Z","ms_played":120000,"skipped":true,"spotify_track_uri":"spotify:track:x","master_metadata_track_name":"X"},{"ts":"2024-02-15T03:04:05Z","ms_played":180000,"spotify_track_uri":"spotify:track:y","master_metadata_track_name":"Y"}]"#;
        import_history(&pool, "p", "replay.json", rows)
            .await
            .unwrap();
        let jan = replay_summary(&pool, "p", "month", Some(2024), Some(1))
            .await
            .unwrap();
        assert_eq!(
            (
                jan.total_ms,
                jan.play_count,
                jan.skipped_count,
                jan.track_count,
                jan.top_track.as_deref()
            ),
            (120000, 1, 1, 1, Some("X"))
        );
        let year = replay_summary(&pool, "p", "year", Some(2024), None)
            .await
            .unwrap();
        assert_eq!(
            (year.total_ms, year.play_count, year.track_count),
            (300000, 2, 2)
        );
        let life_other = replay_summary(&pool, "q", "lifetime", None, None)
            .await
            .unwrap();
        assert_eq!(life_other.play_count, 0);
        assert!(
            replay_summary(&pool, "p", "month", Some(2024), Some(13))
                .await
                .is_err()
        );
    }
    #[tokio::test]
    async fn notifications_are_profile_scoped_bounded_idempotent_and_mutable() {
        let pool = memory_db().await;
        migrate(&pool).await.unwrap();
        create_profile(&pool, "p", "Primary").await.unwrap();
        create_profile(&pool, "q", "Secondary").await.unwrap();
        create_notification(
            &pool,
            "p",
            "import",
            "Import complete",
            "Added 3 records",
            Some("history"),
            Some("import:1"),
        )
        .await
        .unwrap();
        create_notification(
            &pool,
            "p",
            "import",
            "Import complete",
            "Added 2 records",
            Some("history"),
            Some("import:1"),
        )
        .await
        .unwrap();
        create_notification(
            &pool,
            "q",
            "backup",
            "Backup complete",
            "Saved archive",
            Some("settings"),
            Some("backup:1"),
        )
        .await
        .unwrap();

        let primary = list_notifications(&pool, "p").await.unwrap();
        assert_eq!(primary.len(), 1);
        assert_eq!(primary[0].message, "Added 2 records");
        assert_eq!(unread_notification_count(&pool, "p").await.unwrap(), 1);
        assert_eq!(unread_notification_count(&pool, "q").await.unwrap(), 1);
        set_notification_read(&pool, "p", primary.first().map(|n| n.id.as_str()))
            .await
            .unwrap();
        assert_eq!(unread_notification_count(&pool, "p").await.unwrap(), 0);
        delete_notifications(&pool, "p", None).await.unwrap();
        assert!(list_notifications(&pool, "p").await.unwrap().is_empty());
        assert_eq!(list_notifications(&pool, "q").await.unwrap().len(), 1);

        for index in 0..105 {
            create_notification(
                &pool,
                "p",
                "backup",
                "Backup complete",
                "Saved archive",
                Some("settings"),
                Some(&format!("backup:{index}")),
            )
            .await
            .unwrap();
        }
        let retained = list_notifications(&pool, "p").await.unwrap();
        assert_eq!(retained.len(), 100);
        assert_eq!(unread_notification_count(&pool, "p").await.unwrap(), 100);
    }
}
