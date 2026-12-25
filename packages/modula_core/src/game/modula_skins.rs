//! The client-side Modula Skins mod ships with the launcher: one jar per
//! supported Minecraft version, installed into every Fabric cluster whose
//! version matches and whose loader is new enough.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use modula_common::domain::{ContentType, GameLoader};
use modula_common::paths;
use modula_content::bundles::remove_artifact_from_cluster;
use modula_content::packages::store::manifest::{self, ManifestEntry, MaterializedManifest};
use modula_content::packages::store::{link_or_copy, remove_entry};
use modula_content::packages::{LinkedArtifactInfo, PackageStore};
use modula_db::dao::cluster_flag::{self as flag_dao, ClusterFlag};

use super::fabric;
use super::shared_dir;
use crate::LauncherResult;
use crate::clusters::Cluster;
use crate::state::{LauncherServices, LauncherState};

pub(crate) const MOD_ID: &str = "modula_skins";

/// The mod declares `fabricloader: >=0.20.1` in its manifest
pub(crate) const MIN_LOADER_VERSION: (u32, u32, u32) = (0, 20, 1);

const STAGING_DIR: &str = "modula-skins";

pub(crate) struct BundledJar {
    pub(crate) mc_version: &'static str,
    pub(crate) file_name: &'static str,
    pub(crate) bytes: &'static [u8],
}

const BUNDLED: &[BundledJar] = &[
    BundledJar {
        mc_version: "26.1",
        file_name: "modula-skins-mc26.1-1.0.0.jar",
        bytes: include_bytes!("../../assets/modula-skins/modula-skins-mc26.1-1.0.0.jar"),
    },
    BundledJar {
        mc_version: "26.1.1",
        file_name: "modula-skins-mc26.1.1-1.0.0.jar",
        bytes: include_bytes!("../../assets/modula-skins/modula-skins-mc26.1.1-1.0.0.jar"),
    },
    BundledJar {
        mc_version: "26.1.2",
        file_name: "modula-skins-mc26.1.2-1.0.0.jar",
        bytes: include_bytes!("../../assets/modula-skins/modula-skins-mc26.1.2-1.0.0.jar"),
    },
    BundledJar {
        mc_version: "26.2",
        file_name: "modula-skins-mc26.2-1.0.0.jar",
        bytes: include_bytes!("../../assets/modula-skins/modula-skins-mc26.2-1.0.0.jar"),
    },
    BundledJar {
        mc_version: "26.3",
        file_name: "modula-skins-mc26.3-1.0.0.jar",
        bytes: include_bytes!("../../assets/modula-skins/modula-skins-mc26.3-1.0.0.jar"),
    },
    BundledJar {
        mc_version: "26.4",
        file_name: "modula-skins-mc26.4-1.0.0.jar",
        bytes: include_bytes!("../../assets/modula-skins/modula-skins-mc26.4-1.0.0.jar"),
    },
    BundledJar {
        mc_version: "26.4.1",
        file_name: "modula-skins-mc26.4.1-1.0.0.jar",
        bytes: include_bytes!("../../assets/modula-skins/modula-skins-mc26.4.1-1.0.0.jar"),
    },
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LaunchPlan {
    pub(crate) hash: String,
    pub(crate) file_name: String,
}

static ENSURE_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Why the bundled mod can or cannot be installed into an instance
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Availability {
    Supported,
    NeedsFabric,
    UnsupportedVersion,
    NeedsNewerLoader,
}

pub(crate) fn jar_for_mc_version(mc_version: &str) -> Option<&'static BundledJar> {
    let wanted = modula_common::version::normalize_mc_version_input(mc_version);
    BUNDLED.iter().find(|jar| jar.mc_version == wanted)
}

fn bundled_hash(jar: &BundledJar) -> String {
    modula_io::normalize_hash(&modula_io::sha1_bytes(jar.bytes))
}

/// Whether the hash belongs to one of the jars that ship with the launcher
#[must_use]
pub fn is_bundled_hash(hash: &str) -> bool {
    static HASHES: OnceLock<Vec<String>> = OnceLock::new();
    let known = HASHES.get_or_init(|| BUNDLED.iter().map(bundled_hash).collect());
    let wanted = modula_io::normalize_hash(hash);
    known.iter().any(|hash| hash == &wanted)
}

/// A missing loader version means "auto", which is only good enough for the
/// startup pass; a launch always has the resolved version at hand.
fn eligible_jar(
    mc_loader: GameLoader,
    mc_version: &str,
    loader_version: Option<&str>,
) -> Option<&'static BundledJar> {
    if mc_loader != GameLoader::Fabric {
        return None;
    }

    let jar = jar_for_mc_version(mc_version)?;

    match loader_version {
        Some(version) if !fabric::loader_at_least(version, MIN_LOADER_VERSION) => None,
        _ => Some(jar),
    }
}

fn eligible_cluster(cluster: &Cluster) -> Option<&'static BundledJar> {
    eligible_jar(
        cluster.mc_loader,
        &cluster.mc_version,
        cluster.mc_loader_version.as_deref(),
    )
}

fn availability_for(
    mc_loader: GameLoader,
    mc_version: &str,
    loader_version: Option<&str>,
) -> Availability {
    if mc_loader != GameLoader::Fabric {
        return Availability::NeedsFabric;
    }
    if jar_for_mc_version(mc_version).is_none() {
        return Availability::UnsupportedVersion;
    }
    match loader_version {
        Some(version) if !fabric::loader_at_least(version, MIN_LOADER_VERSION) => {
            Availability::NeedsNewerLoader
        }
        _ => Availability::Supported,
    }
}

#[must_use]
pub fn availability(cluster: &Cluster) -> Availability {
    availability_for(
        cluster.mc_loader,
        &cluster.mc_version,
        cluster.mc_loader_version.as_deref(),
    )
}

async fn stage_jar(jar: &BundledJar) -> LauncherResult<PathBuf> {
    let dir = paths::caches_dir()?.join(STAGING_DIR);
    modula_io::create_dir_all(&dir).await?;

    let dest = dir.join(jar.file_name);
    let expected = bundled_hash(jar);
    let intact = match modula_io::sha1_file(&dest).await {
        Ok(hash) => modula_io::normalize_hash(&hash) == expected,
        Err(_) => false,
    };
    if intact {
        return Ok(dest);
    }

    let staging = dir.join(format!(".{}.tmp", jar.file_name));
    modula_io::write(&staging, jar.bytes).await?;
    if let Err(err) = modula_io::rename(&staging, &dest).await {
        modula_io::remove_file(&staging).await.ok();
        return Err(err.into());
    }

    Ok(dest)
}

