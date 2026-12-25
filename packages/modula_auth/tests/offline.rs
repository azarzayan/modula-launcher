use chrono::{TimeDelta, Utc};
use modula_auth::{AccountKind, CredentialsStore, offline_account, offline_uuid};
use uuid::Uuid;

/// Points the process-wide launcher dir at a fresh temp dir. The returned guard serialises
/// tests that touch it: they run in parallel in one process, and a reload must not read a
/// dir another test just switched to.
fn isolate_launcher_dir() -> std::sync::MutexGuard<'static, ()> {
    static DIR_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let guard = DIR_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    modula_common::paths::set_launcher_dir(
        std::env::temp_dir().join(format!("modula-auth-test-{}", Uuid::new_v4())),
    );
    guard
}

fn fake_microsoft_account(username: &str) -> modula_auth::MinecraftAccount {
    let mut account = offline_account(username.to_string());
    account.kind = AccountKind::Microsoft;
    account.access_token = "access".into();
    account.refresh_token = "refresh".into();
    account
}

#[test]
fn offline_uuid_matches_vanilla_algorithm() {
    let id = offline_uuid("Notch");

    assert_eq!(
        id,
        Uuid::parse_str("b50ad385-829d-3141-a216-7e7d7539ba7f").unwrap()
    );
    assert_ne!(id, offline_uuid("Steve"));
}

#[tokio::test]
async fn offline_account_allowed_without_microsoft() {
    let _guard = isolate_launcher_dir();

    let mut store = CredentialsStore::default();
    let offline = store.add_offline_account("Steve".into()).unwrap();

    assert_eq!(offline.kind, AccountKind::Offline);
    assert_eq!(offline.username, "Steve");
    assert_eq!(store.default_user, Some(offline.id));
    assert_eq!(
        store.default_account().await.unwrap().map(|a| a.id),
        Some(offline.id)
    );
}

#[tokio::test]
async fn offline_account_allowed_when_microsoft_exists() {
    let _guard = isolate_launcher_dir();

    let mut store = CredentialsStore::default();
    let msa = fake_microsoft_account("MsaUser");
    store.users.insert(msa.id, msa);

    let offline = store.add_offline_account("Steve".into()).unwrap();
    assert_eq!(offline.kind, AccountKind::Offline);
    assert_eq!(offline.username, "Steve");
}

#[tokio::test]
async fn default_offline_survives_when_last_microsoft_removed() {
    let _guard = isolate_launcher_dir();

    let mut store = CredentialsStore::default();
    let msa = fake_microsoft_account("MsaUser");
    let msa_id = msa.id;
    store.users.insert(msa_id, msa);

    let offline = store.add_offline_account("Steve".into()).unwrap();
    store.default_user = Some(offline.id);
    store.users.remove(&msa_id);

    let active = store.default_account().await.unwrap().expect("offline stays active");
    assert_eq!(active.id, offline.id);
    assert_eq!(active.kind, AccountKind::Offline);
}

#[tokio::test]
async fn auth_service_launches_offline_without_microsoft() {
    let mut store = CredentialsStore::default();
    let offline = store.add_offline_account("Steve".into()).unwrap();

    let (events, _rx) = modula_events::EventBus::channel();
    let net = modula_net::RequestClient::new(modula_net::NetConfig::default()).unwrap();
    let service = modula_auth::AuthService::with_store(store, net, events);

    let launched = service
        .default_account_for_launch()
        .await
        .unwrap()
        .expect("offline account should be launchable");
    assert_eq!(launched.id, offline.id);
    assert_eq!(launched.kind, AccountKind::Offline);
}

#[test]
fn token_expiring_imminently_counts_as_expired() {
    let mut account = fake_microsoft_account("MsaUser");

    account.expires = Utc::now() + TimeDelta::hours(1);
    assert!(!account.is_expired(), "a token with an hour left is usable");

    account.expires = Utc::now() + TimeDelta::seconds(5);
    assert!(
        account.is_expired(),
        "a token about to lapse must be renewed before launching"
    );

    account.expires = Utc::now() - TimeDelta::hours(1);
    assert!(account.is_expired());
}

#[tokio::test]
async fn default_account_returns_expired_token_without_refreshing() {
    let _guard = isolate_launcher_dir();

    let mut store = CredentialsStore::default();
    let mut msa = fake_microsoft_account("MsaUser");
    msa.expires = Utc::now() - TimeDelta::hours(5);
    let msa_id = msa.id;
    store.users.insert(msa_id, msa);

    store.default_user = Some(msa_id);

    let account = store
        .default_account()
        .await
        .expect("an expired token must not fail the read path")
        .expect("the only account should be the default");

    assert_eq!(account.id, msa_id);
    assert!(account.is_expired());
}

