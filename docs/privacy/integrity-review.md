# Import and integrity review

## Profile integrity

The Settings integrity panel reports profile-scoped CONFIRMED, ESTIMATED, RECONCILED, and CONFLICTED stream counts, suspected repeated fingerprints, missing titles, unknown media types, the database file size, and the available listening-date range. These are review signals; repeated fingerprints are not automatically deleted because identical plays can be legitimate. SQLite's integrity check is global to the local database. A successful manual check records its timestamp in `app_settings`.

## Reconciliation review

The review lists up to 100 unresolved POSSIBLE_MATCH, CONFLICT, and UNMATCHED outcomes, prioritizing conflicts. MATCHED outcomes are omitted because the official imported record has already replaced the estimated count in confirmed analytics. This screen does not offer destructive manual reconciliation: source records and match evidence must remain intact until an explicit correction workflow can preview its effects and update rollups transactionally.

## Import recovery

Import file rows retain source name, completion time, batch status, total, inserted, duplicate, reconciled, and error counts, plus row-level error messages. Users can remove a source with provenance-aware deletion. To retry a file, select the original file again in the import flow; content hashes skip already completed imports. Long-running operations expose progress, cancellation, and errors through the job manager. A retryable job is restarted by submitting the original operation again, not by replaying arbitrary stored SQL state.

Statistics can be rebuilt after previewing the profile's record totals and confirming the action. Rebuild regenerates derived analytics rollups transactionally; it does not alter imported listening records or reconcile estimates.

## Export and backup scope

Current JSON and CSV export actions export the selected profile's history. They do not apply the visible history filters or select individual fields. Full backups preserve database settings and provenance, but never include Spotify credentials. Automatic backup scheduling and opening the storage folder are not enabled by this review panel.
