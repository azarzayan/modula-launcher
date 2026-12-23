//! Imports XMCL / legacy Modula 1.x instances (`instance.json` per instance
//! folder, typically under `<data>/.minecraft/instances/`).

use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::Value;

use crate::LauncherResult;
use modula_common::domain::{GameLoader, ProviderId};

use super::{ExternalDetection, ExternalInstance, ExternalLauncher, ExternalSettings, LinkedPack};

const INSTANCE_MANIFEST: &str = "instance.json";
const INSTANCES_DIR: &str = "instances";

/// Standard `.minecraft/instances` (or legacy XMCL) locations on this host.
pub fn default_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();

    if let Some(dir) = super::env_dir("XMCL_DATA_DIR") {
        roots.push(dir.join(INSTANCES_DIR));
        roots.push(dir);
    }

    if let Some(base) = directories::BaseDirs::new() {
        // On Windows `data_dir()` is Roaming (%APPDATA%/.minecraft/instances).
        roots.push(base.data_dir().join(".minecraft").join(INSTANCES_DIR));
        #[cfg(target_os = "linux")]
        {
            roots.push(base.home_dir().join(".minecraft").join(INSTANCES_DIR));
            roots.push(base.data_dir().join("xmcl").join(INSTANCES_DIR));
        }
        #[cfg(target_os = "macos")]
        {
            roots.push(
                base.data_dir()
                    .join("minecraft")
                    .join(INSTANCES_DIR),
            );
        }
    }

    roots.retain(|root| looks_like_root(root));
    roots
}

/// True if `root` is a single XMCL/legacy Modula instance directory, an
/// `instances/` container holding them, or a `.minecraft/` root with an
/// `instances/` subfolder containing `instance.json` directories.
pub fn looks_like_root(root: &Path) -> bool {
    resolve_layout(root).is_some()
}

enum Layout {
    /// User pointed directly at one instance directory containing `instance.json`.
    SingleInstance(PathBuf),
    /// User pointed at an `instances/` container (or its parent `.minecraft/`).
    InstancesDir(PathBuf),
}

fn resolve_layout(root: &Path) -> Option<Layout> {
    if root.join(INSTANCE_MANIFEST).is_file() {
        return Some(Layout::SingleInstance(root.to_path_buf()));
    }
    if has_instance_children(root) {
        return Some(Layout::InstancesDir(root.to_path_buf()));
    }
    let nested = root.join(INSTANCES_DIR);
    if has_instance_children(&nested) {
        return Some(Layout::InstancesDir(nested));
    }
    None
}

fn has_instance_children(dir: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    entries
        .flatten()
        .any(|entry| entry.path().is_dir() && entry.path().join(INSTANCE_MANIFEST).is_file())
}

