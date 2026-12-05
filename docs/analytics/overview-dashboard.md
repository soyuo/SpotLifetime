# Overview dashboard

The Overview combines lifetime totals with daily activity for the active profile. Listening duration, daily average, rankings, and activity charts use confirmed music records. The activity year selector updates the annual pattern highlights and heatmap; lifetime totals remain unchanged. Live tracker records remain visible only in the separate estimated count and do not increase confirmed listening time or listening-day totals.

The date range covers both confirmed and estimated music records. The activity chart and heatmap group confirmed records by UTC day; day boundaries therefore remain stable across machine time zones. Daily and yearly chart data comes from the profile-scoped analytics rollup. The API bounds returned days to the requested half-open interval.

The Export action opens Data Management, where profile JSON and CSV exports are available. Recent History opens the active profile's paginated history view.
