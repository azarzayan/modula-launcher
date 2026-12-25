//! Client for the Modula website's skin gallery and the "link launcher" flow.
//!
//! Linking works with a short code: the launcher shows it, the user confirms it while
//! signed in at `{WEBSITE_URL}/link`, and the launcher exchanges the code for a Firebase
//! session (ID token + rotating refresh token). The session lives in a private file under
//! the config directory and is refreshed automatically before the ID token expires.

use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::Engine;
use bytes::Bytes;
use reqwest::multipart::{Form, Part};
use reqwest::{Client, RequestBuilder, Response, StatusCode};
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;

use modula_common::constants::WEBSITE_URL;
use modula_common::paths;

const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
/// Refresh the session this long before Firebase would reject the ID token.
const REFRESH_MARGIN_MS: i64 = 60_000;
const LINK_CODE_LENGTH: usize = 8;
/// No 0/O or 1/I so codes are easy to read and type. Must match the website.
const LINK_CODE_ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
const PNG_MAGIC: &[u8] = b"\x89PNG\r\n\x1a\n";
/// The website rejects uploads over 2 MB, so the launcher checks first instead of uploading.
pub const MAX_SKIN_BYTES: usize = 2 * 1024 * 1024;
/// Skins are tiny images; anything larger than this from the image host is not a skin.
const MAX_SKIN_DOWNLOAD_BYTES: usize = 8 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum WebsiteSkinError {
    #[error("This launcher is not linked to a Modula account.")]
    NotLinked,
    #[error("Your Modula session expired. Link your account again.")]
    SessionExpired,
    #[error("The launcher code has expired. Generate a new code.")]
    CodeExpired,
    /// The code has not been confirmed on the website yet; the launcher keeps polling.
    #[error("Waiting for the code to be confirmed on the website.")]
    Pending,
    #[error("{0}")]
    Api(String),
    #[error("Could not reach the Modula website. Check your internet connection.")]
    Network,
    #[error("Could not save the launcher session: {0}")]
    Storage(String),
}

/// The stored link to a Modula website account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebsiteSession {
    pub uid: String,
    pub id_token: String,
    /// Firebase refresh tokens rotate, so the latest one must always be saved.
    pub refresh_token: String,
    /// Unix time in milliseconds when the ID token expires.
    pub expires_at_ms: i64,
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub display_name: Option<String>,
    /// Login email of the linked website account (shown on the Skins account card).
    #[serde(default)]
    pub email: Option<String>,
}

/// The parts of the website profile the launcher mirrors: the claimed Minecraft
/// username, the display name and the login email. None can be changed from the launcher.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WebsiteProfile {
    pub username: Option<String>,
    pub display_name: Option<String>,
    pub email: Option<String>,
}

/// One skin in the website gallery.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkinEntry {
    pub skin_id: String,
    pub skin_url: String,
    /// `classic` or `slim`.
    pub model: String,
    pub created_at: String,
}

impl SkinEntry {
    #[must_use]
    pub fn is_slim(&self) -> bool {
        self.model == "slim"
    }
}

/// The account's skin gallery: up to four skins, newest first, plus which one is active.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SkinGallery {
    pub active_skin_id: Option<String>,
    pub skins: Vec<SkinEntry>,
}

impl SkinGallery {
    #[must_use]
    pub fn active(&self) -> Option<&SkinEntry> {
        let id = self.active_skin_id.as_deref()?;
        self.skins.iter().find(|skin| skin.skin_id == id)
    }
}

