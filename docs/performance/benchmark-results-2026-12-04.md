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

Two covering-index layouts were tested only in the temporary benchmark database. They produced inconsistent query timings and building them on the existing 1M-row database added 18,834 ms to that run’s database startup. They were not added to the application schema. A repeated plan-level investigation is needed before choosing a persistent index or pagination change.

## Desktop startup spot-check (2026-12-05)

Five warm launches of the release executable used the same isolated Windows profile with an empty listening history. Each sample measured from process start until the app handled its documented `Ctrl+Q` shortcut; the shortcut was sent repeatedly while the window initialized so the endpoint reflects an interactive frontend, not just process creation. Samples were 2,925, 3,457, 2,245, 2,669, and 2,734 ms (median 2,734 ms; range 2,245–3,457 ms). The median is below the 3,000 ms target, while one sample exceeded it. This is a five-run warm-start spot-check, not a cold-start or tail-latency guarantee.