# Spotify history reconciliation

Imported Spotify Extended Streaming History is the confirmed source. Live tracker samples remain `ESTIMATED` unless a matching imported record confirms the same play; only a `MATCHED` estimate moves to `RECONCILED`, which is excluded from confirmed totals to prevent double counting.

The matcher only compares records for the same profile and media item. It searches live estimates within five minutes of an imported record. A single candidate is `MATCHED` when its end time is within 30 seconds and its duration differs by no more than the larger of 10 seconds or 10 percent. A single candidate outside either confidence bound is `POSSIBLE_MATCH`. Multiple candidates are `CONFLICT`; no candidates are `UNMATCHED`.

These thresholds are conservative heuristics, not proof of playback. `POSSIBLE_MATCH`, `CONFLICT`, and `UNMATCHED` retain the official imported stream as confirmed and leave live estimates outside confirmed statistics. Import transaction failures roll back both imported rows and reconciliation records. Each official stream has at most one reconciliation result, so retrying an import does not duplicate its result.
