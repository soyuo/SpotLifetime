use serde::Deserialize;
use sha2::{Digest, Sha256};
use tauri_plugin_opener::OpenerExt;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    time::{Duration, timeout},
};

const AUTHORIZE_ENDPOINT: &str = "https://accounts.spotify.com/authorize";
const CALLBACK_PORT: u16 = 43821;
const REDIRECT_URI: &str = "http://127.0.0.1:43821/callback";
const SCOPE: &str = "user-read-playback-state user-read-recently-played";
const TOKEN_ENDPOINT: &str = "https://accounts.spotify.com/api/token";

pub struct AuthorizationRequest {
    pub url: String,
    pub state: String,
    pub verifier: String,
    pub redirect_uri: String,
}

pub fn authorization_request(client_id: &str) -> Result<AuthorizationRequest, String> {
    if client_id.trim().is_empty() || client_id.contains(['&', '=', '#', '?']) {
        return Err("A valid Spotify client ID is required.".to_owned());
    }
    let redirect_uri = REDIRECT_URI.to_owned();
    let verifier = format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    );
    let challenge = base64_url(&Sha256::digest(verifier.as_bytes()));
    let state = uuid::Uuid::new_v4().simple().to_string();
    let url = format!(
        "{AUTHORIZE_ENDPOINT}?client_id={}&response_type=code&redirect_uri={}&state={state}&scope={}&code_challenge_method=S256&code_challenge={challenge}",
        encode_query(client_id),
        encode_query(&redirect_uri),
        encode_query(SCOPE),
    );
    Ok(AuthorizationRequest {
        url,
        state,
        verifier,
        redirect_uri,
    })
}

#[derive(Clone, Copy, Debug, Deserialize, serde::Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TrackerState {
    Disabled,
    Disconnected,
    Idle,
    Playing,
    Paused,
    Seeking,
    SwitchingTrack,
    Offline,
    RateLimited,
    Error,
}

#[derive(Deserialize, serde::Serialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: u64,
}

#[derive(Deserialize, serde::Serialize)]
struct StoredTokens {
    access_token: String,
    refresh_token: Option<String>,
    expires_at: u64,
}

pub async fn connect(client_id: String, app: tauri::AppHandle) -> Result<(), String> {
    let listener = TcpListener::bind(("127.0.0.1", CALLBACK_PORT))
        .await
        .map_err(|e| e.to_string())?;
    let request = authorization_request(&client_id)?;
    app.opener()
        .open_url(&request.url, None::<&str>)
        .map_err(|e| e.to_string())?;

    let (mut socket, _) = timeout(Duration::from_secs(180), listener.accept())
        .await
        .map_err(|_| "Spotify authorization timed out.".to_owned())?
        .map_err(|e| e.to_string())?;
    let mut buffer = [0_u8; 4096];
    let size = timeout(Duration::from_secs(10), socket.read(&mut buffer))
        .await
        .map_err(|_| "Spotify callback timed out.".to_owned())?
        .map_err(|e| e.to_string())?;
    let first_line = std::str::from_utf8(&buffer[..size])
        .map_err(|e| e.to_string())?
        .lines()
        .next()
        .ok_or("Spotify callback was empty.")?
        .to_owned();
    let target = first_line
        .split_whitespace()
        .nth(1)
        .ok_or("Spotify callback was malformed.")?;
    let callback =
        url::Url::parse(&format!("http://127.0.0.1{target}")).map_err(|e| e.to_string())?;
    let params = callback
        .query_pairs()
        .into_owned()
        .collect::<std::collections::HashMap<_, _>>();
    let response = if params.get("state").map(String::as_str) != Some(request.state.as_str()) {
        "HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    } else if params.contains_key("error") || !params.contains_key("code") {
        "HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    } else {
        "HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    };
    socket
        .write_all(response.as_bytes())
        .await
        .map_err(|e| e.to_string())?;
    if params.get("state").map(String::as_str) != Some(request.state.as_str()) {
        return Err("Spotify authorization state mismatch.".to_owned());
    }
    if params.contains_key("error") {
        return Err("Spotify authorization was denied.".to_owned());
    }
    let code = params
        .get("code")
        .ok_or("Spotify callback did not include an authorization code.")?;
    let body = format!(
        "grant_type=authorization_code&code={}&redirect_uri={}&client_id={}&code_verifier={}",
        encode_query(code),
        encode_query(&request.redirect_uri),
        encode_query(&client_id),
        encode_query(&request.verifier)
    );
    let token: TokenResponse = reqwest::Client::new()
        .post(TOKEN_ENDPOINT)
        .header(
            reqwest::header::CONTENT_TYPE,
            "application/x-www-form-urlencoded",
        )
        .body(body)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    let entry = keyring::Entry::new("SpotLifetime", "spotify-tokens").map_err(|e| e.to_string())?;
    let stored = StoredTokens {
        access_token: token.access_token,
        refresh_token: token.refresh_token,
        expires_at: unix_now() + token.expires_in,
    };
    entry
        .set_password(&serde_json::to_string(&stored).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())
}

pub fn disconnect() -> Result<(), String> {
    let entry = keyring::Entry::new("SpotLifetime", "spotify-tokens").map_err(|e| e.to_string())?;
    match entry.delete_credential() {
        Ok(()) => Ok(()),
        Err(keyring::Error::NoEntry) => Ok(()),
        Err(error) => Err(error.to_string()),
    }
}

#[derive(Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CurrentPlayback {
    pub state: TrackerState,
    pub is_playing: bool,
    pub progress_ms: Option<u64>,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub uri: Option<String>,
    pub device_id: Option<String>,
    pub image_url: Option<String>,
    #[serde(skip)]
    pub album: Option<PlaybackAlbum>,
    pub duration_ms: Option<u64>,
    #[serde(skip)]
    pub platform: Option<String>,
}

