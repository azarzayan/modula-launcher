use std::collections::HashMap;
use std::path::Path;
use std::time::SystemTime;

use serde_json::Value;
use uuid::Uuid;

use modula_common::paths;

use crate::data::{AccountKind, MinecraftAccount};
use crate::error::{AuthError, AuthResult};
use crate::offline::{modula_account, offline_account, validate_offline_username};

#[derive(Debug, serde::Serialize, serde::Deserialize, Default)]
pub struct CredentialsStore {
    pub users: HashMap<Uuid, MinecraftAccount>,
    pub default_user: Option<Uuid>,
    #[serde(skip)]
    disk_backed: bool,
    #[serde(skip)]
    disk_stamp: Option<(SystemTime, u64)>,
}

/// The on-disk shape read leniently: each account is parsed on its own, so one entry this
/// build does not understand (a newer account kind, a damaged entry) only drops that entry
/// instead of the whole store.
#[derive(Debug, serde::Deserialize)]
struct RawCredentialsStore {
    #[serde(default)]
    users: HashMap<String, Value>,
    #[serde(default)]
    default_user: Option<String>,
}

enum ReadOutcome {
    Missing,
    Loaded(CredentialsStore),
    Unreadable { reason: String },
}

impl CredentialsStore {
    #[tracing::instrument(level = "debug")]
    pub async fn load() -> AuthResult<Self> {
        let path = paths::auth_file()?;
        let disk_stamp = stamp(&path);
        let mut store = match Self::read(&path).await {
            ReadOutcome::Loaded(store) => store,
            ReadOutcome::Missing => Self::default(),
            ReadOutcome::Unreadable { reason } => {
                tracing::error!(
                    %reason,
                    "failed to read auth file; backing it up before a save can replace it"
                );
                backup_unreadable(&path).await;
                Self::default()
            }
        };
        store.disk_backed = true;
        store.disk_stamp = disk_stamp;
        Ok(store)
    }

    async fn read(path: &Path) -> ReadOutcome {
        if !path.exists() {
            return ReadOutcome::Missing;
        }

        // Older builds left the file readable by everyone
        if let Err(err) = modula_io::set_owner_only(path) {
            tracing::warn!("failed to restrict the auth file to its owner: {err}");
        }

        let bytes = match modula_io::read(path).await {
            Ok(bytes) => bytes,
            Err(err) => return ReadOutcome::Unreadable { reason: err.to_string() },
        };

        match parse_store(&bytes) {
            Ok(store) => ReadOutcome::Loaded(store),
            Err(err) => ReadOutcome::Unreadable { reason: err.to_string() },
        }
    }

    pub async fn reload_if_changed(&mut self) {
        if !self.disk_backed {
            return;
        }
        let Ok(path) = paths::auth_file() else {
            return;
        };
        let disk_stamp = stamp(&path);
        if disk_stamp.is_none() || disk_stamp == self.disk_stamp {
            return;
        }

        tracing::debug!("auth file changed on disk, reloading");
        self.disk_stamp = disk_stamp;
        match Self::read(&path).await {
            ReadOutcome::Loaded(fresh) => {
                self.users = fresh.users;
                self.default_user = fresh.default_user;
            }
            ReadOutcome::Missing => {}
            ReadOutcome::Unreadable { reason } => {
                tracing::warn!(
                    %reason,
                    "keeping the in-memory accounts; the auth file on disk is unreadable"
                );
                backup_unreadable(&path).await;
            }
        }
    }

    #[tracing::instrument(level = "debug", skip_all)]
    pub async fn save(&mut self) -> AuthResult<()> {
        let path = paths::auth_file()?;

        modula_io::write_json_atomic_private(&path, &*self).await?;
        self.disk_stamp = stamp(&path);
        Ok(())
    }

    pub fn has_microsoft_account(&self) -> bool {
        self.users
            .values()
            .any(|account| account.kind == AccountKind::Microsoft)
    }

    pub fn list_accounts(&self) -> Vec<MinecraftAccount> {
        self.users.values().cloned().collect()
    }

    pub fn get_account(&self, id: Uuid) -> Option<&MinecraftAccount> {
        self.users.get(&id)
    }

    #[tracing::instrument(level = "debug", skip_all, fields(username = %account.username))]
    pub async fn commit_account(
        &mut self,
        account: MinecraftAccount,
    ) -> AuthResult<MinecraftAccount> {
        self.users.insert(account.id, account.clone());

        if self.default_user.is_none() {
            self.default_user = Some(account.id);
        }

        self.save().await?;
        tracing::debug!("committed account to credentials store");
        Ok(account)
    }