#[tokio::test]
async fn signed_out_account_stays_listed_and_default() {
    let _guard = isolate_launcher_dir();

    let mut store = CredentialsStore::default();
    let msa = fake_microsoft_account("MsaUser");
    let msa_id = msa.id;
    store.users.insert(msa_id, msa);
    store.default_user = Some(msa_id);

    store.mark_signed_out(msa_id).await.unwrap();

    let reloaded = CredentialsStore::load().await.unwrap();
    let account = reloaded.get_account(msa_id).expect("entry must survive");
    assert!(account.needs_sign_in());
    assert!(
        !account.refresh_token.is_empty(),
        "the refresh token is kept so the next renewal can retry it"
    );
    assert!(account.access_token.is_empty());
    assert_eq!(reloaded.default_user, Some(msa_id));
}

#[test]
fn accounts_saved_before_the_flag_existed_load_as_signed_in() {
    let account: modula_auth::MinecraftAccount = serde_json::from_str(&format!(
        r#"{{"id":"{}","username":"MsaUser","access_token":"a","refresh_token":"r","expires":"2026-01-01T00:00:00Z","kind":"microsoft"}}"#,
        Uuid::new_v4()
    ))
    .unwrap();

    assert!(!account.needs_sign_in());
}

#[test]
fn offline_accounts_never_need_sign_in() {
    let mut account = offline_account("Steve".into());
    account.signed_out = true;

    assert!(!account.needs_sign_in());
}

#[tokio::test]
async fn modula_account_is_mirrored_and_becomes_default_when_none_exists() {
    let _guard = isolate_launcher_dir();

    let mut store = CredentialsStore::default();
    let first = store
        .upsert_modula_account_and_save("Steve".into(), false)
        .await
        .unwrap();
    assert_eq!(first.kind, AccountKind::Modula);
    assert_eq!(store.default_user, Some(first.id));

    // A new username replaces the old entry instead of adding a second Modula account
    let renamed = store
        .upsert_modula_account_and_save("Alex".into(), true)
        .await
        .unwrap();
    assert_eq!(renamed.username, "Alex");
    assert_ne!(renamed.id, first.id);
    assert_eq!(store.list_accounts().len(), 1);
    assert_eq!(store.default_user, Some(renamed.id));

    // Syncing the same username again is a no-op that keeps the default slot
    let again = store
        .upsert_modula_account_and_save("Alex".into(), false)
        .await
        .unwrap();
    assert_eq!(again.id, renamed.id);
    assert_eq!(store.default_user, Some(renamed.id));
    assert_eq!(store.list_accounts().len(), 1);
    assert!(store.get_account(renamed.id).is_some());
}

#[tokio::test]
async fn website_sync_does_not_steal_the_default_from_another_account() {
    let _guard = isolate_launcher_dir();

    let mut store = CredentialsStore::default();
    let msa = fake_microsoft_account("MsaUser");
    let msa_id = msa.id;
    store.users.insert(msa_id, msa);
    store.default_user = Some(msa_id);

    let modula = store
        .upsert_modula_account_and_save("Steve".into(), false)
        .await
        .unwrap();
    assert_eq!(store.default_user, Some(msa_id));

    // A fresh link from the launcher does make it active
    let modula = store
        .upsert_modula_account_and_save("Steve".into(), true)
        .await
        .unwrap();
    assert_eq!(store.default_user, Some(modula.id));
    assert!(store.get_account(msa_id).is_some());
    assert!(store.get_account(modula.id).is_some());
    assert_eq!(store.list_accounts().len(), 2);
}

#[tokio::test]
async fn modula_username_cannot_collide_with_another_account() {
    let _guard = isolate_launcher_dir();

    let mut store = CredentialsStore::default();
    let msa = fake_microsoft_account("MsaUser");
    store.users.insert(msa.id, msa);

    let err = store
        .upsert_modula_account_and_save("msauser".into(), true)
        .await
        .unwrap_err();
    assert!(
        matches!(err, modula_auth::AuthError::DuplicateUsername { .. }),
        "{err}"
    );
    assert_eq!(store.list_accounts().len(), 1);
    assert_eq!(store.default_user, None);
}

#[tokio::test]
async fn modula_account_survives_a_reload() {
    let _guard = isolate_launcher_dir();

    let mut store = CredentialsStore::default();
    let modula = store
        .upsert_modula_account_and_save("NoveOp".into(), true)
        .await
        .unwrap();
    store
        .add_offline_account_and_save("Steve".into())
        .await
        .unwrap();

    let mut reloaded = CredentialsStore::load().await.unwrap();
    let accounts = reloaded.list_accounts();
    assert_eq!(accounts.len(), 2);
    let stored_modula = accounts
        .iter()
        .find(|a| a.kind == AccountKind::Modula)
        .expect("the Modula account must load back with its kind intact");
    assert_eq!(stored_modula.id, modula.id);
    assert_eq!(stored_modula.username, "NoveOp");
    assert_eq!(
        reloaded.resolve_default_id().await.unwrap(),
        Some(modula.id)
    );
}