/// Whether a linked mod is another copy of Modula Skins, by its jar id when
/// readable and by its file name otherwise
async fn is_modula_skins_jar(services: &LauncherServices, link: &LinkedArtifactInfo) -> bool {
    if let Some(id) = shared_dir::jar_mod_id(services, &link.hash).await {
        return id.id == MOD_ID;
    }

    [link.cluster_file_name.as_str(), link.file_name.as_str()]
        .iter()
        .any(|name| {
            let lower = name.to_ascii_lowercase();
            lower.contains("modula-skins") || lower.contains("modula_skins")
        })
}

async fn flag_enabled(services: &LauncherServices, cluster_id: i64) -> bool {
    match flag_dao::is_set(&services.db, cluster_id, ClusterFlag::ModulaSkinsDisabled).await {
        Ok(disabled) => !disabled,
        Err(err) => {
            tracing::warn!(
                cluster_id,
                error = %err,
                "failed to read the Modula Skin System setting; leaving the bundled mod off"
            );
            false
        }
    }
}

pub async fn is_enabled(state: &LauncherState, cluster_id: i64) -> LauncherResult<bool> {
    Ok(!flag_dao::is_set(
        &state.services.db,
        cluster_id,
        ClusterFlag::ModulaSkinsDisabled,
    )
    .await?)
}

/// The caller holds `ENSURE_LOCK`
async fn ensure_cluster_locked(
    services: &LauncherServices,
    cluster_id: i64,
    jar: &BundledJar,
) -> LauncherResult<bool> {
    let _mutation = modula_content::packages::package_mutation_guard().await;

    let ctx = services.content();
    let hash = bundled_hash(jar);
    let staged = stage_jar(jar).await?;

    let before = PackageStore::list_linked_artifacts(cluster_id, &ctx).await?;
    let had_link = before.iter().any(|link| link.hash == hash);

    PackageStore::import_bundled_mod(&staged, &hash, cluster_id, &ctx).await?;
    let mut changed = !had_link;

    for stale in before
        .iter()
        .filter(|link| is_bundled_hash(&link.hash) && link.hash != hash)
    {
        match remove_artifact_from_cluster(cluster_id, &stale.hash, false, &ctx).await {
            Ok(()) => {
                changed = true;
                tracing::info!(
                    cluster_id,
                    hash = %stale.hash,
                    "removed an outdated bundled Modula Skins mod"
                );
            }
            Err(err) => tracing::warn!(
                cluster_id,
                hash = %stale.hash,
                error = %err,
                "failed to remove an outdated bundled Modula Skins mod"
            ),
        }
    }

    let mut conflicts = Vec::new();
    for link in before
        .iter()
        .filter(|link| link.enabled && link.content_type == ContentType::Mod && link.hash != hash)
    {
        if is_modula_skins_jar(services, link).await {
            conflicts.push(link.clone());
        }
    }

    for conflict in &conflicts {
        match PackageStore::set_artifact_enabled_to(cluster_id, &conflict.hash, false, &ctx).await {
            Ok(_) => {
                changed = true;
                tracing::info!(
                    cluster_id,
                    hash = %conflict.hash,
                    "switched off a conflicting Modula Skins mod"
                );
            }
            Err(err) => tracing::warn!(
                cluster_id,
                hash = %conflict.hash,
                error = %err,
                "failed to switch off a conflicting Modula Skins mod"
            ),
        }
    }

    let after = PackageStore::list_linked_artifacts(cluster_id, &ctx).await?;
    let desired = after.iter().find(|link| link.hash == hash);
    let needs_enable = desired.is_none_or(|link| !link.enabled);
    let shared_name_conflict = conflicts.iter().any(|conflict| {
        conflict.cluster_file_name
            == desired.map_or(jar.file_name, |link| link.cluster_file_name.as_str())
    });

    if needs_enable || shared_name_conflict {
        PackageStore::set_artifact_enabled_to(cluster_id, &hash, true, &ctx).await?;
        changed = true;
    }

    Ok(changed)
}

/// Drops any bundled Modula Skins jar that materialized into the cluster
/// folder or the game folder. The store defers unlinking a mod while a session
/// owns the folder, so the materialized files are swept out directly. The
/// caller holds `ENSURE_LOCK` and the package mutation guard.
async fn sweep_bundled_files(
    cluster_id: i64,
    manifest_dir: &Path,
    manifest_name: &str,
    mods_dir: &Path,
) -> LauncherResult<bool> {
    let _guard = manifest::lock().await;
    let Some(mut loaded) = manifest::load(manifest_dir, manifest_name).await else {
        return Ok(false);
    };
    if loaded.cluster_id != cluster_id {
        return Ok(false);
    }

    let prefix = format!("{}/", ContentType::Mod.folder_name());
    let mut removed = Vec::new();
    for entry in loaded
        .entries
        .iter()
        .filter(|entry| entry.path.starts_with(&prefix) && is_bundled_hash(&entry.hash))
    {
        let file_name = &entry.path[prefix.len()..];
        let path = mods_dir.join(file_name);
        let on_disk = modula_io::sha1_file(&path)
            .await
            .map(|disk| modula_io::normalize_hash(&disk))
            .ok();
        let Some(disk) = on_disk else {
            removed.push(entry.path.clone());
            continue;
        };
        if disk != modula_io::normalize_hash(&entry.hash) {
            continue;
        }
        if let Err(err) = remove_entry(&path).await {
            tracing::warn!(
                cluster_id,
                file = %file_name,
                error = %err,
                "failed to remove a bundled Modula Skins mod from the mods folder"
            );
            continue;
        }
        removed.push(entry.path.clone());
    }

    if removed.is_empty() {
        return Ok(false);
    }
    loaded
        .entries
        .retain(|entry| !removed.contains(&entry.path));
    manifest::save(manifest_dir, manifest_name, &loaded).await;
    Ok(true)
}

