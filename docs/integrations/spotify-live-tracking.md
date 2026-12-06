# Optional Spotify live tracking

Spotify integration is opt-in. The local library, import, and analytics features must continue to work when no Spotify connection exists or network access is unavailable.

## Current API constraints

The Web API's Get Playback State endpoint requires OAuth scope `user-read-playback-state`; its response describes current playback state and progress. The Get Recently Played Tracks endpoint requires `user-read-recently-played` and returns recently played tracks with `played_at` timestamps. It does not provide a reliable completed listening duration for each play, so API observations must not be added to confirmed listening milliseconds. See [Get Playback State](https://developer.spotify.com/documentation/web-api/reference/get-information-about-the-users-current-playback), [Get Recently Played Tracks](https://developer.spotify.com/documentation/web-api/reference/get-recently-played), and [Spotify Developer Policy](https://developer.spotify.com/policy).

Spotify currently recommends Authorization Code with PKCE for public desktop clients. Native loopback redirects must use an explicit IP literal; `localhost` is disallowed. Register `http://127.0.0.1:43821/callback` in the Spotify Developer Dashboard. SpotLifetime binds its callback server to `127.0.0.1:43821` and uses this exact URI for authorization and token exchange. The application needs a public client ID but must never ship a client secret. See [Authorization Code with PKCE](https://developer.spotify.com/documentation/web-api/tutorials/code-pkce-flow) and [Redirect URI requirements](https://developer.spotify.com/documentation/web-api/concepts/redirect_uri).

## Integration requirements

- Request only the scopes required by a feature, and explain each scope before Spotify consent.
- Keep OAuth tokens in the operating system credential store; never persist tokens in SQLite, logs, settings, or frontend storage.
- Use an authorization flow intended for native public clients; do not embed a client secret.
- Poll only while the user enables tracking. Stop on disconnect, revoke, application exit, or authorization failure.
- Treat current-playback observations as estimates. Do not count polling intervals as confirmed listen time or fabricate end timestamps.
- Deduplicate observations locally and retain their source and uncertainty separately from imported official history.
- Handle offline state, rate limits, token expiry, and Spotify API errors without disabling local features.
- Recheck current Spotify Developer Terms and policy before release; API access and requirements can change.

## Implementation requirements

The public client ID must be configurable so builds can be tested without repository secrets. Tokens belong in the operating system credential store; the live feature must not ship if secure token storage is unavailable. Use PKCE and the registered `127.0.0.1:43821` loopback redirect. Until a developer app is configured, the connection remains unavailable while every offline workflow stays functional.

## Recovering missed plays

When tracking is enabled and Spotify is connected, SpotLifetime fetches the 50 most recent plays at startup and stores only those newer than the newest stored stream. They are saved as estimated `LIVE_TRACKER` observations with 0 ms played, so they never add to confirmed listening time, and plays within five minutes of a stored stream of the same track are skipped as duplicates.
