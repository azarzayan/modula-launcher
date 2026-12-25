//! Connects the launcher to a Modula website account.
//!
//! The website is the source of truth for the account: the user signs in there (email or
//! Discord), claims a Minecraft username and confirms the launcher's code, then the browser
//! is sent back to `{SCHEME}://link`. The launcher exchanges the code for a website session
//! and mirrors the claimed username as a local [`AccountKind::Modula`] account that launches
//! like an offline account. Usernames and skins can only be changed on the website; the
//! launcher only reads them.
//!
//! [`AccountKind::Modula`]: modula_auth::AccountKind::Modula

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use freya::prelude::*;
use freya::radio::RadioStation;
use modula_auth::MinecraftAccount;
use modula_services::website_skin::{self, WebsiteSession, WebsiteSkinError};
use tokio::sync::watch;

use crate::hooks::invalidate_auth_queries;
use crate::state::{AppChannel, AppState};

/// Waits this long before the first exchange attempt, then every [`LINK_POLL_INTERVAL_MS`].
pub const LINK_POLL_FIRST_MS: u64 = 1500;
pub const LINK_POLL_INTERVAL_MS: u64 = 2500;
/// Must match the website's link code lifetime.
pub const LINK_TTL_MS: i64 = 5 * 60 * 1000;

/// Bumped every time the website's `{SCHEME}://link` callback reaches the launcher, so a
/// waiting link panel exchanges the code right away instead of waiting for the next tick.
static CALLBACK: OnceLock<watch::Sender<u64>> = OnceLock::new();
/// Set when this process was started by the callback URL (the launcher was closed while the
/// user confirmed the code on the website).
static BOOT_CALLBACK: AtomicBool = AtomicBool::new(false);

fn callbacks() -> &'static watch::Sender<u64> {
    CALLBACK.get_or_init(|| watch::channel(0u64).0)
}

/// Wakes any open link panel so it exchanges the code right away.
pub fn notify_callback() {
    callbacks().send_modify(|generation| *generation = generation.wrapping_add(1));
}

/// A receiver for [`sleep_or_callback`]; subscribe before starting the exchange loop.
pub fn subscribe_callback() -> watch::Receiver<u64> {
    callbacks().subscribe()
}

/// Sleeps `duration`, or returns early when [`notify_callback`] fires.
pub async fn sleep_or_callback(rx: &mut watch::Receiver<u64>, duration: Duration) {
    let _ = tokio::time::timeout(duration, async {
        loop {
            if rx.changed().await.is_err() {
                std::future::pending::<()>().await;
            }
            rx.borrow_and_update();
            return;
        }
    })
    .await;
}

/// Marks that this launcher was started by the website callback.
pub fn mark_boot_callback() {
    BOOT_CALLBACK.store(true, Ordering::SeqCst);
}

/// True while a start from the website callback has not been handled by a link panel yet.
pub fn has_boot_callback() -> bool {
    BOOT_CALLBACK.load(Ordering::SeqCst)
}

/// True (once) when this launcher was started by the website callback. A panel that sees it
/// starts a fresh link so the already signed-in website completes the redirect again.
pub fn take_boot_callback() -> bool {
    BOOT_CALLBACK.swap(false, Ordering::SeqCst)
}

/// Milliseconds since the Unix epoch.
pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as i64)
        .unwrap_or(0)
}

/// The website page that signs the user in, claims a username and confirms `code`.
pub fn link_url(code: &str) -> String {
    format!(
        "{}/link?code={code}&scheme={}",
        website_skin::website_url(),
        modula_protocol::SCHEME
    )
}

/// The website dashboard, where the username and skins are managed.
pub fn manage_url() -> String {
    format!("{}/dashboard", website_skin::website_url())
}

/// What the stored website session maps to locally.
#[derive(Debug, Clone)]
pub enum SyncState {
    /// No usable website session (never linked, or the session was rejected and removed).
    Unlinked,
    /// Linked, but the website account has not claimed a Minecraft username yet.
    NeedsUsername,
    /// Linked and mirrored locally as this account.
    Linked(MinecraftAccount),
}

fn non_empty(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
}

