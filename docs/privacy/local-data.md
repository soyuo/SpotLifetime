# Local data and privacy

SpotLifetime keeps profiles, imported records, catalog metadata, and import provenance in its SQLite database. On Windows, the database is `spotlifetime.sqlite` in Tauri?s application data directory for `kr.soyuo.spotlifetime` (under `%APPDATA%`). The database is not uploaded. During migration from the previous package identity, the first launch copies an existing database from `%APPDATA%\com.spotlifetime.app` with SQLite backup and keeps the original file. Spotify credentials are stored separately in Windows Credential Manager.

Profile export is available as JSON or UTF-8 CSV. CSV columns are stable and values containing commas, quotes, or line breaks use standard quote escaping. Folder import recursively considers regular `.json` files only, in sorted path order; unrelated file types and symlinks are not followed. Each file commits independently, so cancellation or a later invalid file does not roll back files already completed.

Use **Profiles & privacy** to create, rename, or delete a profile, export its records as JSON, and remove an imported file. Profile deletion removes that profile?s streams and import records and is disabled for the last remaining profile.

Removing an import file removes streams that have no remaining import provenance. A stream linked to another imported file is retained. Export writes only the chosen profile?s streams, with timestamps, duration, media details, source/status, and available playback flags; export output is written only to the path selected by the user.

Deleting a profile or imported file is permanent. A JSON export is a user-created local copy and is not automatically encrypted or deleted by the application.

## Full backup and restore

Settings provides a full `.zip` backup containing `manifest.json`, `database.sqlite`, and `settings.json`. The database is captured with SQLite's online backup API so WAL data is included consistently. The manifest records the backup and schema versions, app version, UTC creation time, SHA-256 hashes, profile count, and stream count. Spotify access and refresh tokens stay in Windows Credential Manager and are never included.

Restore checks the archive contents, hashes, database integrity, schema compatibility, and manifest counts before changing data. It replaces local tables in one SQLite transaction; if validation or a write fails, the existing database remains intact. Restore replaces all profiles and history on this device. Keep the backup file somewhere private; it contains listening history and is not encrypted.
# Configurable history exports

History exports can be limited to a profile, media type, and UTC half-open time range. The date picker treats the selected through-date as inclusive and converts it to the following UTC midnight for the exclusive database bound. JSON and CSV can include a selected allowlist of playback metadata fields and an optional filtered record-count/listening-time summary. Rows are fetched in bounded keyset pages of 500, so export memory use does not grow with the full history. Internal database IDs and credentials are never included. These are profile exports; history-page filters do not alter them.

## Automatic backups

Enable automatic backups in **Profiles & privacy** to save a verified full backup to a chosen local folder daily or weekly. Automatic backups are disabled by default and do not run merely because the app starts. The scheduler saves the next run time and reports the last successful run and most recent error. It retains at most 10 archives named spotlifetime-auto-backup-*.zip; older matching archives are removed after a new archive is verified. Choose a local folder with enough free space. Each archive contains the same listening history and settings as a manual full backup and is not encrypted. The job is visible in background job status and can be cancelled while it is running.

## Reconciliation review

The Data Integrity screen groups suspected duplicate fingerprints within the selected profile and shows their occurrence counts, first and last timestamps, source types, and imported-file provenance. A fingerprint match is a review signal; the app does not merge or delete repeated plays. Possible matches can be previewed with profile totals and the exact official and estimated record IDs. Confirming moves the estimated record to reconciled status and records the selected outcome in one transaction. Official imported records and provenance remain unchanged. Stale or cross-profile candidates are rejected.

## Appearance

Choose dark, light, or system appearance in onboarding or Settings. The selection is saved locally and applied across the application; system follows the operating system appearance preference while selected.

Appearance settings also save accent color, interface scale (80–125%), reduced motion, table density, album-cover placeholders, and the visibility and order of overview cards. Preferences are stored in the local application settings database and restored at startup. Reduced motion also honors the operating-system preference. Reset Appearance restores visual defaults without changing language, profiles, or listening data.

## Notifications

Import, reconciliation, manual and scheduled backup, tracker errors, and updater outcomes are stored locally per profile and shown in the notification center. Notifications are deduplicated by profile and event key; when a retried operation reaches a new outcome, the existing notification is refreshed and marked unread. The center shows at most 100 recent items per profile. Users can mark one or all items read, delete one item or clear the profile’s notifications, and open the related history or settings route. Notifications are part of the local database backup and are not sent to a service. Notification persistence failures do not change the result of the operation that produced them. Notification controls and known event titles follow the selected interface language; diagnostic details supplied by an operation may remain in the source language of the system or error.
