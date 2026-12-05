# Catalog and history workflows

Catalog queries are profile-scoped and return at most 100 records per request. Lifetime track, artist, and album totals use the confirmed-music rollups. A selected date range uses confirmed music rows and treats the start as inclusive and the end as exclusive UTC. Track rows include album, play count, listening time, average play duration, skip rate, first/last play dates, and a Spotify link only when the imported identity contains a Spotify track URI.

History is paged in deterministic timestamp and stream-ID order. Search, platform, UTC date boundaries, status, source provenance, and skipped state are applied in SQLite before pagination. Imported source provenance is read from the many-to-many import links; live tracker rows fall back to their recorded stream source. Missing shuffle, offline, skip, or catalog values remain unavailable instead of being inferred.

Track details show only metrics already stored in the local profile. The history action opens matching records by title, and source/status/playback flags remain visible in the record details. Export remains available from Settings as profile CSV or JSON; these actions export the selected profile rather than silently omitting records outside the current page.

History detail rows expose source provenance, playback flags, confirmation status, and the latest reconciliation outcome when a stream participates in Spotify history reconciliation. A missing outcome means no reconciliation record exists for that stream.

Catalog detail panels group stored values into Overview (play count and time), Activity (first/last play and listening days), Playback (average duration and skip rate), and History (open matching rows or inspect a selected stream). Missing metrics remain unknown rather than inferred.

CSV and JSON exports are profile-wide snapshots, even when launched from a library context action; history search filters do not narrow the exported file. List pages stay bounded to 100 records, so paging avoids mounting a million-row DOM.
