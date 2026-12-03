# Statistics query semantics

All analytics are aggregated in SQLite and scoped to one local profile. Confirmed totals include only `CONFIRMED` music streams and preserve source durations as integer milliseconds. Estimated streams are excluded from these rankings and period totals.

Period queries accept half-open timestamp ranges (`start_inclusive` through, but excluding, `end_exclusive`) and return UTC calendar buckets for day, month, or year. Callers should convert the user's selected local calendar range to UTC boundaries before invoking the query. Rankings use summed listening duration, then play count, then case-insensitive name and stable database ID as tie-breakers. A missing/empty bucket or ranking is returned as an empty list. Unsupported period granularities are rejected.