fn retry_after_seconds(header: Option<&str>) -> u64 {
    header
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(60)
        .clamp(1, 900)
}

#[derive(Deserialize, Debug)]
struct PlaybackApiResponse {
    is_playing: bool,
    progress_ms: Option<u64>,
    item: Option<PlaybackItem>,
    device: Option<PlaybackDevice>,
}

#[derive(Deserialize, Debug)]
struct PlaybackDevice {
    id: Option<String>,
    name: Option<String>,
    #[serde(rename = "type")]
    device_type: Option<String>,
}

#[derive(Deserialize, Debug)]
struct PlaybackItem {
    name: String,
    artists: Vec<PlaybackArtist>,
    uri: String,
    album: Option<PlaybackAlbum>,
    duration_ms: Option<u64>,
}

#[derive(Deserialize, Debug, Clone)]
pub struct PlaybackAlbum {
    pub uri: String,
    pub name: String,
    pub album_type: String,
    #[serde(default, deserialize_with = "first_image_url", rename = "images")]
    pub image_url: Option<String>,
}

#[derive(Deserialize)]
struct PlaybackImage {
    url: String,
}

fn first_image_url<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<String>, D::Error> {
    Ok(Vec::<PlaybackImage>::deserialize(deserializer)?
        .into_iter()
        .next()
        .map(|image| image.url))
}

#[derive(Deserialize, Debug)]
struct PlaybackArtist {
    name: String,
}

async fn fetch_playback_response(
    endpoint: &str,
    access_token: &str,
) -> Result<Option<PlaybackApiResponse>, String> {
    let response = reqwest::Client::new()
        .get(endpoint)
        .bearer_auth(access_token)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if response.status() == reqwest::StatusCode::NO_CONTENT {
        return Ok(None);
    }
    if response.status() == reqwest::StatusCode::TOO_MANY_REQUESTS {
        let retry_after = retry_after_seconds(
            response
                .headers()
                .get(reqwest::header::RETRY_AFTER)
                .and_then(|value| value.to_str().ok()),
        );
        return Err(format!(
            "Spotify API rate limited; retry after {retry_after} seconds."
        ));
    }
    if response.status() == reqwest::StatusCode::UNAUTHORIZED {
        return Err("Spotify authorization expired; reconnect your account.".into());
    }
    let playback = response
        .error_for_status()
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    Ok(Some(playback))
}

