# 1M listening-history benchmark

## Dataset and method

`scripts/generate-benchmark-history.py` generated 1,000,000 deterministic extended-history records with seed 42. The JSON fixture is 290,787,604 bytes with SHA-256 `45F6632EA892005401E6BDE54EBB40CA65008EF07D17BE275C9C927C1632BAC5`. It contains 50,000 unique tracks.

The benchmark runs on Windows 11 Education with 16 logical CPUs and 15,825 MiB of memory. The SQLite test uses the application schema and importer. Import timing excludes fixture generation and file reading. Query measurements are five sequential samples against the persisted 1M-row database. The query run used the checked-in schema, with experimental indexes removed and `sqlite_stat1` cleared. These are one-run observations, not a repeatability claim.

## Results

| Operation | Samples (ms) | Median | Observed range | Roadmap target |
|---|---:|---:|---:|---:|
| 1M-record import | 333,712 | — | one run | UI remains responsive; not measured here |
| Profile statistics | 5,366; 3,596; 3,418; 3,401; 3,733 | 3,596 | 3,401–5,366 | cached dashboard ≤500 ms; cache behavior not measured |
| Advanced analytics, one-year range | 21,703; 17,344; 15,885; 15,403; 16,702 | 16,702 | 15,403–21,703 | cached dashboard ≤500 ms; cache behavior not measured |
| Track search for `Track 00001` | 1,588; 1,256; 1,261; 1,300; 1,375 | 1,300 | 1,256–1,588 | typical search ≤500 ms |
| Track page at offset 10,000 | 4,979; 2,505; 2,311; 2,330; 2,746 | 2,505 | 2,311–4,979 | library query ≤300 ms |
| Track page near the end, offset 49,900 | 3,840; 2,613; 2,599; 2,787; 2,330 | 2,613 | 2,330–3,840 | library query ≤300 ms |

The test measured SQLite pool connection and migration at 13 ms. That is a database-only startup measurement; it does not measure launching the desktop process or rendering the dashboard. It also does not measure page-transition latency, frame rate, or memory use.

The import path was optimized by caching media, artist, and album lookups within each import and reusing stream IDs during reconciliation. A separate 100K before/after pair measured 123,720 ms and 65,498 ms respectively, a 47% reduction in that pair. Parsing 100K rows took 1,234 ms, so database writes and catalog linking dominate. Neither comparison was repeated enough to claim a stable percentage.

## Follow-up and limitations

The 1M measurements miss the statistics, analytics, search, and library-query targets. The 1M import duration alone does not show whether the interface remains responsive. Full desktop startup, frame rate, memory, cached-dashboard behavior, and Windows Performance Recorder traces remain unmeasured. Windows Performance Recorder could not start because the host policy rejected system profiling (`Failed to enable the policy to profile system performance. Error code: 0xc5585011`).

Two covering-index layouts were tested only in the temporary benchmark database. They produced inconsistent query timings and building them on the existing 1M-row database added 18,834 ms to that run’s database startup, so those candidates were rejected. Issue #43 later inspected the library query plan and added a targeted partial index with aggregate-first track pagination; the index is built after app startup. Follow-up results appear below.

## Desktop startup spot-check (2026-12-05)

Five warm launches of the release executable used the same isolated Windows profile with an empty listening history. Each sample measured from process start until the app handled its documented `Ctrl+Q` shortcut; the shortcut was sent repeatedly while the window initialized so the endpoint reflects an interactive frontend, not just process creation. Samples were 2,925, 3,457, 2,245, 2,669, and 2,734 ms (median 2,734 ms; range 2,245–3,457 ms). The median is below the 3,000 ms target, while one sample exceeded it. This is a five-run warm-start spot-check, not a cold-start or tail-latency guarantee.

## Query optimization follow-up (2026-12-05)

The query-only benchmark was repeated in three separate Rust test processes against the same 1M-row database after adding the profile/media covering index and aggregate-first library queries. Each process ran five sequential samples per operation. The host remained Windows 11 Education with 16 logical CPUs and 15,825 MiB RAM. These are warm-database measurements; they do not represent cold-disk behavior.

