# Spotify listening history schema notes

This is a working contract for import planning, not a substitute for the `Read Me First - Extended Streaming History` file included with an account export. Spotify may change exports; validate against the user's accompanying documentation and real export before treating optional fields as exhaustive.

## Sources and certainty

- Spotify's [Understanding your data](https://support.spotify.com/ug-sw/article/understanding-your-data/) says Extended Streaming History covers lifetime audio, video, and podcast streams. It describes end time in UTC, platform, milliseconds played, country, IP address, user agent, music and podcast metadata, and Spotify URIs.
- The project import specification additionally records common extended JSON keys such as `ts`, `ms_played`, `spotify_track_uri`, `master_metadata_track_name`, `master_metadata_album_artist_name`, `master_metadata_album_album_name`, `spotify_episode_uri`, and nullable playback-context fields. These keys must be checked against the export's included readme; the public support summary does not define their exact JSON spelling or every field.
- Standard Streaming History commonly uses `endTime`, `artistName`, `trackName`, and `msPlayed`. Spotify's public data page describes this as a limited recent period. Exact export schema remains to be confirmed against its included documentation and a real sample.
- Spotify's [Developer Policy](https://developer.spotify.com/policy) and [Developer Terms](https://developer.spotify.com/terms) apply to optional Platform/API access, not to offline parsing of a user-selected export. Recheck them before implementing online features; policy and access eligibility can change.

## Field comparison

| Meaning | Extended history | Standard history | Domain handling |
|---|---|---|---|
| Stream end | `ts` (ISO-8601 UTC per project spec) | `endTime` | Parse to UTC instant; preserve source and report invalid values. |
| Played duration | `ms_played` | `msPlayed` | Integer milliseconds; reject negative/non-integer values. |
| Track title | `master_metadata_track_name` | `trackName` | Optional text; absent/null is unknown, not a reason to drop an otherwise valid event. |
| Artist | `master_metadata_album_artist_name` | `artistName` | Optional text; extended field may describe podcast artist/show context. |
| Album | `master_metadata_album_album_name` | Not specified | Optional; missing means unknown. |
| Track identity | `spotify_track_uri` | Not specified | Optional Spotify URI; do not infer identity from title alone. |
| Episode identity | `spotify_episode_uri` | Not specified | Optional; classify audio without track URI as unknown until classified. |
| Platform/country | `platform`, `conn_country` | Not specified | Optional, preserve only fields needed for requested local analytics. |
| Playback flags/context | `shuffle`, `skipped`, `offline`, `incognito_mode`, `reason_start`, `reason_end` | Not specified | Optional; distinguish absent/null from false. |
| Network identifiers | `ip_addr`, `user_agent` (names are export-version dependent) | Not specified | Exclude from persistent records and logs; unnecessary for listening analytics. |

## Synthetic fixtures

`fixtures/spotify-history/extended-audio.json` and `standard-history.json` illustrate representative records only. They contain fictional values. They are not claimed to be exhaustive Spotify schemas. Optional values are intentionally represented as null or omitted to exercise missing-field behavior. The project should retain only normalized fields needed for local analysis and import provenance, never IP addresses, user agents, or account usernames by default.

## Decisions still requiring evidence

- Confirm exact field names, nullability, numeric range, time precision, and audio/video/podcast variants from the export's included readme and a real export.
- Confirm whether export timestamp strings always carry an offset and whether fractional seconds occur.
- Confirm how local tracks, audiobooks, video, and missing identifiers appear in current exports.
- Keep standard-history coverage distinct from lifetime extended-history coverage; do not combine their completeness claims.
- Revalidate Spotify Developer Terms and policy before any API integration. OAuth/API access is optional and must not gate local import or analysis.