async fn valid_access_token(client_id: &str) -> Result<String, String> {
    let entry = keyring::Entry::new("SpotLifetime", "spotify-tokens").map_err(|e| e.to_string())?;
    let mut stored: StoredTokens =
        serde_json::from_str(&entry.get_password().map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    if stored.expires_at <= unix_now() + 60 {
        let refresh_token = stored
            .refresh_token
            .as_deref()
            .ok_or("Spotify authorization expired. Reconnect your account.")?;
        let body = format!(
            "grant_type=refresh_token&refresh_token={}&client_id={}",
            encode_query(refresh_token),
            encode_query(client_id)
        );
        let refreshed: TokenResponse = reqwest::Client::new()
            .post(TOKEN_ENDPOINT)
            .header(
                reqwest::header::CONTENT_TYPE,
                "application/x-www-form-urlencoded",
            )
            .body(body)
            .send()
            .await
            .map_err(|e| e.to_string())?
            .error_for_status()
            .map_err(|e| e.to_string())?
            .json()
            .await
            .map_err(|e| e.to_string())?;
        stored.access_token = refreshed.access_token;
        stored.refresh_token = refreshed.refresh_token.or(stored.refresh_token);
        stored.expires_at = unix_now() + refreshed.expires_in;
        entry
            .set_password(&serde_json::to_string(&stored).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    }
    Ok(stored.access_token)
}

pub async fn current_playback(client_id: &str) -> Result<Option<CurrentPlayback>, String> {
    let access_token = valid_access_token(client_id).await?;
    let playback =
        fetch_playback_response("https://api.spotify.com/v1/me/player", &access_token).await?;
    let Some(playback) = playback else {
        return Ok(None);
    };
    let state = if playback.item.is_none() {
        TrackerState::Idle
    } else if playback.is_playing {
        TrackerState::Playing
    } else {
        TrackerState::Paused
    };
    let item = playback.item;
    let platform = playback.device.as_ref().and_then(|device| {
        Some(format!("{} ({})", device.device_type.as_ref()?, device.name.as_ref()?))
    });
    let device_id = playback.device.and_then(|device| device.id);
    Ok(Some(CurrentPlayback {
        state,
        is_playing: playback.is_playing,
        progress_ms: playback.progress_ms,
        title: item.as_ref().map(|item| item.name.clone()),
        artist: item.as_ref().map(|item| {
            item.artists
                .iter()
                .map(|artist| artist.name.clone())
                .collect::<Vec<_>>()
                .join(", ")
        }),
        image_url: item.as_ref().and_then(|item| item.album.as_ref()?.image_url.clone()),
        album: item.as_ref().and_then(|item| item.album.clone()),
        duration_ms: item.as_ref().and_then(|item| item.duration_ms),
        uri: item.map(|item| item.uri),
        device_id,
        platform,
    }))
}

#[derive(Deserialize, Debug)]
struct RecentlyPlayedResponse {
    items: Vec<RecentlyPlayedApiItem>,
}

#[derive(Deserialize, Debug)]
struct RecentlyPlayedApiItem {
    played_at: String,
    track: PlaybackItem,
}

pub struct RecentPlay {
    pub uri: String,
    pub title: String,
    pub played_at: String,
    pub duration_ms: Option<u64>,
    pub album: Option<PlaybackAlbum>,
}

async fn fetch_recently_played(
    endpoint: &str,
    access_token: &str,
) -> Result<Vec<RecentPlay>, String> {
    let response = reqwest::Client::new()
        .get(endpoint)
        .bearer_auth(access_token)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if response.status() == reqwest::StatusCode::TOO_MANY_REQUESTS {
        let retry_after = retry_after_seconds(
            response
                .headers()
                .get(reqwest::header::RETRY_AFTER)
                .and_then(|value| value.to_str().ok()),
        );
        return Err(format!(
            "Spotify API rate limited; retry after {retry_after} seconds."
        ));
    }
    if response.status() == reqwest::StatusCode::UNAUTHORIZED {
        return Err("Spotify authorization expired; reconnect your account.".into());
    }
    let body: RecentlyPlayedResponse = response
        .error_for_status()
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    Ok(body
        .items
        .into_iter()
        .map(|item| RecentPlay {
            uri: item.track.uri,
            title: item.track.name,
            played_at: item.played_at,
            duration_ms: item.track.duration_ms,
            album: item.track.album,
        })
        .collect())
}

#[derive(Deserialize)]
struct ArtistSearchResponse {
    artists: ArtistSearchPage,
}

#[derive(Deserialize)]
struct ArtistSearchPage {
    items: Vec<ArtistSearchItem>,
}

#[derive(Deserialize)]
struct ArtistSearchItem {
    uri: String,
    name: String,
    #[serde(default)]
    images: Vec<PlaybackImage>,
}

async fn fetch_artist_image(
    endpoint: &str,
    access_token: &str,
    name: &str,
) -> Result<Option<(String, Option<String>)>, String> {
    let response = reqwest::Client::new()
        .get(endpoint)
        .bearer_auth(access_token)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if response.status() == reqwest::StatusCode::TOO_MANY_REQUESTS {
        let retry_after = retry_after_seconds(
            response
                .headers()
                .get(reqwest::header::RETRY_AFTER)
                .and_then(|value| value.to_str().ok()),
        );
        return Err(format!(
            "Spotify API rate limited; retry after {retry_after} seconds."
        ));
    }
    let body: ArtistSearchResponse = response
        .error_for_status()
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    Ok(body
        .artists
        .items
        .into_iter()
        .find(|item| compact_name(&item.name) == compact_name(name))
        .map(|item| {
            (
                item.uri,
                item.images.into_iter().next().map(|image| image.url),
            )
        }))
}

fn compact_name(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

pub async fn artist_images(
    client_id: &str,
    names: &[(i64, String)],
) -> Result<Vec<(i64, Option<(String, Option<String>)>)>, String> {
    let access_token = valid_access_token(client_id).await?;
    let mut images = Vec::with_capacity(names.len());
    for (id, name) in names {
        let mut found = None;
        for query in [format!("artist:\"{name}\""), name.clone()] {
            let endpoint = format!(
                "https://api.spotify.com/v1/search?type=artist&limit=5&q={}",
                encode_query(&query)
            );
            found = fetch_artist_image(&endpoint, &access_token, name).await?;
            if found.is_some() {
                break;
            }
        }
        images.push((*id, found));
    }
    Ok(images)
}

#[derive(Deserialize)]
struct TrackAlbum {
    uri: String,
    album: PlaybackAlbum,
}

pub async fn track_albums(
    client_id: &str,
    uris: &[String],
) -> Result<Vec<(String, PlaybackAlbum)>, String> {
    let access_token = valid_access_token(client_id).await?;
    let ids: Vec<&str> = uris
        .iter()
        .filter_map(|uri| uri.strip_prefix("spotify:track:"))
        .collect();
    let client = reqwest::Client::new();
    let mut albums = Vec::with_capacity(ids.len());
    for id in ids {
        let track: TrackAlbum = client
            .get(format!("https://api.spotify.com/v1/tracks/{id}"))
            .bearer_auth(&access_token)
            .send()
            .await
            .map_err(|e| e.to_string())?
            .error_for_status()
            .map_err(|e| e.to_string())?
            .json()
            .await
            .map_err(|e| e.to_string())?;
        albums.push((track.uri, track.album));
    }
    Ok(albums)
}

pub async fn recently_played(client_id: &str) -> Result<Vec<RecentPlay>, String> {
    let access_token = valid_access_token(client_id).await?;
    fetch_recently_played(
        "https://api.spotify.com/v1/me/player/recently-played?limit=50",
        &access_token,
    )
    .await
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn encode_query(value: &str) -> String {
    value
        .bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (byte as char).to_string()
            }
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

fn base64_url(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut output = String::with_capacity((bytes.len() * 4).div_ceil(3));
    for chunk in bytes.chunks(3) {
        let value = ((chunk[0] as u32) << 16)
            | ((chunk.get(1).copied().unwrap_or(0) as u32) << 8)
            | chunk.get(2).copied().unwrap_or(0) as u32;
        output.push(TABLE[((value >> 18) & 63) as usize] as char);
        output.push(TABLE[((value >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            output.push(TABLE[((value >> 6) & 63) as usize] as char);
        }
        if chunk.len() > 2 {
            output.push(TABLE[(value & 63) as usize] as char);
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    async fn mock_playback_server(status: &str, headers: &str, body: &str) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let response = format!(
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n{headers}\r\n{body}",
            body.len()
        );
        tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut request = [0; 1024];
            let _ = stream.read(&mut request).await;
            stream.write_all(response.as_bytes()).await.unwrap();
        });
        format!("http://{address}/v1/me/player")
    }

    #[tokio::test]
    async fn mocked_playback_api_returns_track_and_device() {
        let endpoint = mock_playback_server(
            "200 OK",
            "Content-Type: application/json\r\n",
            r#"{"is_playing":true,"progress_ms":12000,"item":{"name":"Track","artists":[{"name":"Artist"}],"uri":"spotify:track:one"},"device":{"id":"device-1"}}"#,
        )
        .await;
        let response = fetch_playback_response(&endpoint, "token")
            .await
            .unwrap()
            .unwrap();
        assert!(response.is_playing);
        assert_eq!(response.progress_ms, Some(12_000));
        assert_eq!(response.item.unwrap().uri, "spotify:track:one");
        assert_eq!(response.device.unwrap().id.as_deref(), Some("device-1"));
    }

    #[tokio::test]
    async fn mocked_artist_search_returns_the_matching_artist_image() {
        let endpoint = mock_playback_server(
            "200 OK",
            "Content-Type: application/json
",
            r#"{"artists":{"items":[{"uri":"spotify:artist:x","name":"Other","images":[{"url":"https://i.scdn.co/image/x"}]},{"uri":"spotify:artist:a","name":"artist","images":[{"url":"https://i.scdn.co/image/a"},{"url":"https://i.scdn.co/image/b"}]}]}}"#,
        )
        .await;
        let (uri, image) = fetch_artist_image(&endpoint, "token", "Artist")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(uri, "spotify:artist:a");
        assert_eq!(image.as_deref(), Some("https://i.scdn.co/image/a"));
        let endpoint = mock_playback_server(
            "200 OK",
            "Content-Type: application/json
",
            r#"{"artists":{"items":[{"uri":"spotify:artist:a","name":"artist","images":[]}]}}"#,
        )
        .await;
        let (uri, _) = fetch_artist_image(&endpoint, "token", "AR-tist")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(uri, "spotify:artist:a");
    }

    #[tokio::test]
    async fn mocked_recently_played_api_returns_plays() {
        let endpoint = mock_playback_server(
            "200 OK",
            "Content-Type: application/json\r\n",
            r#"{"items":[{"played_at":"2026-12-06T10:00:00.000Z","track":{"name":"Track","artists":[{"name":"Artist"}],"uri":"spotify:track:one","album":{"uri":"spotify:album:one","name":"Album","album_type":"single"}}}]}"#,
        )
        .await;
        let plays = fetch_recently_played(&endpoint, "token").await.unwrap();
        assert_eq!(plays.len(), 1);
        assert_eq!(plays[0].uri, "spotify:track:one");
        assert_eq!(plays[0].played_at, "2026-12-06T10:00:00.000Z");
        assert_eq!(plays[0].album.as_ref().unwrap().album_type, "single");
    }

    #[tokio::test]
    async fn mocked_playback_api_honors_rate_limit_and_no_content() {
        let endpoint =
            mock_playback_server("429 Too Many Requests", "Retry-After: 25\r\n", "").await;
        assert_eq!(
            fetch_playback_response(&endpoint, "token")
                .await
                .unwrap_err(),
            "Spotify API rate limited; retry after 25 seconds."
        );
        let endpoint = mock_playback_server("204 No Content", "", "").await;
        assert!(
            fetch_playback_response(&endpoint, "token")
                .await
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn creates_pkce_request_for_registered_loopback_redirect() {
        let request = authorization_request("public-client").unwrap();
        let digest = Sha256::digest(request.verifier.as_bytes());
        let challenge = base64_url(&digest);
        assert_eq!(request.redirect_uri, "http://127.0.0.1:43821/callback");
        assert!(
            request
                .url
                .contains("redirect_uri=http%3A%2F%2F127.0.0.1%3A43821%2Fcallback")
        );
        assert!(request.url.contains("code_challenge_method=S256"));
        assert!(request.url.contains(&format!("code_challenge={challenge}")));
        assert!(
            request
                .url
                .contains("user-read-playback-state%20user-read-recently-played")
        );
        assert_eq!(request.state.len(), 32);
        assert!((43..=128).contains(&request.verifier.len()));
    }

    #[test]
    fn requires_public_client_id() {
        assert!(authorization_request(" ").is_err());
        assert!(authorization_request("id&scope=admin").is_err());
    }

    #[test]
    fn retry_after_is_bounded_and_defaults_when_missing() {
        assert_eq!(retry_after_seconds(Some("45")), 45);
        assert_eq!(retry_after_seconds(Some("9999")), 900);
        assert_eq!(retry_after_seconds(Some("invalid")), 60);
        assert_eq!(retry_after_seconds(None), 60);
    }
}
