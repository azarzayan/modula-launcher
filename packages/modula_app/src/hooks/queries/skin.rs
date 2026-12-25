use bytes::Bytes;
use freya::prelude::*;

use crate::AppAssets;

pub fn use_player_skin(uuid: String) -> (Bytes, bool) {
    // The linked Modula website skin belongs to the Modula account only: every other
    // account (Microsoft, offline) keeps its own skin even while the launcher is linked.
    // Every hook below still runs unconditionally so the hook order never changes.
    let accounts = crate::hooks::try_accounts(&crate::hooks::use_accounts()).unwrap_or_default();
    let website_skin = crate::hooks::use_modula_skin();
    let modula_skin = website_skin.filter(|_| {
        accounts
            .iter()
            .any(|account| account.is_modula() && account.id.to_string() == uuid)
    });

    // A blank uuid is the preview sentinel `use_player_profile` answers with a
    // placeholder: the Modula skin replaces the local account, so skip its lookup.
    let lookup_uuid = if modula_skin.is_some() {
        String::new()
    } else {
        uuid.clone()
    };
    let profile = super::use_player_profile(lookup_uuid, None::<String>);

    let (skin_url, is_slim) = crate::hooks::settled_or_loading(&profile)
        .map_or((None, false), |profile| (profile.skin_url, profile.is_slim));

    let skin_query = super::use_cached_image(skin_url.clone(), 256);

    let steve = use_memo(|| AppAssets::get_bytes("steve.png").unwrap_or_default());
    let alex = use_memo(|| AppAssets::get_bytes("alex.png").unwrap_or_default());

    if let Some(skin) = modula_skin {
        return (skin.bytes, skin.slim);
    }

    let default_slim = (java_string_hash(&uuid) & 1) == 1;

    match crate::hooks::loaded_image(skin_url.as_deref(), &skin_query) {
        Some((_, bytes)) => (bytes, is_slim),
        None if default_slim => (alex.read().clone(), true),
        None => (steve.read().clone(), false),
    }
}

fn java_string_hash(s: &str) -> i32 {
    let mut h: i32 = 0;
    for c in s.encode_utf16() {
        h = h.wrapping_mul(31).wrapping_add(c as i32);
    }
    h
}