#[tracing::instrument]
pub async fn detect_at(root: &Path) -> LauncherResult<Option<ExternalDetection>> {
    let Some(layout) = resolve_layout(root) else {
        return Ok(None);
    };

    let (detection_root, candidate_dirs) = match layout {
        Layout::SingleInstance(dir) => (dir.clone(), vec![dir]),
        Layout::InstancesDir(dir) => {
            let mut dirs = Vec::new();
            let mut entries = modula_io::read_dir(&dir).await?;
            while let Some(entry) = entries.next_entry().await? {
                let name = entry.file_name().to_string_lossy().into_owned();
                let path = entry.path();
                if !name.starts_with(['.', '_'])
                    && path.is_dir()
                    && path.join(INSTANCE_MANIFEST).is_file()
                {
                    dirs.push(path);
                }
            }
            (dir, dirs)
        }
    };

    let mut instances = Vec::new();
    for dir in candidate_dirs {
        let folder = dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "instance".to_string());
        match read_instance(&dir, &folder).await {
            Ok(Some(instance)) => instances.push(instance),
            Ok(None) => {}
            Err(err) => {
                tracing::warn!(folder, error = %err, "xmcl: skipping unreadable instance");
            }
        }
    }

    if instances.is_empty() {
        return Ok(None);
    }

    instances.sort_by_key(|instance| instance.name.to_lowercase());
    tracing::info!(
        root = %detection_root.display(),
        instances = instances.len(),
        "detected XMCL / legacy Modula instances"
    );

    Ok(Some(ExternalDetection {
        launcher: ExternalLauncher::Xmcl,
        root: detection_root,
        instances,
        problem: None,
    }))
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct InstanceJson {
    name: String,
    description: String,
    runtime: RuntimeJson,
    upstream: Option<UpstreamJson>,
    playtime: u64,
    max_memory: Option<u32>,
    min_memory: Option<u32>,
    vm_options: Vec<String>,
    resolution: Option<ResolutionJson>,
    icon: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct RuntimeJson {
    minecraft: String,
    forge: String,
    neo_forged: String,
    fabric_loader: String,
    quilt_loader: String,
    optifine: String,
    laby_mod: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct UpstreamJson {
    #[serde(rename = "type")]
    kind: String,
    project_id: Option<Value>,
    version_id: Option<Value>,
    mod_id: Option<Value>,
    file_id: Option<Value>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct ResolutionJson {
    width: Option<u32>,
    height: Option<u32>,
    fullscreen: Option<bool>,
}

async fn read_instance(dir: &Path, folder: &str) -> LauncherResult<Option<ExternalInstance>> {
    let manifest: InstanceJson = modula_io::read_json(dir.join(INSTANCE_MANIFEST)).await?;
    let mc_version = manifest.runtime.minecraft.trim().to_string();
    if mc_version.is_empty() {
        return Ok(None);
    }

    let (loader, loader_version) = pick_loader(&manifest.runtime);
    let unsupported_loader = if loader == GameLoader::Vanilla
        && !manifest.runtime.laby_mod.trim().is_empty()
    {
        Some("LabyMod".to_string())
    } else {
        None
    };

    let mut skipped_parts = Vec::new();
    let optifine = manifest.runtime.optifine.trim();
    if !optifine.is_empty() {
        skipped_parts.push(format!("OptiFine {optifine}"));
    }

    let name = if manifest.name.trim().is_empty() {
        folder.to_string()
    } else {
        manifest.name.trim().to_string()
    };

    let icon = parse_local_icon(dir, manifest.icon.trim());
    let settings = ExternalSettings {
        mem_max: manifest.max_memory.filter(|&m| m > 0),
        jvm_args: (!manifest.vm_options.is_empty()).then(|| manifest.vm_options.join(" ")),
        resolution: manifest
            .resolution
            .as_ref()
            .and_then(|r| Some((r.width.filter(|&w| w > 0)?, r.height.filter(|&h| h > 0)?))),
        fullscreen: manifest.resolution.as_ref().and_then(|r| r.fullscreen),
        ..Default::default()
    };

    Ok(Some(ExternalInstance {
        launcher: ExternalLauncher::Xmcl,
        id: folder.to_string(),
        name,
        game_dir: dir.to_path_buf(),
        mc_version,
        loader,
        loader_version,
        icon,
        notes: (!manifest.description.trim().is_empty())
            .then(|| manifest.description.trim().to_string()),
        groups: Vec::new(),
        // XMCL stores playtime in milliseconds.
        played_secs: manifest.playtime / 1000,
        settings,
        linked_pack: parse_upstream(manifest.upstream.as_ref()),
        unsupported_loader,
        skipped_parts,
    }))
}

fn pick_loader(runtime: &RuntimeJson) -> (GameLoader, Option<String>) {
    let candidates = [
        (GameLoader::NeoForge, runtime.neo_forged.trim()),
        (GameLoader::Fabric, runtime.fabric_loader.trim()),
        (GameLoader::Quilt, runtime.quilt_loader.trim()),
        (GameLoader::Forge, runtime.forge.trim()),
    ];
    for (loader, version) in candidates {
        if !version.is_empty() {
            return (loader, Some(version.to_string()));
        }
    }
    (GameLoader::Vanilla, None)
}

fn parse_upstream(upstream: Option<&UpstreamJson>) -> Option<LinkedPack> {
    let upstream = upstream?;
    match upstream.kind.trim() {
        "modrinth-modpack" => Some(LinkedPack {
            provider: ProviderId::Modrinth,
            project_id: value_id(upstream.project_id.as_ref())?,
            version_id: value_id(upstream.version_id.as_ref())?,
        }),
        "curseforge-modpack" => Some(LinkedPack {
            provider: ProviderId::CurseForge,
            project_id: value_id(upstream.mod_id.as_ref().or(upstream.project_id.as_ref()))?,
            version_id: value_id(upstream.file_id.as_ref().or(upstream.version_id.as_ref()))?,
        }),
        _ => None,
    }
}

fn value_id(value: Option<&Value>) -> Option<String> {
    match value? {
        Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn parse_local_icon(instance_dir: &Path, raw: &str) -> Option<PathBuf> {
    if raw.is_empty() || raw.contains("://") {
        return None;
    }
    let path = Path::new(raw);
    let candidate = if path.is_absolute() {
        path.to_path_buf()
    } else {
        instance_dir.join(path)
    };
    candidate.is_file().then_some(candidate)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn detects_instances_container_parent_and_single_folder() {
        let tmp = modula_io::tempdir().await.unwrap();
        let mc_root = tmp.dir_path().join(".minecraft");
        let instances_dir = mc_root.join("instances");
        let fo_dir = instances_dir.join("Fabulously Optimized-14.1.2");
        let vanilla_dir = instances_dir.join("Minecraft");
        modula_io::create_dir_all(&fo_dir).await.unwrap();
        modula_io::create_dir_all(&vanilla_dir).await.unwrap();

        modula_io::write(
            fo_dir.join("instance.json"),
            br#"{
              "name": "Fabulously Optimized-14.1.2",
              "runtime": { "minecraft": "26.2", "fabricLoader": "0.20.1" },
              "upstream": {
                "type": "modrinth-modpack",
                "projectId": "1KVo5zza",
                "versionId": "OuZrT7BT"
              },
              "playtime": 28213755
            }"#,
        )
        .await
        .unwrap();

        modula_io::write(
            vanilla_dir.join("instance.json"),
            br#"{
              "name": "Minecraft",
              "runtime": { "minecraft": "1.21.8" },
              "playtime": 32226
            }"#,
        )
        .await
        .unwrap();

        // Pointing at .minecraft/instances works
        let by_instances = detect_at(&instances_dir).await.unwrap().unwrap();
        assert_eq!(by_instances.root, instances_dir);
        assert_eq!(by_instances.instances.len(), 2);
        let fo = &by_instances.instances[0];
        assert_eq!(fo.name, "Fabulously Optimized-14.1.2");
        assert_eq!(fo.mc_version, "26.2");
        assert_eq!(fo.loader, GameLoader::Fabric);
        assert_eq!(fo.loader_version.as_deref(), Some("0.20.1"));
        assert_eq!(fo.played_secs, 28213);
        assert_eq!(
            fo.linked_pack,
            Some(LinkedPack {
                provider: ProviderId::Modrinth,
                project_id: "1KVo5zza".into(),
                version_id: "OuZrT7BT".into(),
            })
        );
        assert_eq!(fo.game_dir, fo_dir);

        // Pointing at parent .minecraft resolves cleanly to the same instances/ root
        let by_parent = detect_at(&mc_root).await.unwrap().unwrap();
        assert_eq!(by_parent.root, instances_dir);
        assert_eq!(by_parent.instances.len(), 2);

        // Pointing directly at one instance subfolder works too
        let single = detect_at(&vanilla_dir).await.unwrap().unwrap();
        assert_eq!(single.root, vanilla_dir);
        assert_eq!(single.instances.len(), 1);
        assert_eq!(single.instances[0].loader, GameLoader::Vanilla);
    }
}
