use crate::{backup, database, jobs::JobManager};
use serde::Serialize;
use sqlx::SqlitePool;
use std::{
    path::{Path, PathBuf},
    time::Duration,
};
use tauri::AppHandle;
use tauri_plugin_opener::OpenerExt;
use time::{Duration as TimeDuration, OffsetDateTime, format_description::well_known::Rfc3339};
use tokio::time::MissedTickBehavior;

const RETAINED_BACKUPS: usize = 10;
const PREFIX: &str = "spotlifetime-auto-backup-";

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutomaticBackupStatus {
    enabled: bool,
    cadence: String,
    directory: String,
    last_success_at: Option<String>,
    next_run_at: Option<String>,
    last_error: Option<String>,
    active_job_id: Option<String>,
}

#[derive(Clone, Copy)]
enum Cadence {
    Daily,
    Weekly,
}

impl Cadence {
    fn parse(value: &str) -> Result<Self, String> {
        match value {
            "daily" => Ok(Self::Daily),
            "weekly" => Ok(Self::Weekly),
            _ => Err("Choose a supported backup cadence".into()),
        }
    }

    fn interval(self) -> TimeDuration {
        match self {
            Self::Daily => TimeDuration::days(1),
            Self::Weekly => TimeDuration::days(7),
        }
    }
}

fn timestamp(value: OffsetDateTime) -> Result<String, String> {
    value.format(&Rfc3339).map_err(|error| error.to_string())
}

fn parse_timestamp(value: Option<&String>) -> Option<OffsetDateTime> {
    value.and_then(|value| OffsetDateTime::parse(value, &Rfc3339).ok())
}

async fn values(pool: &SqlitePool) -> Result<std::collections::HashMap<String, String>, String> {
    sqlx::query_as::<_, (String, String)>(
        "SELECT key,value FROM app_settings WHERE key LIKE 'automatic-backup-%'",
    )
    .fetch_all(pool)
    .await
    .map(|rows| rows.into_iter().collect())
    .map_err(|error| error.to_string())
}

pub async fn status(pool: &SqlitePool) -> Result<AutomaticBackupStatus, String> {
    let settings = values(pool).await?;
    Ok(AutomaticBackupStatus {
        enabled: settings
            .get("automatic-backup-enabled")
            .is_some_and(|value| value == "true"),
        cadence: settings
            .get("automatic-backup-cadence")
            .cloned()
            .unwrap_or_else(|| "daily".into()),
        directory: settings
            .get("automatic-backup-directory")
            .cloned()
            .unwrap_or_default(),
        last_success_at: settings.get("automatic-backup-last-success-at").cloned(),
        next_run_at: settings.get("automatic-backup-next-run-at").cloned(),
        last_error: settings.get("automatic-backup-last-error").cloned(),
        active_job_id: settings.get("automatic-backup-active-job-id").cloned(),
    })
}

pub async fn configure(
    pool: &SqlitePool,
    enabled: bool,
    cadence: &str,
    directory: &str,
    profile_id: &str,
) -> Result<AutomaticBackupStatus, String> {
    let cadence = Cadence::parse(cadence)?;
    let directory = if enabled {
        let path = Path::new(directory);
        if !path.is_absolute() || !path.is_dir() {
            return Err("Choose an existing local backup folder".into());
        }
        #[cfg(windows)]
        if path.to_string_lossy().starts_with("\\\\") {
            return Err("Automatic backups require a local folder".into());
        }
        path.canonicalize()
            .map_err(|error| error.to_string())?
            .to_string_lossy()
            .into_owned()
    } else {
        directory.to_owned()
    };
    let now = OffsetDateTime::now_utc();
    let next_run = if enabled {
        Some(timestamp(now + cadence.interval())?)
    } else {
        None
    };
    let mut transaction = pool.begin().await.map_err(|error| error.to_string())?;
    for (key, value) in [
        ("automatic-backup-enabled", enabled.to_string()),
        (
            "automatic-backup-cadence",
            match cadence {
                Cadence::Daily => "daily",
                Cadence::Weekly => "weekly",
            }
            .to_owned(),
        ),
        ("automatic-backup-directory", directory),
        ("automatic-backup-profile-id", profile_id.to_owned()),
    ] {
        sqlx::query("INSERT INTO app_settings(key,value) VALUES(?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value,updated_at=CURRENT_TIMESTAMP")
            .bind(key).bind(value).execute(&mut *transaction).await.map_err(|error| error.to_string())?;
    }
    if let Some(next_run) = next_run {
        sqlx::query("INSERT INTO app_settings(key,value) VALUES('automatic-backup-next-run-at',?) ON CONFLICT(key) DO UPDATE SET value=excluded.value,updated_at=CURRENT_TIMESTAMP")
            .bind(next_run).execute(&mut *transaction).await.map_err(|error| error.to_string())?;
        sqlx::query("DELETE FROM app_settings WHERE key='automatic-backup-last-error'")
            .execute(&mut *transaction)
            .await
            .map_err(|error| error.to_string())?;
    } else {
        sqlx::query("DELETE FROM app_settings WHERE key IN ('automatic-backup-next-run-at','automatic-backup-last-error')")
            .execute(&mut *transaction).await.map_err(|error| error.to_string())?;
    }
    transaction
        .commit()
        .await
        .map_err(|error| error.to_string())?;
    status(pool).await
}

