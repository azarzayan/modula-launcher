use std::path::{Component, Path, PathBuf};

use chrono::{DateTime, Utc};

use crate::cluster::Cluster;
use crate::error::ClusterResult;

use super::{
    LEVEL_DAT, SAVES_DIR, WorldsError, modified_or_now, move_to_trash, plain_name, world_dir,
};

const BACKUPS_DIR: &str = "backups";
const BACKUP_WORLDS_DIR: &str = "worlds";
const BACKUP_EXT: &str = ".zip";
const COPY_CHUNK: usize = 256 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub struct WorldBackupInfo {
    pub world: String,
    pub file_name: String,
    pub path: PathBuf,
    pub size_bytes: u64,
    pub created: DateTime<Utc>,
}

fn backups_root(cluster: &Cluster) -> ClusterResult<PathBuf> {
    Ok(cluster.dir()?.join(BACKUPS_DIR).join(BACKUP_WORLDS_DIR))
}

fn world_backup_dir(cluster: &Cluster, world: &str) -> ClusterResult<PathBuf> {
    Ok(backups_root(cluster)?.join(plain_name(world)?))
}

fn is_backup_file(name: &str) -> bool {
    !name.starts_with('.') && name.to_ascii_lowercase().ends_with(BACKUP_EXT)
}

fn backup_path(cluster: &Cluster, world: &str, file_name: &str) -> ClusterResult<PathBuf> {
    let file = plain_name(file_name)?;
    if !is_backup_file(file) {
        return Err(WorldsError::InvalidName(file_name.to_string()).into());
    }
    Ok(world_backup_dir(cluster, world)?.join(file))
}

#[tracing::instrument(level = "debug", skip(cluster), fields(cluster_id = cluster.id))]
pub fn list_world_backups(
    cluster: &Cluster,
    world: Option<&str>,
) -> ClusterResult<Vec<WorldBackupInfo>> {
    let world_dirs: Vec<(String, PathBuf)> = match world {
        Some(name) => vec![(name.to_string(), world_backup_dir(cluster, name)?)],
        None => {
            let Ok(entries) = std::fs::read_dir(backups_root(cluster)?) else {
                return Ok(Vec::new());
            };
            entries
                .flatten()
                .filter_map(|entry| {
                    let path = entry.path();
                    if !path.is_dir() {
                        return None;
                    }
                    let name = path.file_name()?.to_str()?.to_string();
                    Some((name, path))
                })
                .collect()
        }
    };

    let mut out = Vec::new();
    for (world, dir) in world_dirs {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(file_name) = path
                .file_name()
                .and_then(|name| name.to_str())
                .filter(|name| is_backup_file(name))
                .map(str::to_string)
            else {
                continue;
            };
            let Ok(meta) = std::fs::metadata(&path) else {
                continue;
            };
            if !meta.is_file() {
                continue;
            }
            out.push(WorldBackupInfo {
                world: world.clone(),
                file_name,
                size_bytes: meta.len(),
                created: modified_or_now(&meta),
                path,
            });
        }
    }

    out.sort_by(|a, b| {
        b.created
            .cmp(&a.created)
            .then_with(|| a.world.cmp(&b.world))
            .then_with(|| a.file_name.cmp(&b.file_name))
    });
    Ok(out)
}

#[tracing::instrument(level = "debug", skip(cluster), fields(cluster_id = cluster.id, world))]
pub async fn backup_world(cluster: &Cluster, world: &str) -> ClusterResult<WorldBackupInfo> {
    let world_name = plain_name(world)?.to_string();
    let source = world_dir(cluster, &world_name)?;
    let dir = world_backup_dir(cluster, &world_name)?;
    modula_io::create_dir_all(&dir).await?;

    let stamp = Utc::now().format("%Y%m%d-%H%M%S").to_string();
    let mut file_name = format!("{stamp}{BACKUP_EXT}");
    let mut counter = 1;
    while dir.join(&file_name).exists() {
        file_name = format!("{stamp}-{counter}{BACKUP_EXT}");
        counter += 1;
    }
    let final_path = dir.join(&file_name);
    let temp_path = dir.join(format!(".{file_name}.part"));

    let write_source = source.clone();
    let write_dest = temp_path.clone();
    let written = off_caller_thread(move || async move {
        write_world_zip(&write_source, &write_dest).await
    })
    .await;
    if let Err(err) = written {
        let _ = tokio::fs::remove_file(&temp_path).await;
        return Err(err);
    }
    if let Err(err) = tokio::fs::rename(&temp_path, &final_path).await {
        let _ = tokio::fs::remove_file(&temp_path).await;
        return Err(err.into());
    }

    let meta = tokio::fs::metadata(&final_path).await?;
    Ok(WorldBackupInfo {
        world: world_name,
        file_name,
        path: final_path,
        size_bytes: meta.len(),
        created: modified_or_now(&meta),
    })
}