#[tokio::test]
async fn startup_sync_keeps_a_saved_modula_account() {
    let _guard = isolate_launcher_dir();

    let mut store = CredentialsStore::default();
    let modula = store
        .upsert_modula_account_and_save("NoveOp".into(), false)
        .await
        .unwrap();

    // Next launch: the store is read from disk and the startup sync mirrors the same
    // username again. The account must stay listed, active and untouched on disk.
    let mut reloaded = CredentialsStore::load().await.unwrap();
    let again = reloaded
        .upsert_modula_account_and_save("NoveOp".into(), false)
        .await
        .unwrap();
    assert_eq!(again.id, modula.id);
    assert_eq!(reloaded.list_accounts().len(), 1);
    assert!(reloaded.get_account(modula.id).is_some());
    assert_eq!(
        reloaded.resolve_default_id().await.unwrap(),
        Some(modula.id)
    );

    let persisted = CredentialsStore::load().await.unwrap();
    assert_eq!(persisted.list_accounts().len(), 1);
    assert!(persisted.get_account(modula.id).is_some());
}

#[tokio::test]
async fn unknown_account_kind_does_not_wipe_the_other_accounts() {
    let _guard = isolate_launcher_dir();
    let path = modula_common::paths::auth_file().unwrap();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();

    let msa = fake_microsoft_account("MsaUser");
    let msa_id = msa.id;
    let unknown_id = Uuid::new_v4();

    let mut users = serde_json::Map::new();
    users.insert(
        msa_id.to_string(),
        serde_json::to_value(&msa).unwrap(),
    );
    // Written by a newer build: this launcher does not know the kind.
    users.insert(
        unknown_id.to_string(),
        serde_json::json!({
            "id": unknown_id,
            "username": "FutureUser",
            "access_token": "",
            "refresh_token": "",
            "expires": "2030-01-01T00:00:00Z",
            "kind": "future_kind"
        }),
    );
    let document = serde_json::json!({
        "users": serde_json::Value::Object(users),
        "default_user": unknown_id
    });
    std::fs::write(&path, serde_json::to_vec(&document).unwrap()).unwrap();

    let mut store = CredentialsStore::load().await.unwrap();
    assert!(
        store.get_account(msa_id).is_some(),
        "the readable account must survive an unreadable sibling entry"
    );
    assert!(
        store.get_account(unknown_id).is_none(),
        "the unknown entry is skipped"
    );
    // The stored default pointed at the skipped entry; it must fall back, not hide the rest.
    assert_eq!(store.resolve_default_id().await.unwrap(), Some(msa_id));
}

#[tokio::test]
async fn unreadable_auth_file_is_backed_up_before_it_is_replaced() {
    let _guard = isolate_launcher_dir();
    let path = modula_common::paths::auth_file().unwrap();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let original = b"{ not valid credentials";
    std::fs::write(&path, original).unwrap();

    let mut store = CredentialsStore::load().await.unwrap();
    assert!(store.list_accounts().is_empty());

    let find_backups = || {
        let mut backups: Vec<std::path::PathBuf> = std::fs::read_dir(path.parent().unwrap())
            .unwrap()
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.path())
            .filter(|entry| {
                entry
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("auth.json.unreadable-")
            })
            .collect();
        backups.sort();
        backups
    };

    let backups = find_backups();
    assert_eq!(backups.len(), 1, "the unreadable file is kept as a backup");
    assert_eq!(std::fs::read(&backups[0]).unwrap(), original);

    // The launcher keeps working and saves over auth.json; the backup is left untouched.
    store
        .add_offline_account_and_save("Steve".into())
        .await
        .unwrap();
    assert_eq!(std::fs::read(&backups[0]).unwrap(), original);
    let reloaded = CredentialsStore::load().await.unwrap();
    assert_eq!(reloaded.list_accounts().len(), 1);
}

#[tokio::test]
async fn removing_modula_accounts_drops_only_the_modula_entry() {
    let _guard = isolate_launcher_dir();

    let mut store = CredentialsStore::default();
    let msa = fake_microsoft_account("MsaUser");
    let msa_id = msa.id;
    store.users.insert(msa_id, msa);
    let modula = store
        .upsert_modula_account_and_save("Steve".into(), true)
        .await
        .unwrap();
    assert_eq!(store.default_user, Some(modula.id));

    store.remove_modula_accounts_and_save().await.unwrap();
    assert_eq!(store.list_accounts().len(), 1);
    assert!(store.get_account(msa_id).is_some());
    assert_eq!(store.default_user, Some(msa_id));

    // Unlinking twice is harmless
    store.remove_modula_accounts_and_save().await.unwrap();
    assert_eq!(store.list_accounts().len(), 1);
}