/// The caller holds `ENSURE_LOCK`
async fn remove_bundled_locked(
    services: &LauncherServices,
    cluster: &Cluster,
) -> LauncherResult<bool> {
    let _mutation = modula_content::packages::package_mutation_guard().await;
    let ctx = services.content();
    let mut changed = false;

    let links = PackageStore::list_linked_artifacts(cluster.id, &ctx).await?;
    for link in links.iter().filter(|link| is_bundled_hash(&link.hash)) {
        match remove_artifact_from_cluster(cluster.id, &link.hash, false, &ctx).await {
            Ok(()) => {
                changed = true;
                tracing::info!(
                    cluster_id = cluster.id,
                    hash = %link.hash,
                    "unlinked the bundled Modula Skins mod"
                );
            }
            Err(err) => tracing::warn!(
                cluster_id = cluster.id,
                hash = %link.hash,
                error = %err,
                "failed to unlink the bundled Modula Skins mod"
            ),
        }
    }

    let mods_folder = ContentType::Mod.folder_name();
    let cluster_dir = cluster.dir()?;
    changed |= sweep_bundled_files(
        cluster.id,
        &cluster_dir,
        manifest::MODS_MANIFEST_NAME,
        &cluster_dir.join(mods_folder),
    )
    .await?;
    let game_dir = cluster.game_dir()?;
    changed |= sweep_bundled_files(
        cluster.id,
        &game_dir,
        manifest::MANIFEST_NAME,
        &game_dir.join(mods_folder),
    )
    .await?;

    Ok(changed)
}

/// The caller holds `ENSURE_LOCK`. Returns whether the cluster has the bundled
/// mod installed after syncing.
async fn sync_cluster_locked(
    services: &LauncherServices,
    cluster: &Cluster,
) -> LauncherResult<bool> {
    if flag_enabled(services, cluster.id).await
        && let Some(jar) = eligible_cluster(cluster)
    {
        let changed = ensure_cluster_locked(services, cluster.id, jar).await?;
        if changed {
            tracing::info!(
                cluster_id = cluster.id,
                mc_version = jar.mc_version,
                file = jar.file_name,
                "installed the bundled Modula Skins mod"
            );
        }
        return Ok(true);
    }

    let removed = remove_bundled_locked(services, cluster).await?;
    if removed {
        tracing::info!(
            cluster_id = cluster.id,
            "removed the bundled Modula Skins mod"
        );
    }
    Ok(false)
}

async fn sync_cluster(services: &LauncherServices, cluster: &Cluster) -> LauncherResult<bool> {
    let _guard = ENSURE_LOCK.lock().await;
    sync_cluster_locked(services, cluster).await
}

/// Turns the bundled Modula Skins mod on or off for one instance
pub async fn set_enabled(
    state: &LauncherState,
    cluster_id: i64,
    enabled: bool,
) -> LauncherResult<()> {
    let _guard = ENSURE_LOCK.lock().await;
    let cluster = state.clusters.get(cluster_id).await?;
    if enabled {
        flag_dao::clear(
            &state.services.db,
            cluster_id,
            ClusterFlag::ModulaSkinsDisabled,
        )
        .await?;
    } else {
        flag_dao::set(
            &state.services.db,
            cluster_id,
            ClusterFlag::ModulaSkinsDisabled,
            Some("1"),
        )
        .await?;
    }
    sync_cluster_locked(&state.services, &cluster).await?;
    Ok(())
}

/// Brings one instance in line with its setting and runtime, e.g. right after
/// it was created or its loader changed. Returns whether it has the bundled mod
/// installed now.
pub async fn ensure_now(state: &LauncherState, cluster_id: i64) -> LauncherResult<bool> {
    let cluster = state.clusters.get(cluster_id).await?;
    sync_cluster(&state.services, &cluster).await
}

/// Called before `materialize_content` on launch so the mod is one of the
/// desired links the materializer places.
pub(crate) async fn prepare_launch(
    services: &LauncherServices,
    cluster: &Cluster,
    loader_version: Option<&str>,
) -> Option<LaunchPlan> {
    let _guard = ENSURE_LOCK.lock().await;
    let jar = if flag_enabled(services, cluster.id).await {
        loader_version
            .and_then(|version| eligible_jar(cluster.mc_loader, &cluster.mc_version, Some(version)))
    } else {
        None
    };
    let Some(jar) = jar else {
        if let Err(err) = remove_bundled_locked(services, cluster).await {
            tracing::warn!(
                cluster_id = cluster.id,
                error = %err,
                "failed to remove the bundled Modula Skins mod"
            );
        }
        return None;
    };

    match ensure_cluster_locked(services, cluster.id, jar).await {
        Ok(changed) if changed => tracing::info!(
            cluster_id = cluster.id,
            mc_version = jar.mc_version,
            file = jar.file_name,
            "installed the bundled Modula Skins mod"
        ),
        Ok(_) => {}
        Err(err) => {
            tracing::warn!(
                cluster_id = cluster.id,
                error = %err,
                "failed to install the bundled Modula Skins mod"
            );
            return None;
        }
    }

    Some(LaunchPlan {
        hash: bundled_hash(jar),
        file_name: jar.file_name.to_owned(),
    })
}

/// Runs after `materialize_content` succeeds. The materializer adopts jars
/// dropped into the mods folder by hand and re-enables disabled mods put back
/// there, so a second look is needed to keep exactly one Modula Skins copy on.
pub(crate) async fn reconcile_after_materialize(
    services: &LauncherServices,
    cluster: &Cluster,
    plan: &LaunchPlan,
    mods_in_cluster: bool,
    game_dir: &Path,
) {
    let _guard = ENSURE_LOCK.lock().await;
    if let Err(err) = reconcile_locked(services, cluster, plan, mods_in_cluster, game_dir).await {
        tracing::warn!(
            cluster_id = cluster.id,
            error = %err,
            "failed to reconcile the bundled Modula Skins mod after launch preparation"
        );
    }
}

struct ModsTarget {
    mods_dir: PathBuf,
    manifest_dir: PathBuf,
    manifest_name: &'static str,
}

