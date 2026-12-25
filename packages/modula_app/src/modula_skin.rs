//! Publishes the linked Modula account's active website skin into
//! [`AppChannel::ModulaSkin`] so the launcher's own player previews (dock avatar,
//! Accounts hero, account switcher) wear it instead of the local Minecraft account.
//!
//! The gallery is the source of truth. Callers that just loaded or changed it pass it
//! to [`publish`]; startup calls [`refresh_from_website`] once. Image bytes are fetched
//! off the UI thread and written back on it, and only the newest request may write so a
//! slow download cannot overwrite a newer selection or an unlink.

use std::sync::atomic::{AtomicU64, Ordering};

use freya::prelude::*;
use freya::radio::RadioStation;
use modula_services::website_skin::{self, SkinGallery, WebsiteSkinError};

use crate::state::{AppChannel, AppState, ModulaSkinState};

/// Bumped by every publish or clear; a finished download writes only if still current.
static GENERATION: AtomicU64 = AtomicU64::new(0);

fn next_generation() -> u64 {
    GENERATION.fetch_add(1, Ordering::SeqCst) + 1
}

fn store(station: RadioStation<AppState, AppChannel>, skin: Option<ModulaSkinState>) {
    let mut station = station;
    let mut guard = station.write_channel(AppChannel::ModulaSkin);
    guard.modula_skin = skin;
}

/// Removes any published Modula skin (unlinked, rejected session, or no active skin).
pub fn clear(station: RadioStation<AppState, AppChannel>) {
    next_generation();
    if station.peek().modula_skin.is_some() {
        store(station, None);
    }
}

/// Publishes the active skin of `gallery`, or clears the published skin when the
/// gallery has none. Re-downloads only when the active skin changed.
pub fn publish(station: RadioStation<AppState, AppChannel>, gallery: Option<&SkinGallery>) {
    let Some(entry) = gallery.and_then(SkinGallery::active).cloned() else {
        clear(station);
        return;
    };

    {
        let state = station.peek();
        if let Some(current) = &state.modula_skin
            && current.skin_id == entry.skin_id
            && current.skin_url == entry.skin_url
            && current.slim == entry.is_slim()
        {
            return;
        }
    }

    let generation = next_generation();
    let slim = entry.is_slim();
    let skin_id = entry.skin_id;
    let skin_url = entry.skin_url;

    spawn_global(async move {
        let result = website_skin::fetch_skin_png(&skin_url).await;
        if GENERATION.load(Ordering::SeqCst) != generation {
            // Superseded by a newer selection or an unlink while downloading.
            return;
        }
        match result {
            Ok(bytes) => store(
                station,
                Some(ModulaSkinState {
                    skin_id,
                    skin_url,
                    slim,
                    bytes,
                }),
            ),
            Err(err) => {
                // Keep whatever was published: the previous skin beats falling back
                // to the local account for a transient download hiccup.
                tracing::warn!(skin_id = %skin_id, %err, "could not load Modula skin image");
            }
        }
    });
}

/// Loads the gallery from the website once and publishes its active skin. Does nothing
/// when the launcher is not linked.
pub fn refresh_from_website(station: RadioStation<AppState, AppChannel>) {
    spawn_global(async move {
        match website_skin::fetch_gallery().await {
            Ok(gallery) => publish(station, Some(&gallery)),
            Err(err) => {
                if !matches!(err, WebsiteSkinError::NotLinked) {
                    tracing::debug!(%err, "Modula skin gallery not loaded at startup");
                }
                clear(station);
            }
        }
    });
}
