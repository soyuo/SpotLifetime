use serde::Serialize;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Instant,
};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JobSnapshot {
    pub id: String,
    pub kind: String,
    pub status: String,
    pub completed: u64,
    pub total: Option<u64>,
    pub message: Option<String>,
    pub error: Option<String>,
    pub retryable: bool,
    pub cancellable: bool,
}

struct JobRecord {
    snapshot: JobSnapshot,
    cancelled: bool,
    updated_at: Instant,
}

#[derive(Clone)]
pub struct JobManager {
    jobs: Arc<Mutex<HashMap<String, JobRecord>>>,
    permits: Arc<Semaphore>,
}

#[cfg(test)]
mod tests {
    use super::JobManager;

    #[tokio::test]
    async fn jobs_track_progress_cancellation_and_terminal_errors() {
        let manager = JobManager::default();
        let permit = manager.start("job-1", "import").await.unwrap();
        manager.progress("job-1", 2, Some(5), Some("Reading file".into()));
        assert_eq!(manager.get("job-1").unwrap().unwrap().completed, 2);
        assert!(manager.cancel("job-1").unwrap());
        assert!(manager.is_cancelled("job-1"));
        manager.finish("job-1", &Err("cancelled".into()));
        drop(permit);
        let snapshot = manager.get("job-1").unwrap().unwrap();
        assert_eq!(snapshot.status, "cancelled");
        assert_eq!(snapshot.error.as_deref(), Some("cancelled"));
        assert!(!snapshot.cancellable);
    }

    #[tokio::test]
    async fn failed_jobs_retain_failure_cause_and_retryability() {
        let manager = JobManager::default();
        let permit = manager.start("job-2", "backup").await.unwrap();
        manager.finish("job-2", &Err("disk full".into()));
        drop(permit);
        let snapshot = manager.get("job-2").unwrap().unwrap();
        assert_eq!(snapshot.status, "failed");
        assert_eq!(snapshot.error.as_deref(), Some("disk full"));
        assert!(snapshot.retryable);
    }

    #[tokio::test]
    async fn conflicting_database_jobs_wait_for_the_active_job() {
        let manager = std::sync::Arc::new(JobManager::default());
        let permit = manager.start("first", "import").await.unwrap();
        let queued_manager = manager.clone();
        let second =
            tokio::spawn(async move { queued_manager.start("second", "restore").await.unwrap() });
        tokio::task::yield_now().await;
        assert_eq!(manager.get("second").unwrap().unwrap().status, "queued");
        drop(permit);
        let second_permit = second.await.unwrap();
        assert_eq!(manager.get("second").unwrap().unwrap().status, "running");
        drop(second_permit);
    }

    #[tokio::test]
    async fn shutdown_rejects_new_jobs() {
        let manager = JobManager::default();
        manager.shutdown();
        assert!(manager.start("after-shutdown", "import").await.is_err());
        let snapshot = manager.get("after-shutdown").unwrap().unwrap();
        assert_eq!(snapshot.status, "cancelled");
        assert_eq!(
            snapshot.error.as_deref(),
            Some("Application is shutting down")
        );
    }
}

impl Default for JobManager {
    fn default() -> Self {
        Self {
            jobs: Arc::new(Mutex::new(HashMap::new())),
            permits: Arc::new(Semaphore::new(1)),
        }
    }
}

impl JobManager {
    pub async fn start(&self, id: &str, kind: &str) -> Result<OwnedSemaphorePermit, String> {
        if id.is_empty() {
            return Err("Job ID is required".into());
        }
        {
            let mut jobs = self.jobs.lock().map_err(|e| e.to_string())?;
            if jobs.get(id).is_some_and(|job| {
                job.snapshot.status == "queued" || job.snapshot.status == "running"
            }) {
                return Err("Job ID is already active".into());
            }
            jobs.insert(
                id.to_owned(),
                JobRecord {
                    snapshot: JobSnapshot {
                        id: id.into(),
                        kind: kind.into(),
                        status: "queued".into(),
                        completed: 0,
                        total: None,
                        message: None,
                        error: None,
                        retryable: false,
                        cancellable: true,
                    },
                    cancelled: false,
                    updated_at: Instant::now(),
                },
            );
        }
        let permit = self.permits.clone().acquire_owned().await.map_err(|e| {
            if let Ok(mut jobs) = self.jobs.lock() {
                if let Some(job) = jobs.get_mut(id) {
                    job.snapshot.status = "cancelled".into();
                    job.snapshot.cancellable = false;
                    job.snapshot.error = Some("Application is shutting down".into());
                }
            }
            e.to_string()
        })?;
        if let Ok(mut jobs) = self.jobs.lock() {
            if let Some(job) = jobs.get_mut(id) {
                job.snapshot.status = "running".into();
                job.updated_at = Instant::now();
            }
        }
        Ok(permit)
    }

    pub fn shutdown(&self) {
        self.permits.close();
        if let Ok(mut jobs) = self.jobs.lock() {
            for job in jobs
                .values_mut()
                .filter(|job| job.snapshot.status == "queued")
            {
                job.cancelled = true;
                job.snapshot.status = "cancelled".into();
                job.snapshot.cancellable = false;
                job.snapshot.error = Some("Application is shutting down".into());
                job.updated_at = Instant::now();
            }
        }
    }

    pub fn is_cancelled(&self, id: &str) -> bool {
        self.jobs
            .lock()
            .ok()
            .and_then(|jobs| jobs.get(id).map(|job| job.cancelled))
            .unwrap_or(true)
    }
    pub fn cancel(&self, id: &str) -> Result<bool, String> {
        let mut jobs = self.jobs.lock().map_err(|e| e.to_string())?;
        let Some(job) = jobs.get_mut(id) else {
            return Ok(false);
        };
        if job.snapshot.status != "running" && job.snapshot.status != "queued" {
            return Ok(false);
        }
        job.cancelled = true;
        job.updated_at = Instant::now();
        Ok(true)
    }
    pub fn progress(&self, id: &str, completed: u64, total: Option<u64>, message: Option<String>) {
        if let Ok(mut jobs) = self.jobs.lock() {
            if let Some(job) = jobs.get_mut(id) {
                job.snapshot.completed = completed;
                job.snapshot.total = total;
                job.snapshot.message = message;
                job.updated_at = Instant::now();
            }
        }
    }
    pub fn finish(&self, id: &str, result: &Result<(), String>) {
        if let Ok(mut jobs) = self.jobs.lock() {
            if let Some(job) = jobs.get_mut(id) {
                job.snapshot.status = if job.cancelled {
                    "cancelled"
                } else if result.is_ok() {
                    "completed"
                } else {
                    "failed"
                }
                .into();
                job.snapshot.error = result.as_ref().err().cloned();
                job.snapshot.retryable = result.is_err() && !job.cancelled;
                job.snapshot.cancellable = false;
                job.updated_at = Instant::now();
            }
        }
    }
    pub fn get(&self, id: &str) -> Result<Option<JobSnapshot>, String> {
        Ok(self
            .jobs
            .lock()
            .map_err(|e| e.to_string())?
            .get(id)
            .map(|job| job.snapshot.clone()))
    }
}