| Operation | Process A (ms) | Process B (ms) | Process C (ms) | Median of 15 | Range | Target |
|---|---|---|---|---:|---:|---|
| Profile statistics | 7,156; 2,012; 1,595; 1,715; 1,674 | 2,277; 2,469; 3,605; 3,507; 1,620 | 1,363; 2,179; 1,897; 1,707; 2,617 | 2,012 | 1,363–7,156 | cached dashboard ≤500 ms |
| Advanced analytics, one-year range | 8,493; 8,829; 8,056; 7,675; 7,304 | 9,501; 8,937; 10,142; 8,539; 8,959 | 7,664; 11,148; 9,284; 8,469; 8,028 | 8,539 | 7,304–11,148 | cached dashboard ≤500 ms |
| Track search for `Track 00001` | 22; 11; 14; 12; 12 | 22; 24; 11; 12; 12 | 11; 15; 12; 16; 12 | 12 | 11–24 | ≤500 ms |
| Track page at offset 10,000 | 220; 189; 261; 186; 193 | 410; 506; 230; 201; 220 | 194; 281; 213; 296; 202 | 220 | 186–506 | ≤300 ms |
| Track page at offset 49,900 | 214; 203; 261; 215; 208 | 448; 508; 270; 212; 242 | 229; 295; 228; 333; 210 | 229 | 203–508 | ≤300 ms |

The backend cache-miss statistics and analytics queries still exceed 500 ms. The UI's React Query cache had no freshness window, so returning to an analytics view immediately repeated the expensive IPC query. The app now keeps query results fresh for five minutes and retains inactive entries for 30 minutes; local history deletion, profile deletion, and backup restore invalidate the cache. The targeted query-cache test measured a cached analytics fetch at 0.04 ms and confirmed invalidation causes a new fetch. This verifies a cache hit, not the first uncached dashboard load.

The 1M database open/migration samples were 24, 5, and 4 ms (median 5 ms). A consistent snapshot of a v5 database with 1M streams measured the new covering-index build at 958 ms after database setup (4 ms). Tauri starts that index build asynchronously after managing the pool; the first library query waits for it only if it arrives before the build finishes. These are database measurements, not full application startup measurements.

Search met its target in all 15 samples. Page medians met the 300 ms target, but individual samples reached 506 ms and 508 ms, so tail behavior remains above target. The expensive uncached statistics and advanced analytics paths also remain open performance work.

## Aggregate correctness follow-up

A targeted regression test added after the first report found that `listening_statistics` joined stream rows directly to artist credits. A single 40,000 ms play with two credited artists was therefore reported as 80,000 ms, two records, and two valid streams. The query now aggregates stream totals before counting artist credits; the regression test verifies 40,000 ms, one record, one valid stream, and two unique artists.

The corrected query was measured in three separate query-only test processes against the same persisted one-million-stream database. Each process took five sequential samples; the database and library index were already present, and the benchmark did not import records. These are warm-cache process measurements, not cold-disk measurements.

| Operation | Process 1 (ms) | Process 2 (ms) | Process 3 (ms) | Pooled median | Pooled range |
|---|---|---|---|---:|---:|
| Profile statistics | 2,282; 3,177; 5,326; 2,752; 2,854 | 2,467; 2,502; 2,655; 2,490; 3,100 | 2,741; 2,504; 2,648; 2,495; 2,549 | 2,648 | 2,282–5,326 |
| Advanced analytics | 6,648; 8,694; 10,900; 8,323; 7,954 | 7,617; 7,003; 7,014; 8,051; 7,553 | 7,195; 7,800; 7,055; 6,884; 6,917 | 7,553 | 6,648–10,900 |
| Track search | 11; 13; 12; 13; 12 | 12; 11; 12; 12; 10 | 12; 13; 10; 10; 11 | 12 | 10–13 |
| Track page at offset 10,000 | 190; 266; 224; 223; 205 | 186; 179; 176; 187; 182 | 183; 232; 181; 174; 184 | 186 | 174–266 |
| Track page at offset 49,900 | 193; 333; 241; 246; 215 | 204; 195; 181; 213; 199 | 201; 235; 195; 192; 200 | 201 | 181–333 |

