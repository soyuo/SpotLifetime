# Detailed analytics

The Analytics section provides listening time, listening patterns, listening trends, playback behavior, devices and platforms, and period comparison views. Queries are scoped to the selected profile. Periods use UTC boundaries and exclude estimated live-tracker rows from confirmed listening totals.

## Period rules

The year selector sets the analytics views to the selected UTC calendar year. For the current year, the range ends at the start of the next UTC day. Listening-time charts can group activity by year, month, Monday-based week, or day. Date ranges use half-open UTC intervals. Period Comparison accepts two independent inclusive date ranges and displays each range's day count and daily average, so unequal periods remain interpretable.

## Available source fields

- Listening time uses confirmed music stream durations.
- Patterns include active listening days, longest consecutive-day streak, weekday and hour buckets, and listening-day heatmaps.
- Trends compare monthly listening totals and track top-ten ranking changes against the equal-length previous period. A track entering the top ten is not labeled as newly discovered; the available aggregate query cannot distinguish a returning track from one first heard in the selected period.
- Playback behavior shows imported skip flags and plays by hour. The supported export data does not provide reliable track length, completion percentage, shuffle use, or playback start/end reasons, so the views do not estimate those values.
- Platform statistics use the source platform field. Device model details are absent from the available export data and are shown as unavailable.
- Period comparison reports confirmed listening time and daily averages for both equal-length ranges.

The CSV action exports the selected year, listening time, daily average, previous-period total, skip percentage, and monthly listening totals. Empty years and query failures have separate states; retry reuses the selected profile and year.