#[derive(Debug, Deserialize)]
struct ApiErrorBody {
    #[serde(default)]
    error: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GalleryResponse {
    active_skin_id: Option<String>,
    #[serde(default)]
    skins: Vec<SkinEntry>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExchangeResponse {
    id_token: String,
    refresh_token: String,
    #[serde(default)]
    expires_in: Option<i64>,
    uid: String,
    #[serde(default)]
    username: Option<String>,
    #[serde(default)]
    display_name: Option<String>,
    #[serde(default)]
    email: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ProfileResponse {
    #[serde(default)]
    profile: Option<ProfileFields>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProfileFields {
    #[serde(default)]
    username: Option<String>,
    /// The website's user document stores `displayName`; accept the snake_case spelling too.
    #[serde(default, alias = "display_name")]
    display_name: Option<String>,
    #[serde(default)]
    email: Option<String>,
}

fn non_empty(value: Option<String>) -> Option<String> {
    value
        .map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty())
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RefreshResponse {
    id_token: String,
    refresh_token: String,
    #[serde(default)]
    expires_in: Option<i64>,
}

/// Serializes refreshes: Firebase invalidates a refresh token once it is used, so two
/// concurrent refreshes with the same token would sign the launcher out.
static REFRESH_LOCK: Mutex<()> = Mutex::const_new(());
static CLIENT: OnceLock<Client> = OnceLock::new();

fn http() -> &'static Client {
    CLIENT.get_or_init(|| {
        Client::builder()
            .timeout(REQUEST_TIMEOUT)
            .user_agent(concat!("ModulaLauncher/", env!("CARGO_PKG_VERSION")))
            .build()
            .unwrap_or_else(|_| Client::new())
    })
}

fn base_url() -> String {
    #[cfg(debug_assertions)]
    if let Ok(url) = std::env::var("MODULA_WEBSITE_URL") {
        let url = url.trim().trim_end_matches('/');
        if !url.is_empty() {
            return url.to_string();
        }
    }
    WEBSITE_URL.trim_end_matches('/').to_string()
}

fn endpoint(path: &str) -> String {
    format!("{}{path}", base_url())
}

/// The website base URL the launcher talks to (no trailing slash).
#[must_use]
pub fn website_url() -> String {
    base_url()
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as i64)
        .unwrap_or(0)
}

fn network(err: reqwest::Error) -> WebsiteSkinError {
    tracing::warn!("website request failed: {err}");
    WebsiteSkinError::Network
}

fn unexpected_response(err: impl std::fmt::Display) -> WebsiteSkinError {
    tracing::warn!("unexpected website response: {err}");
    WebsiteSkinError::Api("The website sent an unexpected response.".to_string())
}

// ---------------------------------------------------------------------------
// Link codes
// ---------------------------------------------------------------------------

/// Strips separators and uppercases; returns `None` unless it is a valid 8-character code.
#[must_use]
pub fn normalize_code(raw: &str) -> Option<String> {
    let code: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .collect();
    (code.len() == LINK_CODE_LENGTH
        && code.bytes().all(|b| LINK_CODE_ALPHABET.contains(&b)))
    .then_some(code)
}

/// Formats a code for display as `XXXX-XXXX`.
#[must_use]
pub fn format_code(code: &str) -> String {
    let clean: String = code
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .collect();
    if clean.len() > 4 {
        format!("{}-{}", &clean[..4], &clean[4..])
    } else {
        clean
    }
}

/// Generates a fresh launcher link code (8 characters from a 32-character alphabet).
#[must_use]
pub fn generate_code() -> String {
    use rand::Rng;

    let mut bytes = [0u8; LINK_CODE_LENGTH];
    rand::rng().fill_bytes(&mut bytes);
    // 256 is a multiple of the 32-character alphabet, so the modulo is unbiased.
    bytes
        .iter()
        .map(|byte| LINK_CODE_ALPHABET[usize::from(*byte) % LINK_CODE_ALPHABET.len()] as char)
        .collect()
}

// ---------------------------------------------------------------------------
// Stored session
// ---------------------------------------------------------------------------

fn session_path() -> Result<PathBuf, WebsiteSkinError> {
    paths::website_skin_file().map_err(|err| WebsiteSkinError::Storage(err.to_string()))
}

/// Reads the stored session, or `None` when the launcher is not linked (or the file is unusable).
pub async fn load_session() -> Option<WebsiteSession> {
    let path = session_path().ok()?;
    match modula_io::read_json::<WebsiteSession>(&path).await {
        Ok(session) if !session.id_token.is_empty() && !session.refresh_token.is_empty() => {
            Some(session)
        }
        Ok(_) => None,
        Err(err) => {
            // A missing file is the normal "not linked" state.
            if path.exists() {
                tracing::warn!("failed to read the Modula website session: {err}");
            }
            None
        }
    }
}

async fn store_session(session: &WebsiteSession) -> Result<(), WebsiteSkinError> {
    let path = session_path()?;
    modula_io::write_json_atomic_private(&path, session)
        .await
        .map_err(|err| WebsiteSkinError::Storage(err.to_string()))
}

/// Forgets the stored session. Best effort: an unlinkable file will be overwritten on the next link.
pub async fn unlink() {
    let Ok(path) = session_path() else {
        return;
    };
    if let Err(err) = tokio::fs::remove_file(&path).await
        && err.kind() != std::io::ErrorKind::NotFound
    {
        tracing::warn!("could not remove the Modula website session file: {err}");
    }
}

// ---------------------------------------------------------------------------
// Link / refresh
// ---------------------------------------------------------------------------

/// Exchanges a code the user confirmed on the website for a session and stores it.
///
/// Returns [`WebsiteSkinError::Pending`] while the code has not been confirmed yet, and
/// [`WebsiteSkinError::CodeExpired`] once its five-minute window has passed.
pub async fn link(code: &str) -> Result<WebsiteSession, WebsiteSkinError> {
    let code = normalize_code(code).ok_or_else(|| {
        WebsiteSkinError::Api("That code does not look right. Generate a new code.".to_string())
    })?;

    let response = http()
        .post(endpoint("/api/launcher/link/exchange"))
        .json(&serde_json::json!({ "code": code }))
        .send()
        .await
        .map_err(network)?;

    let status = response.status();
    if status == StatusCode::NOT_FOUND {
        return Err(WebsiteSkinError::Pending);
    }
    if status == StatusCode::GONE {
        return Err(WebsiteSkinError::CodeExpired);
    }
    if !status.is_success() {
        return Err(api_error(response).await);
    }

    let exchange: ExchangeResponse = response.json().await.map_err(unexpected_response)?;
    if exchange.id_token.is_empty() || exchange.refresh_token.is_empty() || exchange.uid.is_empty()
    {
        return Err(unexpected_response("link exchange returned an empty session"));
    }

    let session = WebsiteSession {
        uid: exchange.uid,
        id_token: exchange.id_token,
        refresh_token: exchange.refresh_token,
        expires_at_ms: now_ms() + exchange.expires_in.unwrap_or(3600).max(0) * 1000,
        username: non_empty(exchange.username),
        display_name: non_empty(exchange.display_name),
        email: non_empty(exchange.email),
    };
    store_session(&session).await?;
    Ok(session)
}

async fn access_token() -> Result<String, WebsiteSkinError> {
    let session = load_session().await.ok_or(WebsiteSkinError::NotLinked)?;
    if session.expires_at_ms - now_ms() > REFRESH_MARGIN_MS {
        return Ok(session.id_token);
    }
    refresh_session(&session.id_token).await
}

/// Returns a usable ID token. Refreshing happens under a lock and re-reads the stored session
/// first, so a caller whose `stale_token` was already replaced reuses the new token instead
/// of spending the rotated refresh token again.
async fn refresh_session(stale_token: &str) -> Result<String, WebsiteSkinError> {
    let _guard = REFRESH_LOCK.lock().await;
    let session = load_session().await.ok_or(WebsiteSkinError::NotLinked)?;
    if session.id_token != stale_token && session.expires_at_ms - now_ms() > REFRESH_MARGIN_MS {
        return Ok(session.id_token);
    }

    let response = http()
        .post(endpoint("/api/launcher/link/refresh"))
        .json(&serde_json::json!({ "refreshToken": session.refresh_token }))
        .send()
        .await
        .map_err(network)?;

    let status = response.status();
    if status == StatusCode::UNAUTHORIZED {
        // The refresh token was rejected (expired, revoked or already spent): the link is gone.
        tracing::warn!("the Modula website rejected the saved session; unlinking");
        unlink().await;
        return Err(WebsiteSkinError::SessionExpired);
    }
    if !status.is_success() {
        // Server or upstream hiccup: keep the session so the next attempt can still refresh.
        return Err(api_error(response).await);
    }

    let refreshed: RefreshResponse = response.json().await.map_err(unexpected_response)?;
    if refreshed.id_token.is_empty() || refreshed.refresh_token.is_empty() {
        return Err(unexpected_response("refresh returned an empty session"));
    }

    let updated = WebsiteSession {
        uid: session.uid,
        id_token: refreshed.id_token,
        refresh_token: refreshed.refresh_token,
        expires_at_ms: now_ms() + refreshed.expires_in.unwrap_or(3600).max(0) * 1000,
        username: session.username,
        display_name: session.display_name,
        email: session.email,
    };
    store_session(&updated).await?;
    Ok(updated.id_token)
}

// ---------------------------------------------------------------------------
// Profile
// ---------------------------------------------------------------------------

/// Loads the linked website account's claimed username, display name and login email.
pub async fn fetch_profile() -> Result<WebsiteProfile, WebsiteSkinError> {
    let response = send_authed(|client, token| {
        client.get(endpoint("/api/user/profile")).bearer_auth(token)
    })
    .await?;
    let parsed: ProfileResponse = response.json().await.map_err(unexpected_response)?;
    let fields = parsed.profile.unwrap_or(ProfileFields {
        username: None,
        display_name: None,
        email: None,
    });
    Ok(WebsiteProfile {
        username: non_empty(fields.username),
        display_name: non_empty(fields.display_name),
        email: non_empty(fields.email),
    })
}

/// Writes the profile's username, display name and email into the stored session so a
/// later offline start still knows the linked login. Serialised with refreshes so a
/// rotated token cannot be overwritten by a stale copy.
pub async fn remember_profile(profile: &WebsiteProfile) {
    let _guard = REFRESH_LOCK.lock().await;
    let Some(mut session) = load_session().await else {
        return;
    };
    if session.username == profile.username
        && session.display_name == profile.display_name
        && session.email == profile.email
    {
        return;
    }
    session.username = profile.username.clone();
    session.display_name = profile.display_name.clone();
    session.email = profile.email.clone();
    if let Err(err) = store_session(&session).await {
        tracing::warn!(%err, "could not update the stored Modula profile");
    }
}

// ---------------------------------------------------------------------------
// Skin gallery
// ---------------------------------------------------------------------------

async fn api_error(response: Response) -> WebsiteSkinError {
    let status = response.status();
    let message = response
        .json::<ApiErrorBody>()
        .await
        .ok()
        .and_then(|body| body.error)
        .map(|message| message.trim().to_string())
        .filter(|message| !message.is_empty());
    WebsiteSkinError::Api(
        message.unwrap_or_else(|| format!("The website request failed (HTTP {}).", status.as_u16())),
    )
}

/// Sends an authenticated request. A token the website rejects gets one forced refresh and retry.
async fn send_authed(
    build: impl Fn(&Client, &str) -> RequestBuilder,
) -> Result<Response, WebsiteSkinError> {
    let client = http();
    let token = access_token().await?;
    let response = build(client, &token).send().await.map_err(network)?;
    if response.status() != StatusCode::UNAUTHORIZED {
        return finish(response).await;
    }

    let token = refresh_session(&token).await?;
    let response = build(client, &token).send().await.map_err(network)?;
    if response.status() == StatusCode::UNAUTHORIZED {
        tracing::warn!("the Modula website rejected the refreshed session; unlinking");
        unlink().await;
        return Err(WebsiteSkinError::SessionExpired);
    }
    finish(response).await
}

async fn finish(response: Response) -> Result<Response, WebsiteSkinError> {
    if response.status().is_success() {
        Ok(response)
    } else {
        Err(api_error(response).await)
    }
}

async fn read_gallery(response: Response) -> Result<SkinGallery, WebsiteSkinError> {
    let parsed: GalleryResponse = response.json().await.map_err(unexpected_response)?;
    Ok(SkinGallery {
        active_skin_id: parsed.active_skin_id,
        skins: parsed.skins,
    })
}

/// Loads the active skin and the gallery (up to four skins, newest first).
pub async fn fetch_gallery() -> Result<SkinGallery, WebsiteSkinError> {
    let response = send_authed(|client, token| {
        client.get(endpoint("/api/user/skin")).bearer_auth(token)
    })
    .await?;
    read_gallery(response).await
}

fn png_part(png: &Bytes) -> Part {
    let part = Part::bytes(png.to_vec()).file_name("skin.png");
    match part.mime_str("image/png") {
        Ok(part) => part,
        Err(_) => Part::bytes(png.to_vec()).file_name("skin.png"),
    }
}

/// Uploads a PNG skin (at most [`MAX_SKIN_BYTES`]) and makes it the active skin.
/// Newest first: uploading when four skins exist drops the oldest one on the website.
pub async fn upload_skin(png: Bytes, slim: bool) -> Result<SkinGallery, WebsiteSkinError> {
    if png.len() > MAX_SKIN_BYTES {
        return Err(WebsiteSkinError::Api(
            "Skin file size must be under 2MB.".to_string(),
        ));
    }
    if !png.starts_with(PNG_MAGIC) {
        return Err(WebsiteSkinError::Api("Only PNG files are allowed.".to_string()));
    }

    let model = if slim { "slim" } else { "classic" };
    let response = send_authed(|client, token| {
        let form = Form::new()
            .part("file", png_part(&png))
            .text("model", model);
        client
            .post(endpoint("/api/user/skin"))
            .bearer_auth(token)
            .multipart(form)
    })
    .await?;
    drop(response);
    fetch_gallery().await
}

/// Makes a skin already in the gallery the active one.
pub async fn select_skin(skin_id: &str) -> Result<SkinGallery, WebsiteSkinError> {
    let response = send_authed(|client, token| {
        client
            .put(endpoint("/api/user/skin"))
            .bearer_auth(token)
            .json(&serde_json::json!({ "skinId": skin_id }))
    })
    .await?;
    drop(response);
    fetch_gallery().await
}

/// Removes a skin from the gallery (and its stored file). If it was active, the website
/// falls back to the most recent remaining skin.
pub async fn delete_skin(skin_id: &str) -> Result<SkinGallery, WebsiteSkinError> {
    let response = send_authed(|client, token| {
        client
            .delete(endpoint("/api/user/skin"))
            .bearer_auth(token)
            .json(&serde_json::json!({ "skinId": skin_id }))
    })
    .await?;
    drop(response);
    fetch_gallery().await
}

/// Decodes a base64 `data:` URL (how the website stores a skin when file storage is
/// unavailable). Returns `None` for anything that is not a base64 data URL.
#[must_use]
pub fn decode_data_url(url: &str) -> Option<Bytes> {
    let rest = url.strip_prefix("data:")?;
    let (meta, payload) = rest.split_once(',')?;
    if !meta.ends_with(";base64") {
        return None;
    }
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(payload.trim())
        .ok()?;
    Some(Bytes::from(decoded))
}

/// Loads the PNG bytes behind a gallery entry.
///
/// Website skins are public Storage URLs; the website falls back to `data:` URLs when
/// Storage is unavailable, so those are decoded here instead of fetched.
pub async fn fetch_skin_png(url: &str) -> Result<Bytes, WebsiteSkinError> {
    if url.starts_with("data:") {
        return decode_data_url(url).ok_or_else(|| {
            WebsiteSkinError::Api("That skin image could not be read.".to_string())
        });
    }
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err(WebsiteSkinError::Api(
            "That skin image could not be read.".to_string(),
        ));
    }

    let response = http().get(url).send().await.map_err(network)?;
    if !response.status().is_success() {
        return Err(WebsiteSkinError::Api(format!(
            "Could not download the skin image (HTTP {}).",
            response.status().as_u16()
        )));
    }
    let bytes = response.bytes().await.map_err(network)?;
    if bytes.is_empty() || bytes.len() > MAX_SKIN_DOWNLOAD_BYTES {
        return Err(WebsiteSkinError::Api(
            "That skin image could not be read.".to_string(),
        ));
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_website_is_the_canonical_www_host() {
        // The apex domain answers with a 308 to www, and the HTTP client drops the
        // Authorization header on a cross-host redirect, so signed-in API calls must
        // start at www directly.
        assert_eq!(WEBSITE_URL, "https://www.modulamc.in");
    }

    #[test]
    fn generated_codes_are_valid_and_formatted_in_two_groups() {
        for _ in 0..200 {
            let code = generate_code();
            assert_eq!(code.len(), LINK_CODE_LENGTH);
            assert_eq!(normalize_code(&code).as_deref(), Some(code.as_str()));
            let formatted = format_code(&code);
            assert_eq!(formatted.len(), LINK_CODE_LENGTH + 1);
            assert_eq!(formatted.as_bytes()[4], b'-');
            assert_eq!(normalize_code(&formatted).as_deref(), Some(code.as_str()));
        }
    }

    #[test]
    fn codes_with_lookalike_characters_are_rejected() {
        for bad in ["ABCDEFG0", "ABCDEFG1", "ABCDEFGO", "ABCDEFGI", "ABCDEFG", "ABCDEFGHJ"] {
            assert!(normalize_code(bad).is_none(), "{bad} should be rejected");
        }
        assert_eq!(
            normalize_code("abcd-efgh").as_deref(),
            Some("ABCDEFGH")
        );
    }

    #[test]
    fn the_gallery_reports_only_a_skin_that_is_in_it_as_active() {
        let entry = |id: &str| SkinEntry {
            skin_id: id.to_string(),
            skin_url: format!("https://example.test/{id}.png"),
            model: "classic".to_string(),
            created_at: "2026-01-01T00:00:00.000Z".to_string(),
        };
        let gallery = SkinGallery {
            active_skin_id: Some("b".to_string()),
            skins: vec![entry("a"), entry("b")],
        };
        assert_eq!(gallery.active().map(|skin| skin.skin_id.as_str()), Some("b"));

        let stale = SkinGallery {
            active_skin_id: Some("gone".to_string()),
            skins: vec![entry("a")],
        };
        assert!(stale.active().is_none());
    }

    #[test]
    fn base64_data_urls_decode_and_other_urls_do_not() {
        let png = b"\x89PNG\r\n\x1a\nrest";
        let encoded = base64::engine::general_purpose::STANDARD.encode(png);
        let decoded = decode_data_url(&format!("data:image/png;base64,{encoded}")).unwrap();
        assert_eq!(&decoded[..], png);
        assert!(decode_data_url("https://example.test/skin.png").is_none());
        assert!(decode_data_url("data:image/png,raw").is_none());
        assert!(decode_data_url("data:image/png;base64,***").is_none());
    }
}