    pub fn add_offline_account(&mut self, username: String) -> AuthResult<MinecraftAccount> {
        let account = self.insert_offline_account(username)?;
        Ok(account)
    }

    #[tracing::instrument(level = "debug", skip(self), fields(username = %username))]
    pub async fn add_offline_account_and_save(
        &mut self,
        username: String,
    ) -> AuthResult<MinecraftAccount> {
        let account = self.insert_offline_account(username)?;
        self.save().await?;
        Ok(account)
    }

    fn insert_offline_account(&mut self, username: String) -> AuthResult<MinecraftAccount> {
        validate_offline_username(&username)?;

        if self
            .users
            .values()
            .any(|u| u.username.eq_ignore_ascii_case(&username))
        {
            return Err(AuthError::DuplicateUsername { username });
        }

        let account = offline_account(username);
        self.users.insert(account.id, account.clone());
        if self.default_user.is_none() {
            self.default_user = Some(account.id);
        }
        Ok(account)
    }

    /// Keeps exactly one entry for the linked Modula account, mirroring the username claimed
    /// on the website. `prefer_default` makes it the active account (a fresh link); otherwise
    /// it only takes the default slot when nothing else holds it.
    #[tracing::instrument(level = "debug", skip(self), fields(username = %username))]
    pub async fn upsert_modula_account_and_save(
        &mut self,
        username: String,
        prefer_default: bool,
    ) -> AuthResult<MinecraftAccount> {
        validate_offline_username(&username)?;

        if self
            .users
            .values()
            .any(|u| u.kind != AccountKind::Modula && u.username.eq_ignore_ascii_case(&username))
        {
            return Err(AuthError::DuplicateUsername { username });
        }

        let account = modula_account(username);
        let existing_modula: Vec<Uuid> = self
            .users
            .iter()
            .filter(|(_, u)| u.kind == AccountKind::Modula)
            .map(|(id, _)| *id)
            .collect();
        let previous_default = self.default_user;
        let previous_default_was_modula = previous_default
            .and_then(|id| self.users.get(&id))
            .is_some_and(|u| u.kind == AccountKind::Modula);
        let keep_existing = existing_modula == [account.id]
            && self
                .users
                .get(&account.id)
                .is_some_and(|u| u.username == account.username);

        // The exact same Modula entry is already stored: leave it untouched, otherwise
        // dropping every Modula entry below would remove it without re-inserting it
        if !keep_existing {
            self.users.retain(|_, u| u.kind != AccountKind::Modula);
            self.users.insert(account.id, account.clone());
        }

        if prefer_default
            || previous_default.is_none()
            || previous_default_was_modula
            || previous_default.is_some_and(|id| !self.users.contains_key(&id))
        {
            self.default_user = Some(account.id);
        }
        let default_changed = self.default_user != previous_default;

        if !keep_existing || default_changed {
            self.save().await?;
        }
        Ok(account)
    }

    /// Forgets the Modula account when the launcher is unlinked from the website.
    #[tracing::instrument(level = "debug", skip_all)]
    pub async fn remove_modula_accounts_and_save(&mut self) -> AuthResult<()> {
        let before = self.users.len();
        self.users.retain(|_, u| u.kind != AccountKind::Modula);
        if self.users.len() == before {
            return Ok(());
        }

        if self
            .default_user
            .is_some_and(|id| !self.users.contains_key(&id))
        {
            self.default_user = self.users.keys().copied().next();
        }
        self.save().await?;
        Ok(())
    }

    #[tracing::instrument(level = "debug", skip_all, fields(%account.id))]
    pub async fn commit_refreshed_account(&mut self, account: MinecraftAccount) -> AuthResult<()> {
        self.users.insert(account.id, account);
        self.save().await?;
        tracing::debug!("stored refreshed Microsoft account");
        Ok(())
    }

    /// Keeps the entry and its default slot so the UI can offer a sign-in for
    /// this exact account The refresh token is kept too Microsoft sometimes
    /// rejects a good one and the next renewal retries it
    #[tracing::instrument(level = "debug", skip(self), fields(%id))]
    pub async fn mark_signed_out(&mut self, id: Uuid) -> AuthResult<()> {
        let Some(account) = self.users.get_mut(&id) else {
            return Err(AuthError::AccountNotFound(id));
        };

        account.signed_out = true;
        account.access_token.clear();
        self.save().await?;
        Ok(())
    }