/// Drops the mirrored Modula account (the website session is already gone) and refreshes
/// the account queries.
async fn remove_local_accounts() {
    if let Ok(state) = crate::launcher::state()
        && let Err(err) = state.auth.remove_modula_accounts().await
    {
        tracing::warn!(%err, "could not remove the local Modula account");
    }
    invalidate_auth_queries(None).await;
}

/// Mirrors the linked website account into the local account list. Reads the profile first
/// so a username claimed (or renamed) on the website is picked up; if the profile cannot be
/// fetched the username stored with the session is used.
///
/// `prefer_default` makes the Modula account the active one; pass `true` right after linking
/// and `false` for background syncs so an existing choice is not overridden.
pub async fn sync_account_from_website(
    prefer_default: bool,
) -> Result<SyncState, WebsiteSkinError> {
    let Some(session) = website_skin::load_session().await else {
        remove_local_accounts().await;
        return Ok(SyncState::Unlinked);
    };

    let profile = match website_skin::fetch_profile().await {
        Ok(profile) => {
            website_skin::remember_profile(&profile).await;
            Some(profile)
        }
        Err(err @ (WebsiteSkinError::NotLinked | WebsiteSkinError::SessionExpired)) => {
            tracing::info!(%err, "Modula website session is no longer valid");
            remove_local_accounts().await;
            return Ok(SyncState::Unlinked);
        }
        Err(err) => {
            tracing::debug!(%err, "could not refresh the Modula profile, using the stored session");
            None
        }
    };

    let username = match &profile {
        Some(profile) => profile.username.clone(),
        None => non_empty(session.username.as_deref()),
    };
    let Some(username) = username else {
        remove_local_accounts().await;
        return Ok(SyncState::NeedsUsername);
    };
    adopt_username(username, prefer_default).await
}

/// Mirrors a freshly exchanged session into the local account list.
pub async fn adopt_linked_session(
    session: &WebsiteSession,
    prefer_default: bool,
) -> Result<SyncState, WebsiteSkinError> {
    let Some(username) = non_empty(session.username.as_deref()) else {
        remove_local_accounts().await;
        return Ok(SyncState::NeedsUsername);
    };
    adopt_username(username, prefer_default).await
}

async fn adopt_username(
    username: String,
    prefer_default: bool,
) -> Result<SyncState, WebsiteSkinError> {
    let state = crate::launcher::state()
        .map_err(|err| WebsiteSkinError::Storage(err.to_string()))?;
    let account = state
        .auth
        .upsert_modula_account(username, prefer_default)
        .await
        .map_err(|err| WebsiteSkinError::Api(err.to_string()))?;
    Ok(SyncState::Linked(account))
}

/// Unlinks the launcher: forgets the website session, removes the mirrored account and its
/// published skin, and refreshes the account queries.
pub async fn unlink(station: RadioStation<AppState, AppChannel>) {
    crate::modula_skin::clear(station);
    website_skin::unlink().await;
    remove_local_accounts().await;
}

/// The website rejected the stored session: forget it and the mirrored account. The caller
/// already cleared the published skin.
pub async fn discard_session() {
    website_skin::unlink().await;
    remove_local_accounts().await;
}

/// Re-reads the account queries and republishes the active skin from the website.
pub async fn refresh_after_link(station: RadioStation<AppState, AppChannel>) {
    invalidate_auth_queries(None).await;
    crate::modula_skin::refresh_from_website(station);
}

/// Startup sync: mirrors the website account into the local list, then publishes its active
/// skin. Runs once when the launcher finishes starting.
pub fn startup_sync(station: RadioStation<AppState, AppChannel>) {
    spawn_global(async move {
        match sync_account_from_website(false).await {
            Ok(SyncState::Linked(_)) => {
                invalidate_auth_queries(None).await;
                crate::modula_skin::refresh_from_website(station);
            }
            Ok(SyncState::Unlinked | SyncState::NeedsUsername) => {
                crate::modula_skin::clear(station);
            }
            Err(err) => {
                tracing::warn!(%err, "could not sync the Modula account at startup");
                crate::modula_skin::refresh_from_website(station);
            }
        }
    });
}
