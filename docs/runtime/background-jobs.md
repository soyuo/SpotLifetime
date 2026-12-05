# Background jobs

Imports, backup creation and restore, integrity checks, profile deletion, and imported-file deletion register a local job ID. Job snapshots report queued, running, completed, failed, or cancelled status; progress; the failure cause; retry eligibility; and whether cancellation is available. Import cancellation is cooperative between records or files. A cancelled active file rolls back, while previously completed folder files remain committed.

Database-changing jobs share one semaphore permit so imports, restores, and deletions cannot race profile data or analytics rollups. A failed operation can be retried by submitting it again with a new job ID. The `get_background_job` command retrieves a snapshot. Queued work is rejected when shutdown begins; SQLite transaction recovery handles interrupted active writes at next launch.

Folder enumeration and archive assembly and JSON parsing run on blocking workers. File reads and writes use Tokio filesystem APIs.