async fn update_run_state(
    pool: &SqlitePool,
    result: &Result<(), String>,
    next_run: &str,
) -> Result<(), String> {
    let mut transaction = pool.begin().await.map_err(|error| error.to_string())?;
    sqlx::query("INSERT INTO app_settings(key,value) VALUES('automatic-backup-next-run-at',?) ON CONFLICT(key) DO UPDATE SET value=excluded.value,updated_at=CURRENT_TIMESTAMP")
        .bind(next_run).execute(&mut *transaction).await.map_err(|error| error.to_string())?;
    if let Err(error) = result {
        sqlx::query("INSERT INTO app_settings(key,value) VALUES('automatic-backup-last-error',?) ON CONFLICT(key) DO UPDATE SET value=excluded.value,updated_at=CURRENT_TIMESTAMP")
            .bind(error).execute(&mut *transaction).await.map_err(|db_error| db_error.to_string())?;
    } else {
        let completed_at = timestamp(OffsetDateTime::now_utc())?;
        sqlx::query("INSERT INTO app_settings(key,value) VALUES('automatic-backup-last-success-at',?) ON CONFLICT(key) DO UPDATE SET value=excluded.value,updated_at=CURRENT_TIMESTAMP")
            .bind(completed_at).execute(&mut *transaction).await.map_err(|error| error.to_string())?;
        sqlx::query("DELETE FROM app_settings WHERE key='automatic-backup-last-error'")
            .execute(&mut *transaction)
            .await
            .map_err(|error| error.to_string())?;
    }
    transaction
        .commit()
        .await
        .map_err(|error| error.to_string())
}

fn prune_old_backups(directory: &Path) -> Result<(), String> {
    let mut backups = std::fs::read_dir(directory)
        .map_err(|error| error.to_string())?
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let path = entry.path();
            let name = path.file_name()?.to_str()?;
            (name.starts_with(PREFIX)
                && path.extension().is_some_and(|extension| extension == "zip"))
            .then(|| {
                entry
                    .metadata()
                    .ok()
                    .map(|metadata| (path, metadata.modified().ok()))
            })
            .flatten()
        })
        .collect::<Vec<_>>();
    backups.sort_by(|left, right| right.1.cmp(&left.1));
    for (path, _) in backups.into_iter().skip(RETAINED_BACKUPS) {
        std::fs::remove_file(path).map_err(|error| error.to_string())?;
    }
    Ok(())
}

