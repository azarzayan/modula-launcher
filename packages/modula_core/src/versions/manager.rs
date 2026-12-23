use serde::de::DeserializeOwned;
use tokio::sync::{Mutex, RwLock};

use crate::LauncherResult;
use crate::state::LauncherServices;
use crate::versions::arts::{ArtsManifest, VersionArts};
use crate::versions::manifest::{ReleaseTarget, RemoteMigration, VersionMetadata, VersionsManifest};
use modula_common::paths;
use modula_net::{EtagPolicy, fetch_cached};

pub struct VersionsManager {
    manifest: RwLock<VersionsManifest>,
    arts: RwLock<ArtsManifest>,
    syncing: Mutex<()>,
    added: std::sync::Mutex<Vec<ReleaseTarget>>,
}

impl VersionsManager {
    #[must_use]
    pub fn new() -> Self {
        Self {
            manifest: RwLock::new(VersionsManifest::default()),
            arts: RwLock::new(ArtsManifest::default()),
            syncing: Mutex::new(()),
            added: std::sync::Mutex::new(Vec::new()),
        }
    }

    /// Seeds from the last synced copy on disk so the UI renders stale metadata
    /// immediately instead of blocking on a request that usually 304s
    #[must_use]
    pub async fn from_cache() -> Self {
        let arts = Self::cached_arts().await;

        Self {
            manifest: RwLock::new(VersionsManifest::default()),
            arts: RwLock::new(arts.unwrap_or_default()),
            syncing: Mutex::new(()),
            added: std::sync::Mutex::new(Vec::new()),
        }
    }

    async fn cached_arts() -> Option<ArtsManifest> {
        Self::cached_json("version-arts.json", "version arts are").await
    }

    async fn cached_json<T: DeserializeOwned>(file_name: &str, what: &str) -> Option<T> {
        let path = paths::caches_dir().ok()?.join(file_name);
        let bytes = modula_io::read(&path).await.ok()?;
        match serde_json::from_slice(&bytes) {
            Ok(value) => Some(value),
            Err(err) => {
                tracing::warn!("cached {what} unreadable: {err}");
                None
            }
        }
    }

    #[tracing::instrument(level = "debug", skip(self, services))]
    pub async fn sync(&self, services: &LauncherServices) -> LauncherResult<bool> {
        let _guard = self.syncing.lock().await;

        // Modula never pulls Polyfrost/OneClient curated versions manifests; only version banner
        // artwork is synced for visual headers.
        let arts = Self::fetch_arts(services).await;
        match arts {
            Ok(Some((arts, arts_changed))) => {
                *self.arts.write().await = arts;
                Ok(arts_changed)
            }
            Ok(None) => {
                tracing::debug!("skipping version arts sync; no remote or cached arts available");
                Ok(false)
            }
            Err(err) => {
                tracing::warn!(
                    "version arts sync failed, art falls back to the bundled background: {err}"
                );
                Ok(false)
            }
        }
    }

    pub async fn metadata(&self, meta_url_base: &str) -> Vec<VersionMetadata> {
        self.manifest.read().await.metadata(meta_url_base)
    }

    pub async fn arts(&self, meta_url_base: &str) -> VersionArts {
        let arts = self.arts.read().await;
        VersionArts::new(&arts, meta_url_base)
    }

    pub async fn migrations(&self) -> Vec<RemoteMigration> {
        self.manifest.read().await.migrations.clone()
    }

    pub async fn shows_initial_migration(&self, target: &ReleaseTarget) -> bool {
        self.manifest.read().await.shows_initial_migration(target)
    }

    pub fn take_added_versions(&self) -> Vec<ReleaseTarget> {
        std::mem::take(
            &mut *self
                .added
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        )
    }

    #[tracing::instrument(level = "debug", skip(services))]
    async fn fetch_arts(
        services: &LauncherServices,
    ) -> LauncherResult<Option<(ArtsManifest, bool)>> {
        Self::fetch_json(services, "version-arts.json", "arts.json").await
    }

    async fn fetch_json<T: DeserializeOwned>(
        services: &LauncherServices,
        file_name: &str,
        remote_name: &str,
    ) -> LauncherResult<Option<(T, bool)>> {
        let path = paths::caches_dir()?.join(file_name);
        let url = format!(
            "{}/oneclient/versions/{remote_name}",
            services.requester.config().meta_url_base
        );

        let Some(fetched) =
            fetch_cached(&services.requester, &url, &path, EtagPolicy::CommitNow).await?
        else {
            return Ok(None);
        };

        Ok(Some((fetched.json()?, fetched.changed)))
    }
}

impl Default for VersionsManager {
    fn default() -> Self {
        Self::new()
    }
}
