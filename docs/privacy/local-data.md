# Local data and privacy

SpotLifetime keeps profiles, imported records, catalog metadata, and import provenance in its SQLite database. On Windows, the database is `spotlifetime.sqlite` in Tauri?s application data directory for `com.spotlifetime.app` (under `%APPDATA%`). The database is not uploaded. Spotify credentials are stored separately in Windows Credential Manager.

Use **Profiles & privacy** to create, rename, or delete a profile, export its records as JSON, and remove an imported file. Profile deletion removes that profile?s streams and import records and is disabled for the last remaining profile.

Removing an import file removes streams that have no remaining import provenance. A stream linked to another imported file is retained. Export writes only the chosen profile?s streams, with timestamps, duration, media details, source/status, and available playback flags; export output is written only to the path selected by the user.

Deleting a profile or imported file is permanent. A JSON export is a user-created local copy and is not automatically encrypted or deleted by the application.