fn mods_target(
    cluster: &Cluster,
    mods_in_cluster: bool,
    game_dir: &Path,
) -> LauncherResult<ModsTarget> {
    if mods_in_cluster {
        Ok(ModsTarget {
            mods_dir: paths::cluster_mods_dir(&cluster.folder_name)?,
            manifest_dir: paths::cluster_dir(&cluster.folder_name)?,
            manifest_name: manifest::MODS_MANIFEST_NAME,
        })
    } else {
        Ok(ModsTarget {
            mods_dir: game_dir.join(ContentType::Mod.folder_name()),
            manifest_dir: game_dir.to_path_buf(),
            manifest_name: manifest::MANIFEST_NAME,
        })
    }
}

fn conflict_file_names(cluster_file_name: &str) -> Vec<String> {
    let trimmed = cluster_file_name.trim_end_matches(".disabled");
    let mut names = vec![cluster_file_name.to_owned()];
    if trimmed != cluster_file_name {
        names.push(trimmed.to_owned());
    }
    let disabled = format!("{trimmed}.disabled");
    if !names.iter().any(|name| name == &disabled) {
        names.push(disabled);
    }
    names
}

/// Switching a link off is deferred while a session owns the folder, so a
/// conflict that was just disabled is still on disk at launch preparation and
/// has to be cleared here or the game would load both jars.
async fn clear_conflict_file(
    cluster: &Cluster,
    mods_in_cluster: bool,
    game_dir: &Path,
    cluster_file_name: &str,
    hash: &str,
) -> LauncherResult<()> {
    let target = mods_target(cluster, mods_in_cluster, game_dir)?;
    let _guard = manifest::lock().await;
    let mut loaded = manifest::load(&target.manifest_dir, target.manifest_name).await;
    let mut removed = Vec::new();

    for name in conflict_file_names(cluster_file_name) {
        let path = target.mods_dir.join(&name);
        let same_hash = modula_io::sha1_file(&path)
            .await
            .map(|disk| modula_io::normalize_hash(&disk) == hash)
            .unwrap_or(false);
        if !same_hash {
            continue;
        }

        let relative = manifest::entry_path(ContentType::Mod.folder_name(), &name);
        if !loaded
            .as_ref()
            .is_some_and(|manifest| manifest.owns(cluster.id, &relative))
        {
            continue;
        }

        match remove_entry(&path).await {
            Ok(()) => {
                removed.push(relative);
                tracing::info!(
                    cluster_id = cluster.id,
                    file = %name,
                    "cleared a conflicting Modula Skins mod from the mods folder"
                );
            }
            Err(err) => tracing::warn!(
                cluster_id = cluster.id,
                file = %name,
                error = %err,
                "failed to clear a conflicting Modula Skins mod from the mods folder"
            ),
        }
    }

    if !removed.is_empty()
        && let Some(current) = loaded.as_mut()
    {
        current
            .entries
            .retain(|entry| !removed.contains(&entry.path));
        manifest::save(&target.manifest_dir, target.manifest_name, current).await;
    }

    Ok(())
}

/// Puts the bundled jar back when the file is missing or was overwritten with
/// different content, even under the same file name.
async fn ensure_desired_file(
    cluster: &Cluster,
    plan: &LaunchPlan,
    file_name: &str,
    mods_in_cluster: bool,
    game_dir: &Path,
) -> LauncherResult<()> {
    let target = mods_target(cluster, mods_in_cluster, game_dir)?;
    let path = target.mods_dir.join(file_name);
    let intact = modula_io::sha1_file(&path)
        .await
        .map(|disk| modula_io::normalize_hash(&disk) == plan.hash)
        .unwrap_or(false);
    if intact {
        return Ok(());
    }

    let Some(jar) = BUNDLED.iter().find(|jar| bundled_hash(jar) == plan.hash) else {
        return Ok(());
    };
    let staged = stage_jar(jar).await?;
    link_or_copy(&staged, &path).await?;

    let relative = manifest::entry_path(ContentType::Mod.folder_name(), file_name);
    let _guard = manifest::lock().await;
    let mut current = manifest::load(&target.manifest_dir, target.manifest_name)
        .await
        .unwrap_or_else(|| MaterializedManifest::new(cluster.id, Vec::new()));
    current.entries.retain(|entry| entry.path != relative);
    current.entries.push(ManifestEntry {
        path: relative,
        hash: plan.hash.clone(),
        stamp: None,
    });
    manifest::save(&target.manifest_dir, target.manifest_name, &current).await;

    tracing::info!(
        cluster_id = cluster.id,
        file = %file_name,
        "restored the bundled Modula Skins mod in the mods folder"
    );
    Ok(())
}

async fn reconcile_locked(
    services: &LauncherServices,
    cluster: &Cluster,
    plan: &LaunchPlan,
    mods_in_cluster: bool,
    game_dir: &Path,
) -> LauncherResult<()> {
    let _mutation = modula_content::packages::package_mutation_guard().await;
    let ctx = services.content();

    let before = PackageStore::list_linked_artifacts(cluster.id, &ctx).await?;
    let mut disabled = Vec::new();

    for link in before.iter().filter(|link| {
        link.enabled && link.content_type == ContentType::Mod && link.hash != plan.hash
    }) {
        if !is_modula_skins_jar(services, link).await {
            continue;
        }

        match PackageStore::set_artifact_enabled_to(cluster.id, &link.hash, false, &ctx).await {
            Ok(_) => {
                disabled.push(link.clone());
                tracing::info!(
                    cluster_id = cluster.id,
                    hash = %link.hash,
                    "switched off a Modula Skins mod added outside the launcher"
                );
            }
            Err(err) => tracing::warn!(
                cluster_id = cluster.id,
                hash = %link.hash,
                error = %err,
                "failed to switch off a conflicting Modula Skins mod"
            ),
        }
    }

    for conflict in &disabled {
        if let Err(err) = clear_conflict_file(
            cluster,
            mods_in_cluster,
            game_dir,
            &conflict.cluster_file_name,
            &conflict.hash,
        )
        .await
        {
            tracing::warn!(
                cluster_id = cluster.id,
                hash = %conflict.hash,
                error = %err,
                "failed to clear a conflicting Modula Skins mod from the mods folder"
            );
        }
    }

    let mut links = if disabled.is_empty() {
        before
    } else {
        PackageStore::list_linked_artifacts(cluster.id, &ctx).await?
    };

    if !links.iter().any(|link| link.hash == plan.hash)
        && let Some(jar) = BUNDLED.iter().find(|jar| bundled_hash(jar) == plan.hash)
    {
        let staged = stage_jar(jar).await?;
        PackageStore::import_bundled_mod(&staged, &plan.hash, cluster.id, &ctx).await?;
        links = PackageStore::list_linked_artifacts(cluster.id, &ctx).await?;
    }

    let Some(desired) = links.iter().find(|link| link.hash == plan.hash) else {
        return Ok(());
    };
    let desired_enabled = desired.enabled;
    let desired_file_name = desired.cluster_file_name.clone();

    if !desired_enabled {
        PackageStore::set_artifact_enabled_to(cluster.id, &plan.hash, true, &ctx).await?;
        tracing::info!(
            cluster_id = cluster.id,
            file = %desired_file_name,
            "switched the bundled Modula Skins mod back on"
        );
    }

    ensure_desired_file(cluster, plan, &desired_file_name, mods_in_cluster, game_dir).await?;

    Ok(())
}