    /// Debug aid swaps in a token Microsoft will reject and backdates expiry so
    /// the next launch walks the real `invalid_grant` path
    #[tracing::instrument(level = "debug", skip(self), fields(%id))]
    pub async fn corrupt_refresh_token(&mut self, id: Uuid) -> AuthResult<()> {
        let Some(account) = self.users.get_mut(&id) else {
            return Err(AuthError::AccountNotFound(id));
        };

        account.refresh_token = "modula-debug-invalid-refresh-token".to_string();
        account.expires = chrono::DateTime::UNIX_EPOCH;
        self.save().await?;
        Ok(())
    }

    #[tracing::instrument(level = "debug", skip(self), fields(%id))]
    pub async fn remove_account(&mut self, id: Uuid) -> AuthResult<Option<MinecraftAccount>> {
        let removed = self.users.remove(&id);

        if self.default_user == Some(id) {
            self.default_user = self.users.keys().copied().next();
        }

        self.save().await?;
        Ok(removed)
    }

    #[tracing::instrument(level = "debug", skip(self), fields(?id))]
    pub async fn set_default_user(&mut self, id: Option<Uuid>) -> AuthResult<()> {
        if let Some(id) = id
            && !self.users.contains_key(&id)
        {
            return Err(AuthError::AccountNotFound(id));
        }

        self.default_user = id;
        self.save().await?;
        Ok(())
    }

    #[tracing::instrument(level = "debug", skip_all)]
    pub async fn resolve_default_id(&mut self) -> AuthResult<Option<Uuid>> {
        // A default that points at an entry that is gone (removed elsewhere, or skipped
        // while reading) falls back to any stored account instead of hiding all of them.
        let id = self
            .default_user
            .filter(|id| self.users.contains_key(id))
            .or_else(|| self.users.keys().copied().next());

        let Some(id) = id else {
            return Ok(None);
        };

        if self.default_user != Some(id) {
            self.default_user = Some(id);
            self.save().await?;
        }

        Ok(Some(id))
    }

    /// Never touches the network callers that need a usable token go through
    /// [`crate::AuthService::account_for_launch`]
    #[tracing::instrument(level = "debug", skip_all)]
    pub async fn default_account(&mut self) -> AuthResult<Option<MinecraftAccount>> {
        let Some(id) = self.resolve_default_id().await? else {
            return Ok(None);
        };
        let Some(account) = self.users.get(&id).cloned() else {
            return Ok(None);
        };

        Ok(Some(account))
    }
}

/// A transient failure must keep the existing token discarding it because
/// Wi-Fi dropped would sign the user out of a working account
pub(crate) fn is_transient_auth_error(err: &AuthError) -> bool {
    matches!(
        err,
        AuthError::Minecraft(crate::error::MinecraftAuthError::RequestError { source, .. })
            if source.is_connect() || source.is_timeout()
    )
}

fn stamp(path: &Path) -> Option<(SystemTime, u64)> {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

/// Parses the auth file one account at a time. An entry whose `kind` (or any other field)
/// this build cannot read is skipped with a warning; the other accounts stay usable. Only
/// a file that is not a credentials document at all fails here.
fn parse_store(bytes: &[u8]) -> Result<CredentialsStore, serde_json::Error> {
    let raw: RawCredentialsStore = serde_json::from_slice(bytes)?;
    let mut store = CredentialsStore::default();

    for (key, value) in raw.users {
        let Ok(id) = Uuid::parse_str(&key) else {
            tracing::warn!(account = %key, "skipping an auth entry with an invalid account id");
            continue;
        };
        match serde_json::from_value::<MinecraftAccount>(value) {
            Ok(mut account) => {
                // The map key is the identity of the entry; keep the two in step.
                account.id = id;
                store.users.insert(id, account);
            }
            Err(err) => {
                tracing::warn!(%err, %id, "skipping an auth entry this build cannot read");
            }
        }
    }

    store.default_user = raw
        .default_user
        .as_deref()
        .and_then(|key| Uuid::parse_str(key).ok())
        .filter(|id| store.users.contains_key(id));

    Ok(store)
}

/// Keeps a copy of an auth file that could not be read before the launcher saves over it,
/// so its accounts can still be recovered by hand.
async fn backup_unreadable(path: &Path) {
    let stamp = chrono::Utc::now().format("%Y%m%d-%H%M%S");
    let backup = path.with_file_name(format!("auth.json.unreadable-{stamp}.bak"));
    match tokio::fs::copy(path, &backup).await {
        Ok(_) => {
            let _ = modula_io::set_owner_only(&backup);
            tracing::warn!(path = %backup.display(), "kept a backup of the unreadable auth file");
        }
        Err(err) => tracing::warn!(%err, "could not back up the unreadable auth file"),
    }
}