Database open/migration was 3 ms in each process; the already-created library index took 0 ms. The corrected stream totals still miss the 500 ms dashboard budget on a cache miss, while search and the median page query remain within their targets. The first-open index build and cold analytics query remain tracked as follow-up work in issue #45.

## One-pass analytics follow-up

`advanced_analytics` now streams the selected previous and current periods once, then builds totals, skip rate, hour/weekday/platform/heatmap buckets, and both top-track rankings in the backend. `listening_statistics` marks its shared profile-stream CTE `MATERIALIZED` so SQLite does not rescan the base stream query for artist and album totals.

The query-only benchmark was repeated in three independent processes against the same persisted 1M-row database. Each process took five samples. The library index already existed, no records were imported, and the database and OS file cache were warm.

| Operation | Process 1 (ms) | Process 2 (ms) | Process 3 (ms) | Pooled median | Pooled range |
|---|---|---|---|---:|---:|
| Profile statistics | 1,715; 1,694; 2,034; 1,921; 1,861 | 1,957; 2,276; 1,800; 1,921; 1,858 | 2,059; 1,783; 2,244; 2,425; 1,775 | 1,921 | 1,694–2,425 |
| Advanced analytics | 4,841; 5,147; 6,573; 6,363; 6,399 | 7,369; 6,185; 6,220; 6,091; 7,215 | 6,352; 6,599; 7,561; 7,323; 6,180 | 6,363 | 4,841–7,561 |
| Track search | 10; 11; 12; 12; 13 | 16; 12; 12; 13; 13 | 13; 14; 13; 12; 12 | 12 | 10–16 |
| Track page at offset 10,000 | 174; 191; 219; 194; 212 | 283; 208; 209; 209; 232 | 190; 231; 236; 203; 198 | 209 | 174–283 |
| Track page at offset 49,900 | 185; 206; 236; 207; 221 | 281; 221; 218; 218; 256 | 199; 238; 241; 220; 217 | 220 | 185–281 |

Database open/migration took 5, 5, and 3 ms; the existing library index took 0 ms in all three processes. Compared with the earlier three-process query-only run, pooled advanced-analytics median fell from 8,539 ms to 6,363 ms; profile statistics changed from 2,012 ms to 1,921 ms. This is a warm-cache observation, not a cold-disk or desktop-startup result. The 500 ms aggregate target remains unmet, so the UI's in-memory cache continues to provide fast repeat navigation while cold aggregate work remains a follow-up.

## Persistent monthly analytics rollups (2026-12-05)

The remaining scans were caused by aggregating one million stream rows for each cold statistics or annual analytics query. Schema v7 now maintains profile-scoped confirmed-music summaries by month and media, plus compact month-pattern buckets. Imports and source-file deletion rebuild these summaries in the same transaction as the underlying data change. A background startup task builds them for existing profiles, leaving database open/migration independent of the one-time rollup cost. Statistics also reads estimated streams separately so those records remain visible in play counts without entering confirmed listening totals. Arbitrary analytics ranges retain the raw-query path; exact monthly rollups are used only for full-month coverage, with partial-period edges added from source rows.

Three independent query-only processes each ran five samples against the same persisted one-million-stream profile. The OS/database caches and v7 rollups were warm; the first rollup build is reported separately and is not represented as query latency.

| Operation | Pooled median | Pooled range |
|---|---:|---:|
| Profile statistics | 74 ms | 69–85 ms |
| Annual advanced analytics | 280 ms | 258–326 ms |
| Track search | 10 ms | not retained in this run summary |
| Track page at offset 10,000 | 165 ms | not retained in this run summary |
| Track page at offset 49,900 | 188 ms | not retained in this run summary |

Database open/migration took 3–5 ms. The async library-index check/build took 243 ms in the first process and 0 ms in the next two. Building the analytics rollups for the first time took 11,740 ms; already-built rollups were checked in 1 ms. The full profile summary, including valid-stream counts, builds in the background and is refreshed transactionally after imports and import-file deletion. These figures meet the 500 ms query target for the measured workload after rollups exist. They do not measure cold-disk behavior, app window startup, UI responsiveness during the one-time background build, or arbitrary date ranges; those remain separate quality checks.