async fn create_scheduled_backup(
    pool: SqlitePool,
    database_path: PathBuf,
    jobs: JobManager,
    job_id: String,
) {
    let Ok(_permit) = jobs.start(&job_id, "automatic-backup").await else {
        return;
    };
    let result = async {
        if jobs.is_cancelled(&job_id) {
            return Err("Automatic backup was cancelled".into());
        }
        let status = status(&pool).await?;
        if !status.enabled {
            return Err("Automatic backups are disabled".into());
        }
        let directory = PathBuf::from(&status.directory);
        if !directory.is_dir() {
            return Err("The configured backup folder is unavailable".into());
        }
        let settings = database::read_app_settings(&pool).await?;
        let settings = serde_json::to_string(&settings).map_err(|error| error.to_string())?;
        jobs.progress(
            &job_id,
            1,
            Some(3),
            Some("Creating a consistent snapshot".into()),
        );
        let source = database_path.clone();
        let archive = tokio::task::spawn_blocking(move || backup::create(&source, &settings))
            .await
            .map_err(|error| error.to_string())??;
        backup::validate(&archive)?;
        if jobs.is_cancelled(&job_id) {
            return Err("Automatic backup was cancelled".into());
        }
        let created_at = timestamp(OffsetDateTime::now_utc())?.replace(':', "-");
        let target = directory.join(format!("{PREFIX}{created_at}.zip"));
        let temporary = tempfile::Builder::new()
            .prefix(".spotlifetime-backup-")
            .suffix(".tmp")
            .tempfile_in(&directory)
            .map_err(|error| error.to_string())?;
        tokio::fs::write(temporary.path(), archive)
            .await
            .map_err(|error| error.to_string())?;
        if jobs.is_cancelled(&job_id) {
            return Err("Automatic backup was cancelled".into());
        }
        temporary
            .persist(&target)
            .map_err(|error| error.error.to_string())?;
        jobs.progress(
            &job_id,
            2,
            Some(3),
            Some("Applying backup retention".into()),
        );
        prune_old_backups(&directory)?;
        jobs.progress(&job_id, 3, Some(3), Some("Backup verified".into()));
        Ok(())
    }
    .await;
    let next_run = status(&pool)
        .await
        .ok()
        .and_then(|status| Cadence::parse(&status.cadence).ok())
        .and_then(|cadence| timestamp(OffsetDateTime::now_utc() + cadence.interval()).ok());
    let result = match next_run {
        Some(next_run) => match update_run_state(&pool, &result, &next_run).await {
            Ok(()) => result,
            Err(error) => Err(match result {
                Ok(()) => error,
                Err(cause) => format!("{cause}; also failed to persist backup status: {error}"),
            }),
        },
        None => Err("Could not calculate the next automatic backup time".into()),
    };
    jobs.finish(&job_id, &result);
    if let Ok(settings) = values(&pool).await {
        if let Some(profile_id) = settings.get("automatic-backup-profile-id") {
            let (title, message) = match &result {
                Ok(()) => (
                    "Automatic backup complete",
                    "A verified local backup was saved.".to_owned(),
                ),
                Err(error) => ("Automatic backup failed", error.clone()),
            };
            let _ = database::create_notification(
                &pool,
                profile_id,
                "backup",
                title,
                &message,
                Some("settings"),
                Some(&job_id),
            )
            .await;
        }
    }
    let _ = sqlx::query(
        "DELETE FROM app_settings WHERE key='automatic-backup-active-job-id' AND value=?",
    )
    .bind(&job_id)
    .execute(&pool)
    .await;
}

pub fn start_scheduler(pool: SqlitePool, database_path: PathBuf, jobs: JobManager) {
    tauri::async_runtime::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(30));
        interval.set_missed_tick_behavior(MissedTickBehavior::Skip);
        let _ = sqlx::query("DELETE FROM app_settings WHERE key='automatic-backup-active-job-id'")
            .execute(&pool)
            .await;
        loop {
            interval.tick().await;
            let Ok(settings) = status(&pool).await else {
                continue;
            };
            if !settings.enabled {
                continue;
            }
            let due = parse_timestamp(settings.next_run_at.as_ref())
                .is_none_or(|next_run| next_run <= OffsetDateTime::now_utc());
            if !due {
                continue;
            }
            let Ok(cadence) = Cadence::parse(&settings.cadence) else {
                continue;
            };
            let Ok(next_run) = timestamp(OffsetDateTime::now_utc() + cadence.interval()) else {
                continue;
            };
            if sqlx::query("INSERT INTO app_settings(key,value) VALUES('automatic-backup-next-run-at',?) ON CONFLICT(key) DO UPDATE SET value=excluded.value,updated_at=CURRENT_TIMESTAMP")
                .bind(next_run).execute(&pool).await.is_err() {
                continue;
            }
            let task_pool = pool.clone();
            let task_path = database_path.clone();
            let task_jobs = jobs.clone();
            let job_id = format!("automatic-backup-{}", uuid::Uuid::new_v4());
            if sqlx::query("INSERT INTO app_settings(key,value) VALUES('automatic-backup-active-job-id',?) ON CONFLICT(key) DO UPDATE SET value=excluded.value,updated_at=CURRENT_TIMESTAMP")
                .bind(&job_id).execute(&pool).await.is_err() {
                continue;
            }
            tokio::spawn(async move {
                create_scheduled_backup(task_pool, task_path, task_jobs, job_id).await;
            });
        }
    });
}