#[tracing::instrument(
    level = "debug",
    skip(cluster),
    fields(cluster_id = cluster.id, world, file_name)
)]
pub async fn restore_world_backup(
    cluster: &Cluster,
    world: &str,
    file_name: &str,
) -> ClusterResult<()> {
    let world_name = plain_name(world)?.to_string();
    let archive = backup_path(cluster, &world_name, file_name)?;
    if !archive.is_file() {
        return Err(WorldsError::BackupNotFound(file_name.to_string()).into());
    }

    let saves = cluster.game_dir()?.join(SAVES_DIR);
    modula_io::create_dir_all(&saves).await?;
    let target = saves.join(&world_name);

    // Unpack beside the live world first so a bad archive or a failed copy
    // never leaves the existing world half replaced.
    let stamp = Utc::now().format("%Y%m%d%H%M%S%3f");
    let mut staging = saves.join(format!(".restore-{world_name}-{stamp}"));
    let mut attempt = 1;
    while staging.exists() {
        staging = saves.join(format!(".restore-{world_name}-{stamp}-{attempt}"));
        attempt += 1;
    }

    if let Err(err) = modula_io::extract_zip(&archive, &staging).await {
        let _ = tokio::fs::remove_dir_all(&staging).await;
        return Err(err.into());
    }
    if !staging.join(LEVEL_DAT).is_file() {
        let _ = tokio::fs::remove_dir_all(&staging).await;
        return Err(WorldsError::NotWorldBackup(file_name.to_string()).into());
    }

    if target.exists() {
        if let Err(err) = move_to_trash(&target) {
            let _ = tokio::fs::remove_dir_all(&staging).await;
            return Err(err);
        }
    }
    tokio::fs::rename(&staging, &target).await?;
    Ok(())
}

#[tracing::instrument(
    level = "debug",
    skip(cluster),
    fields(cluster_id = cluster.id, world, file_name)
)]
pub fn delete_world_backup(cluster: &Cluster, world: &str, file_name: &str) -> ClusterResult<()> {
    let path = backup_path(cluster, world, file_name)?;
    if !path.is_file() {
        return Err(WorldsError::BackupNotFound(file_name.to_string()).into());
    }
    move_to_trash(&path)
}

/// Compressing a world is CPU and disk work; run it off the executor the UI
/// drives so renders do not stall while a large world is archived.
async fn off_caller_thread<T, F, Fut>(work: F) -> ClusterResult<T>
where
    T: Send + 'static,
    F: FnOnce() -> Fut + Send + 'static,
    Fut: std::future::Future<Output = ClusterResult<T>>,
{
    let handle = tokio::runtime::Handle::current();
    tokio::task::spawn_blocking(move || handle.block_on(work()))
        .await
        .map_err(std::io::Error::other)?
}

async fn write_world_zip(source: &Path, dest: &Path) -> ClusterResult<()> {
    let file = tokio::fs::File::create(dest).await?;
    let mut writer = async_zip::tokio::write::ZipFileWriter::with_tokio(file);

    let mut pending = vec![source.to_path_buf()];
    while let Some(dir) = pending.pop() {
        let mut entries: Vec<_> = std::fs::read_dir(&dir)?.flatten().collect();
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_symlink() {
                continue;
            }
            let path = entry.path();
            if kind.is_dir() {
                pending.push(path);
            } else if kind.is_file() {
                let Some(name) = zip_entry_name(source, &path) else {
                    continue;
                };
                stream_file(&mut writer, &name, &path).await?;
            }
        }
    }

    writer.close().await.map_err(modula_io::IOError::from)?;
    Ok(())
}

fn zip_entry_name(root: &Path, path: &Path) -> Option<String> {
    let rel = path.strip_prefix(root).ok()?;
    let mut parts = Vec::new();
    for component in rel.components() {
        match component {
            Component::Normal(part) => parts.push(part.to_string_lossy().into_owned()),
            _ => return None,
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

async fn stream_file(
    writer: &mut async_zip::tokio::write::ZipFileWriter<tokio::fs::File>,
    name: &str,
    source: &Path,
) -> ClusterResult<()> {
    use futures_lite::AsyncWriteExt;
    use tokio::io::AsyncReadExt;

    let builder =
        async_zip::ZipEntryBuilder::new(name.to_string().into(), async_zip::Compression::Deflate);
    let mut entry = writer
        .write_entry_stream(builder)
        .await
        .map_err(modula_io::IOError::from)?;
    let mut file = tokio::fs::File::open(source).await?;
    let mut buffer = vec![0u8; COPY_CHUNK];
    loop {
        let read = file.read(&mut buffer).await?;
        if read == 0 {
            break;
        }
        entry.write_all(&buffer[..read]).await?;
    }
    entry.close().await.map_err(modula_io::IOError::from)?;
    Ok(())
}