/// Startup pass over every cluster. Clusters that are busy, running a game or
/// bisecting are left to the launch-time pass.
pub(crate) async fn ensure_all(state: &LauncherState) {
    let clusters = match state.clusters.list().await {
        Ok(clusters) => clusters,
        Err(err) => {
            tracing::warn!(error = %err, "cannot list clusters for the bundled Modula Skins install");
            return;
        }
    };

    let services = &state.services;
    for cluster in clusters {
        if cluster.stage.is_busy()
            || state.games.is_active(cluster.id)
            || crate::bisect::is_switching(cluster.id)
        {
            continue;
        }
        if modula_db::dao::cluster_bisect::is_active(&services.db, cluster.id)
            .await
            .unwrap_or(false)
        {
            continue;
        }

        if let Err(err) = sync_cluster(services, &cluster).await {
            tracing::warn!(
                cluster_id = cluster.id,
                error = %err,
                "failed to update the bundled Modula Skins mod"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clusters::CreateClusterOptions;
    use crate::game::materialize_content;
    use tokio::sync::Mutex;

    static SKINS_TESTS: Mutex<()> = Mutex::const_new(());

    #[test]
    fn every_supported_version_has_its_own_jar() {
        let versions: Vec<&str> = BUNDLED.iter().map(|jar| jar.mc_version).collect();
        assert_eq!(
            versions,
            vec!["26.1", "26.1.1", "26.1.2", "26.2", "26.3", "26.4", "26.4.1"]
        );
        for jar in BUNDLED {
            assert_eq!(
                jar.file_name,
                format!("modula-skins-mc{}-1.0.0.jar", jar.mc_version)
            );
            assert!(!jar.bytes.is_empty());
        }
    }

    #[test]
    fn lookup_trims_and_rejects_unknown_versions() {
        assert_eq!(jar_for_mc_version("26.2").unwrap().mc_version, "26.2");
        assert_eq!(jar_for_mc_version(" 26.4.1 ").unwrap().mc_version, "26.4.1");
        for unsupported in ["1.21.1", "26.4.2", "26.5", "", "26"] {
            assert!(jar_for_mc_version(unsupported).is_none(), "{unsupported}");
        }
    }

    #[test]
    fn eligibility_requires_fabric_and_a_new_enough_loader() {
        assert!(eligible_jar(GameLoader::Fabric, "26.2", None).is_some());
        assert!(eligible_jar(GameLoader::Fabric, "26.2", Some("0.20.1")).is_some());
        assert!(eligible_jar(GameLoader::Fabric, "26.2", Some("0.20.2")).is_some());
        assert!(eligible_jar(GameLoader::Fabric, "26.2", Some("0.19.9")).is_none());
        assert!(eligible_jar(GameLoader::Fabric, "26.2", Some("latest")).is_none());
        assert!(eligible_jar(GameLoader::Fabric, "1.21.1", Some("0.20.1")).is_none());
        assert!(eligible_jar(GameLoader::Fabric, "26.4.2", Some("0.20.1")).is_none());
        for loader in [
            GameLoader::Vanilla,
            GameLoader::Forge,
            GameLoader::NeoForge,
            GameLoader::Quilt,
        ] {
            assert!(eligible_jar(loader, "26.2", Some("0.20.1")).is_none());
        }
    }

    #[test]
    fn availability_explains_why_a_cluster_is_unsupported() {
        assert_eq!(
            availability_for(GameLoader::Fabric, "26.2", None),
            Availability::Supported
        );
        assert_eq!(
            availability_for(GameLoader::Fabric, "26.4.1", Some("0.20.1")),
            Availability::Supported
        );
        assert_eq!(
            availability_for(GameLoader::Fabric, "26.2", Some("0.19.9")),
            Availability::NeedsNewerLoader
        );
        assert_eq!(
            availability_for(GameLoader::Fabric, "26.2", Some("latest")),
            Availability::NeedsNewerLoader
        );
        assert_eq!(
            availability_for(GameLoader::Fabric, "1.21.1", Some("latest")),
            Availability::UnsupportedVersion
        );
        assert_eq!(
            availability_for(GameLoader::Fabric, "26.4.2", Some("0.20.1")),
            Availability::UnsupportedVersion
        );
        assert_eq!(
            availability_for(GameLoader::Vanilla, "26.2", None),
            Availability::NeedsFabric
        );
        for loader in [GameLoader::Forge, GameLoader::NeoForge, GameLoader::Quilt] {
            assert_eq!(
                availability_for(loader, "26.2", Some("0.20.1")),
                Availability::NeedsFabric
            );
        }

        let loaders = [
            GameLoader::Fabric,
            GameLoader::Vanilla,
            GameLoader::Forge,
            GameLoader::NeoForge,
            GameLoader::Quilt,
        ];
        let versions = ["26.2", " 26.4.1 ", "1.21.1", "26.4.2", ""];
        let loader_versions = [None, Some("0.20.1"), Some("0.19.9"), Some("latest")];
        for loader in loaders {
            for version in versions {
                for loader_version in loader_versions {
                    assert_eq!(
                        availability_for(loader, version, loader_version)
                            == Availability::Supported,
                        eligible_jar(loader, version, loader_version).is_some(),
                        "{loader:?} {version:?} {loader_version:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn bundled_hashes_are_recognized_in_any_case_or_whitespace() {
        for jar in BUNDLED {
            let hash = bundled_hash(jar);
            assert!(is_bundled_hash(&hash), "{}", jar.file_name);
            assert!(
                is_bundled_hash(&format!(" {} ", hash.to_uppercase())),
                "{}",
                jar.file_name
            );
        }
        assert!(!is_bundled_hash(""));
        assert!(!is_bundled_hash("0000000000000000000000000000000000000000"));
    }

    #[tokio::test]
    async fn every_embedded_jar_is_the_modula_skins_mod() {
        for jar in BUNDLED {
            let dir = modula_io::testing::ScratchDir::new("skins_embedded");
            let path = dir.path().join(jar.file_name);
            modula_io::write(&path, jar.bytes).await.unwrap();

            let id = modula_content::packages::local_manifest::read_jar_mod_id(&path)
                .await
                .unwrap_or_else(|| panic!("{} has no mod manifest", jar.file_name));
            assert_eq!(id.id, MOD_ID, "{}", jar.file_name);
        }
    }

    async fn write_jar(path: &Path, id: &str, version: &str) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        let file = tokio::fs::File::create(path).await.unwrap();
        let mut writer = async_zip::tokio::write::ZipFileWriter::with_tokio(file);
        let entry = async_zip::ZipEntryBuilder::new(
            "fabric.mod.json".to_string().into(),
            async_zip::Compression::Stored,
        );
        let json = format!(r#"{{"schemaVersion":1,"id":"{id}","version":"{version}"}}"#);
        writer
            .write_entry_whole(entry, json.as_bytes())
            .await
            .unwrap();
        writer.close().await.unwrap();
    }

    #[tokio::test]
    async fn startup_installs_into_every_matching_fabric_cluster_only() {
        let _guard = SKINS_TESTS.lock().await;
        let state = crate::dev::ephemeral_state().await.unwrap();
        let global = state.settings.read().global_game_settings.clone();

        let make =
            async |name: &str, version: &str, loader: GameLoader, loader_version: Option<&str>| {
                let mut options = CreateClusterOptions::new(name, version, loader);
                if let Some(loader_version) = loader_version {
                    options = options.loader_version(loader_version);
                }
                state.clusters.create(&global, options).await.unwrap()
            };

        let fabric = make("Skins Fabric", "26.2", GameLoader::Fabric, None).await;
        let trimmed = make("Skins Trimmed", " 26.4.1 ", GameLoader::Fabric, None).await;
        let old_mc = make("Skins Old Mc", "1.21.1", GameLoader::Fabric, None).await;
        let quilt = make("Skins Quilt", "26.2", GameLoader::Quilt, None).await;
        let old_loader = make(
            "Skins Old Loader",
            "26.2",
            GameLoader::Fabric,
            Some("0.19.5"),
        )
        .await;
        let vanilla = make("Skins Vanilla", "26.2", GameLoader::Vanilla, None).await;

        ensure_all(&state).await;

        let ctx = state.services.content();
        let links = |cluster_id| {
            let ctx = state.services.content();
            async move {
                PackageStore::list_linked_artifacts(cluster_id, &ctx)
                    .await
                    .unwrap()
            }
        };

        let fabric_links = links(fabric.id).await;
        assert_eq!(fabric_links.len(), 1);
        assert!(fabric_links[0].enabled);
        assert_eq!(
            fabric_links[0].hash,
            bundled_hash(jar_for_mc_version("26.2").unwrap())
        );

        let trimmed_links = links(trimmed.id).await;
        assert_eq!(trimmed_links.len(), 1);
        assert_eq!(
            trimmed_links[0].hash,
            bundled_hash(jar_for_mc_version("26.4.1").unwrap())
        );

        for skipped in [old_mc, quilt, old_loader, vanilla] {
            assert!(
                links(skipped.id).await.is_empty(),
                "{} should not get the mod",
                skipped.name
            );
        }

        let staged = paths::caches_dir()
            .unwrap()
            .join(STAGING_DIR)
            .join("modula-skins-mc26.2-1.0.0.jar");
        assert_eq!(
            modula_io::read(&staged).await.unwrap(),
            jar_for_mc_version("26.2").unwrap().bytes
        );

        ensure_all(&state).await;
        assert_eq!(
            links(fabric.id).await.len(),
            1,
            "a second pass adds nothing"
        );
        let _ = ctx;
    }

    #[tokio::test]
    async fn prepare_launch_gates_on_the_resolved_loader_and_disables_conflicts() {
        let _guard = SKINS_TESTS.lock().await;
        let state = crate::dev::ephemeral_state().await.unwrap();
        let global = state.settings.read().global_game_settings.clone();
        let cluster = state
            .clusters
            .create(
                &global,
                CreateClusterOptions::new("Skins Conflict", "26.2", GameLoader::Fabric),
            )
            .await
            .unwrap();
        let ctx = state.services.content();

        assert!(
            prepare_launch(&state.services, &cluster, Some("0.19.5"))
                .await
                .is_none()
        );
        assert!(
            PackageStore::list_linked_artifacts(cluster.id, &ctx)
                .await
                .unwrap()
                .is_empty()
        );

        let plan = prepare_launch(&state.services, &cluster, Some("0.20.1"))
            .await
            .expect("bundled mod is installed");
        let desired_hash = bundled_hash(jar_for_mc_version("26.2").unwrap());
        assert_eq!(plan.hash, desired_hash);

        let dir = modula_io::testing::ScratchDir::new("skins_conflict");
        let old = dir.path().join("modula-skins-mc26.2-old.jar");
        write_jar(&old, MOD_ID, "0.9.0").await;
        let old_hash = modula_io::normalize_hash(&modula_io::sha1_file(&old).await.unwrap());
        PackageStore::import_bundled_mod(&old, &old_hash, cluster.id, &ctx)
            .await
            .unwrap();
        assert!(
            PackageStore::list_linked_artifacts(cluster.id, &ctx)
                .await
                .unwrap()
                .iter()
                .any(|link| link.hash == old_hash && link.enabled)
        );

        assert!(
            prepare_launch(&state.services, &cluster, Some("0.20.1"))
                .await
                .is_some()
        );
        let links = PackageStore::list_linked_artifacts(cluster.id, &ctx)
            .await
            .unwrap();
        let desired = links.iter().find(|link| link.hash == desired_hash).unwrap();
        let conflict = links.iter().find(|link| link.hash == old_hash).unwrap();
        assert!(desired.enabled, "the bundled jar stays on");
        assert!(
            !conflict.enabled,
            "the other Modula Skins jar is switched off"
        );
    }

    #[tokio::test]
    async fn reconcile_clears_a_hand_dropped_skins_jar_and_restores_the_bundled_one() {
        let _guard = SKINS_TESTS.lock().await;
        let state = crate::dev::ephemeral_state().await.unwrap();
        let global = state.settings.read().global_game_settings.clone();
        let cluster = state
            .clusters
            .create(
                &global,
                CreateClusterOptions::new("Skins Drop", "26.3", GameLoader::Fabric),
            )
            .await
            .unwrap();
        let game_dir = cluster.game_dir().unwrap();
        let mods = paths::cluster_mods_dir(&cluster.folder_name).unwrap();

        let plan = prepare_launch(&state.services, &cluster, Some("0.20.1"))
            .await
            .unwrap();
        materialize_content(
            &state.services,
            &state.bundles,
            &cluster,
            &game_dir,
            true,
            false,
        )
        .await
        .unwrap();
        let desired_path = mods.join("modula-skins-mc26.3-1.0.0.jar");
        assert!(desired_path.is_file());
        assert_eq!(
            modula_io::normalize_hash(&modula_io::sha1_file(&desired_path).await.unwrap()),
            plan.hash
        );

        let dropped = mods.join("modula-skins-mc26.3-old.jar");
        write_jar(&dropped, MOD_ID, "0.9.0").await;
        let old_hash = modula_io::normalize_hash(&modula_io::sha1_file(&dropped).await.unwrap());

        materialize_content(
            &state.services,
            &state.bundles,
            &cluster,
            &game_dir,
            true,
            false,
        )
        .await
        .unwrap();
        reconcile_after_materialize(&state.services, &cluster, &plan, true, &game_dir).await;

        let ctx = state.services.content();
        let links = PackageStore::list_linked_artifacts(cluster.id, &ctx)
            .await
            .unwrap();
        let desired = links.iter().find(|link| link.hash == plan.hash).unwrap();
        let conflict = links
            .iter()
            .find(|link| link.hash == old_hash)
            .expect("the dropped jar was adopted");
        assert!(desired.enabled, "the bundled jar is switched on");
        assert!(!conflict.enabled, "the dropped jar is switched off");
        assert!(
            !dropped.exists(),
            "the dropped jar is cleared from the mods folder"
        );
        assert!(
            desired_path.is_file(),
            "the bundled jar is back in the mods folder"
        );
        assert_eq!(
            modula_io::normalize_hash(&modula_io::sha1_file(&desired_path).await.unwrap()),
            plan.hash
        );
    }

    #[tokio::test]
    async fn reconcile_restores_the_bundled_jar_after_a_same_name_hand_overwrite() {
        let _guard = SKINS_TESTS.lock().await;
        let state = crate::dev::ephemeral_state().await.unwrap();
        let global = state.settings.read().global_game_settings.clone();
        let cluster = state
            .clusters
            .create(
                &global,
                CreateClusterOptions::new("Skins Overwrite", "26.4", GameLoader::Fabric),
            )
            .await
            .unwrap();
        let game_dir = cluster.game_dir().unwrap();
        let mods = paths::cluster_mods_dir(&cluster.folder_name).unwrap();

        let plan = prepare_launch(&state.services, &cluster, Some("0.20.1"))
            .await
            .unwrap();
        materialize_content(
            &state.services,
            &state.bundles,
            &cluster,
            &game_dir,
            true,
            false,
        )
        .await
        .unwrap();
        let desired_path = mods.join("modula-skins-mc26.4-1.0.0.jar");
        assert_eq!(
            modula_io::normalize_hash(&modula_io::sha1_file(&desired_path).await.unwrap()),
            plan.hash
        );

        write_jar(&desired_path, MOD_ID, "0.9.0").await;
        let old_hash =
            modula_io::normalize_hash(&modula_io::sha1_file(&desired_path).await.unwrap());
        assert_ne!(old_hash, plan.hash);

        materialize_content(
            &state.services,
            &state.bundles,
            &cluster,
            &game_dir,
            true,
            false,
        )
        .await
        .unwrap();
        reconcile_after_materialize(&state.services, &cluster, &plan, true, &game_dir).await;

        let ctx = state.services.content();
        let links = PackageStore::list_linked_artifacts(cluster.id, &ctx)
            .await
            .unwrap();
        let desired = links.iter().find(|link| link.hash == plan.hash).unwrap();
        let conflict = links
            .iter()
            .find(|link| link.hash == old_hash)
            .expect("the overwriting jar was adopted");
        assert!(desired.enabled, "the bundled jar is switched on");
        assert!(!conflict.enabled, "the overwriting jar is switched off");
        assert_eq!(
            modula_io::normalize_hash(&modula_io::sha1_file(&desired_path).await.unwrap()),
            plan.hash,
            "the bundled jar content was put back under the same name"
        );
        let skins_files: Vec<_> = std::fs::read_dir(&mods)
            .unwrap()
            .flatten()
            .filter(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .to_ascii_lowercase()
                    .contains("modula-skins")
            })
            .collect();
        assert_eq!(skins_files.len(), 1, "only one Modula Skins jar remains");
    }

    #[tokio::test]
    async fn turning_the_skin_system_off_removes_the_mod_but_keeps_the_staged_jar() {
        let _guard = SKINS_TESTS.lock().await;
        let state = crate::dev::ephemeral_state().await.unwrap();
        let global = state.settings.read().global_game_settings.clone();
        let cluster = state
            .clusters
            .create(
                &global,
                CreateClusterOptions::new("Skins Toggle", "26.2", GameLoader::Fabric),
            )
            .await
            .unwrap();
        let game_dir = cluster.game_dir().unwrap();
        let mods = paths::cluster_mods_dir(&cluster.folder_name).unwrap();
        let desired_path = mods.join("modula-skins-mc26.2-1.0.0.jar");
        let staged = paths::caches_dir()
            .unwrap()
            .join(STAGING_DIR)
            .join("modula-skins-mc26.2-1.0.0.jar");
        let ctx = state.services.content();

        let plan = prepare_launch(&state.services, &cluster, Some("0.20.1"))
            .await
            .unwrap();
        materialize_content(
            &state.services,
            &state.bundles,
            &cluster,
            &game_dir,
            true,
            false,
        )
        .await
        .unwrap();
        reconcile_after_materialize(&state.services, &cluster, &plan, true, &game_dir).await;
        assert!(desired_path.is_file());
        assert!(is_enabled(&state, cluster.id).await.unwrap());

        set_enabled(&state, cluster.id, false).await.unwrap();
        assert!(!is_enabled(&state, cluster.id).await.unwrap());
        assert!(
            !desired_path.exists(),
            "the jar is removed from the mods folder"
        );
        assert!(
            PackageStore::list_linked_artifacts(cluster.id, &ctx)
                .await
                .unwrap()
                .is_empty(),
            "the bundled link is removed"
        );
        let loaded = manifest::load(&cluster.dir().unwrap(), manifest::MODS_MANIFEST_NAME)
            .await
            .unwrap();
        assert!(
            loaded
                .entries
                .iter()
                .all(|entry| !is_bundled_hash(&entry.hash)),
            "the materialized manifest forgets the bundled jar"
        );
        assert!(staged.is_file(), "the staged download stays cached");
        assert!(
            prepare_launch(&state.services, &cluster, Some("0.20.1"))
                .await
                .is_none()
        );
        assert!(!desired_path.exists(), "a launch leaves the jar out");

        set_enabled(&state, cluster.id, true).await.unwrap();
        assert!(is_enabled(&state, cluster.id).await.unwrap());
        let links = PackageStore::list_linked_artifacts(cluster.id, &ctx)
            .await
            .unwrap();
        assert_eq!(links.len(), 1);
        assert!(links[0].enabled);
        assert!(ensure_now(&state, cluster.id).await.unwrap());
        assert!(ensure_now(&state, cluster.id).await.unwrap());
    }

    #[tokio::test]
    async fn startup_and_launch_clean_up_a_cluster_whose_setting_is_off() {
        let _guard = SKINS_TESTS.lock().await;
        let state = crate::dev::ephemeral_state().await.unwrap();
        let global = state.settings.read().global_game_settings.clone();
        let cluster = state
            .clusters
            .create(
                &global,
                CreateClusterOptions::new("Skins Startup Off", "26.2", GameLoader::Fabric),
            )
            .await
            .unwrap();
        let game_dir = cluster.game_dir().unwrap();
        let mods = paths::cluster_mods_dir(&cluster.folder_name).unwrap();
        let desired_path = mods.join("modula-skins-mc26.2-1.0.0.jar");
        let ctx = state.services.content();

        let plan = prepare_launch(&state.services, &cluster, Some("0.20.1"))
            .await
            .unwrap();
        materialize_content(
            &state.services,
            &state.bundles,
            &cluster,
            &game_dir,
            true,
            false,
        )
        .await
        .unwrap();
        reconcile_after_materialize(&state.services, &cluster, &plan, true, &game_dir).await;
        assert!(desired_path.is_file());

        flag_dao::set(
            &state.services.db,
            cluster.id,
            ClusterFlag::ModulaSkinsDisabled,
            Some("1"),
        )
        .await
        .unwrap();
        ensure_all(&state).await;
        assert!(!desired_path.exists());
        assert!(
            PackageStore::list_linked_artifacts(cluster.id, &ctx)
                .await
                .unwrap()
                .is_empty()
        );
        assert!(
            prepare_launch(&state.services, &cluster, Some("0.20.1"))
                .await
                .is_none()
        );

        flag_dao::clear(
            &state.services.db,
            cluster.id,
            ClusterFlag::ModulaSkinsDisabled,
        )
        .await
        .unwrap();
        ensure_all(&state).await;
        assert_eq!(
            PackageStore::list_linked_artifacts(cluster.id, &ctx)
                .await
                .unwrap()
                .len(),
            1
        );
    }

    #[tokio::test]
    async fn ensure_now_cleans_up_after_the_instance_becomes_ineligible() {
        let _guard = SKINS_TESTS.lock().await;
        let state = crate::dev::ephemeral_state().await.unwrap();
        let global = state.settings.read().global_game_settings.clone();
        let cluster = state
            .clusters
            .create(
                &global,
                CreateClusterOptions::new("Skins Downgrade", "26.2", GameLoader::Fabric),
            )
            .await
            .unwrap();
        let game_dir = cluster.game_dir().unwrap();
        let mods = paths::cluster_mods_dir(&cluster.folder_name).unwrap();
        let desired_path = mods.join("modula-skins-mc26.2-1.0.0.jar");
        let ctx = state.services.content();

        let plan = prepare_launch(&state.services, &cluster, Some("0.20.1"))
            .await
            .unwrap();
        materialize_content(
            &state.services,
            &state.bundles,
            &cluster,
            &game_dir,
            true,
            false,
        )
        .await
        .unwrap();
        reconcile_after_materialize(&state.services, &cluster, &plan, true, &game_dir).await;
        assert!(desired_path.is_file());

        state
            .clusters
            .update(
                cluster.id,
                crate::clusters::ClusterUpdate {
                    mc_version: Some("26.3".into()),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        assert!(ensure_now(&state, cluster.id).await.unwrap());
        let links = PackageStore::list_linked_artifacts(cluster.id, &ctx)
            .await
            .unwrap();
        assert_eq!(links.len(), 1, "the old bundled jar is swapped out");
        assert_eq!(
            links[0].hash,
            bundled_hash(jar_for_mc_version("26.3").unwrap())
        );
        assert!(links[0].enabled);

        state
            .clusters
            .update(
                cluster.id,
                crate::clusters::ClusterUpdate {
                    mc_version: Some("1.21.1".into()),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        assert!(
            !ensure_now(&state, cluster.id).await.unwrap(),
            "the mod is no longer installed"
        );
        assert!(!desired_path.exists());
        assert!(
            PackageStore::list_linked_artifacts(cluster.id, &ctx)
                .await
                .unwrap()
                .is_empty()
        );

        let updated = state.clusters.get(cluster.id).await.unwrap();
        assert_eq!(availability(&updated), Availability::UnsupportedVersion);
        assert!(
            prepare_launch(&state.services, &updated, Some("0.20.1"))
                .await
                .is_none()
        );
    }
}