#[tauri::command]
pub async fn get_automatic_backup_status(
    pool: tauri::State<'_, SqlitePool>,
) -> Result<AutomaticBackupStatus, String> {
    status(&pool).await
}

#[tauri::command]
pub async fn configure_automatic_backups(
    enabled: bool,
    cadence: String,
    directory: String,
    profile_id: String,
    pool: tauri::State<'_, SqlitePool>,
) -> Result<AutomaticBackupStatus, String> {
    configure(&pool, enabled, &cadence, &directory, &profile_id).await
}

#[tauri::command]
pub async fn open_automatic_backup_folder(
    app: AppHandle,
    pool: tauri::State<'_, SqlitePool>,
) -> Result<(), String> {
    let status = status(&pool).await?;
    let path = PathBuf::from(status.directory);
    if !path.is_dir() {
        return Err("The configured backup folder is unavailable".into());
    }
    app.opener()
        .open_path(path.to_string_lossy(), None::<&str>)
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::{Cadence, PREFIX, configure, create_scheduled_backup, prune_old_backups, status};
    use crate::{backup, database, jobs::JobManager};
    use std::fs;

    #[test]
    fn cadence_is_limited_to_daily_and_weekly_intervals() {
        assert_eq!(Cadence::parse("daily").unwrap().interval().whole_days(), 1);
        assert_eq!(Cadence::parse("weekly").unwrap().interval().whole_days(), 7);
        assert!(Cadence::parse("hourly").is_err());
    }

    #[tokio::test]
    async fn automatic_backups_are_disabled_until_explicitly_configured() {
        let root = tempfile::tempdir().unwrap();
        let pool = database::connect(&root.path().join("spotlifetime.sqlite"))
            .await
            .unwrap();
        let status = status(&pool).await.unwrap();
        assert!(!status.enabled);
        assert_eq!(status.cadence, "daily");
        assert!(status.directory.is_empty());
        assert!(status.next_run_at.is_none());
        pool.close().await;
    }

    #[test]
    fn retention_only_removes_old_automatic_archives() {
        let directory = tempfile::tempdir().unwrap();
        for index in 0..12 {
            fs::write(
                directory.path().join(format!("{PREFIX}{index:02}.zip")),
                b"zip",
            )
            .unwrap();
        }
        fs::write(directory.path().join("manual-backup.zip"), b"zip").unwrap();
        prune_old_backups(directory.path()).unwrap();
        let retained = fs::read_dir(directory.path()).unwrap().count();
        assert_eq!(retained, 11);
        assert!(directory.path().join("manual-backup.zip").exists());
    }

    #[tokio::test]
    async fn scheduled_backup_creates_verified_archive_and_persists_success() {
        let root = tempfile::tempdir().unwrap();
        let database_path = root.path().join("spotlifetime.sqlite");
        let pool = database::connect(&database_path).await.unwrap();
        sqlx::query("INSERT INTO profiles(id,name) VALUES('backup-profile','Preserved profile')")
            .execute(&pool)
            .await
            .unwrap();
        let folder = root.path().join("backups");
        fs::create_dir(&folder).unwrap();
        configure(
            &pool,
            true,
            "daily",
            folder.to_str().unwrap(),
            "backup-profile",
        )
        .await
        .unwrap();
        let jobs = JobManager::default();
        create_scheduled_backup(
            pool.clone(),
            database_path,
            jobs.clone(),
            "scheduled-test".into(),
        )
        .await;
        let status = status(&pool).await.unwrap();
        assert!(status.last_success_at.is_some());
        assert!(status.last_error.is_none());
        assert!(status.next_run_at.is_some());
        let archives = fs::read_dir(&folder)
            .unwrap()
            .filter_map(Result::ok)
            .filter(|entry| {
                entry
                    .path()
                    .extension()
                    .is_some_and(|extension| extension == "zip")
            })
            .count();
        assert_eq!(archives, 1);
        let archive_path = fs::read_dir(&folder)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let archive_bytes = fs::read(archive_path).unwrap();
        let (database_bytes, _) = backup::validate(&archive_bytes).unwrap();
        let restored_path = root.path().join("verified-restore.sqlite");
        fs::write(&restored_path, database_bytes).unwrap();
        let restored_pool = database::connect(&restored_path).await.unwrap();
        let restored_profile: String =
            sqlx::query_scalar("SELECT name FROM profiles WHERE id='backup-profile'")
                .fetch_one(&restored_pool)
                .await
                .unwrap();
        assert_eq!(restored_profile, "Preserved profile");
        restored_pool.close().await;
        let job = jobs.get("scheduled-test").unwrap().unwrap();
        assert_eq!(job.status, "completed");
        let notification_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM notifications WHERE profile_id='backup-profile' AND category='backup'")
            .fetch_one(&pool).await.unwrap();
        assert_eq!(notification_count, 1);
        pool.close().await;
    }

    #[tokio::test]
    async fn scheduled_backup_can_be_cancelled_while_waiting_for_job_permit() {
        let root = tempfile::tempdir().unwrap();
        let database_path = root.path().join("spotlifetime.sqlite");
        let pool = database::connect(&database_path).await.unwrap();
        sqlx::query("INSERT INTO profiles(id,name) VALUES('backup-profile','Backup profile')")
            .execute(&pool)
            .await
            .unwrap();
        let folder = root.path().join("backups");
        fs::create_dir(&folder).unwrap();
        configure(
            &pool,
            true,
            "daily",
            folder.to_str().unwrap(),
            "backup-profile",
        )
        .await
        .unwrap();
        let jobs = JobManager::default();
        let blocker = jobs.start("blocker", "test").await.unwrap();
        let task_pool = pool.clone();
        let task_path = database_path.clone();
        let task_jobs = jobs.clone();
        let task = tokio::spawn(async move {
            create_scheduled_backup(task_pool, task_path, task_jobs, "cancelled-backup".into())
                .await;
        });
        while jobs.get("cancelled-backup").unwrap().is_none() {
            tokio::task::yield_now().await;
        }
        assert!(jobs.cancel("cancelled-backup").unwrap());
        drop(blocker);
        task.await.unwrap();
        assert_eq!(
            jobs.get("cancelled-backup").unwrap().unwrap().status,
            "cancelled"
        );
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
        pool.close().await;
    }

    #[tokio::test]
    async fn scheduled_backup_failure_is_persisted_for_the_user() {
        let root = tempfile::tempdir().unwrap();
        let database_path = root.path().join("spotlifetime.sqlite");
        let pool = database::connect(&database_path).await.unwrap();
        sqlx::query("INSERT INTO profiles(id,name) VALUES('backup-profile','Backup profile')")
            .execute(&pool)
            .await
            .unwrap();
        let folder = root.path().join("backups");
        fs::create_dir(&folder).unwrap();
        configure(
            &pool,
            true,
            "daily",
            folder.to_str().unwrap(),
            "backup-profile",
        )
        .await
        .unwrap();
        fs::remove_dir(&folder).unwrap();
        let jobs = JobManager::default();
        create_scheduled_backup(
            pool.clone(),
            database_path,
            jobs.clone(),
            "failed-backup".into(),
        )
        .await;
        let status = status(&pool).await.unwrap();
        assert!(
            status
                .last_error
                .as_deref()
                .is_some_and(|error| error.contains("unavailable"))
        );
        assert_eq!(jobs.get("failed-backup").unwrap().unwrap().status, "failed");
        let notification_title: String = sqlx::query_scalar("SELECT title FROM notifications WHERE profile_id='backup-profile' AND category='backup'")
            .fetch_one(&pool).await.unwrap();
        assert_eq!(notification_title, "Automatic backup failed");
        pool.close().await;
    }
}
