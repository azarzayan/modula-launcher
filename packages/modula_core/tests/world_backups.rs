use std::path::{Path, PathBuf};
use std::time::Duration;

use modula_common::domain::GameLoader;
use modula_core::clusters::{Cluster, CreateClusterOptions};
use modula_core::{
    ClusterError, WorldsError, backup_world, delete_world_backup, list_cluster_worlds,
    list_world_backups, restore_world_backup,
};

async fn setup(name: &str) -> Cluster {
    let state = modula_core::dev::ephemeral_state().await.unwrap();
    let global = state.settings.read().global_game_settings.clone();
    state
        .clusters
        .create(
            &global,
            CreateClusterOptions::new(name, "1.21.1", GameLoader::Fabric),
        )
        .await
        .unwrap()
}

fn saves_dir(cluster: &Cluster) -> PathBuf {
    cluster.game_dir().unwrap().join("saves")
}

fn write_world_file(world_dir: &Path, relative: &str, bytes: &[u8]) {
    let path = world_dir.join(relative);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, bytes).unwrap();
}

fn make_world(cluster: &Cluster, name: &str, level_bytes: &[u8]) -> PathBuf {
    let dir = saves_dir(cluster).join(name);
    write_world_file(&dir, "level.dat", level_bytes);
    dir
}

async fn write_zip(path: &Path, entries: &[(&str, &[u8])]) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    let file = tokio::fs::File::create(path).await.unwrap();
    let mut writer = async_zip::tokio::write::ZipFileWriter::with_tokio(file);
    for (name, bytes) in entries {
        let entry =
            async_zip::ZipEntryBuilder::new((*name).into(), async_zip::Compression::Deflate);
        writer.write_entry_whole(entry, bytes).await.unwrap();
    }
    writer.close().await.unwrap();
}

fn worlds_error<T: std::fmt::Debug>(result: Result<T, ClusterError>) -> WorldsError {
    match result {
        Err(ClusterError::Worlds(err)) => err,
        other => panic!("expected a worlds error, got {other:?}"),
    }
}

/// Tests share one game folder, so only look at staging folders for this world.
fn restore_dirs(saves: &Path, world: &str) -> Vec<String> {
    let prefix = format!(".restore-{world}-");
    let Ok(entries) = std::fs::read_dir(saves) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| entry.file_name().to_str().map(str::to_string))
        .filter(|name| name.starts_with(&prefix))
        .collect()
}

#[tokio::test]
async fn backup_archives_nested_world_files_and_lists_newest_first() {
    let cluster = setup("world backups archive").await;
    let world = "Archive World";
    let dir = make_world(&cluster, world, b"level-one");
    write_world_file(&dir, "region/r.0.0.mca", b"region-bytes");
    write_world_file(&dir, "data/raids.dat", b"raid-bytes");
    write_world_file(&dir, "advancements/player.json", b"{}");

    let first = backup_world(&cluster, world).await.unwrap();
    assert_eq!(first.world, world);
    assert!(first.file_name.ends_with(".zip"));
    assert!(first.file_name.starts_with("20"));
    assert!(first.path.is_file());
    assert!(first.size_bytes > 0);
    assert_eq!(
        first.path.parent().unwrap(),
        cluster.dir().unwrap().join("backups").join("worlds").join(world)
    );

    let unpacked = modula_io::tempdir().await.unwrap();
    modula_io::extract_zip(&first.path, unpacked.dir_path())
        .await
        .unwrap();
    let root = unpacked.dir_path();
    assert_eq!(std::fs::read(root.join("level.dat")).unwrap(), b"level-one");
    assert_eq!(
        std::fs::read(root.join("region/r.0.0.mca")).unwrap(),
        b"region-bytes"
    );
    assert_eq!(
        std::fs::read(root.join("data/raids.dat")).unwrap(),
        b"raid-bytes"
    );
    assert_eq!(
        std::fs::read(root.join("advancements/player.json")).unwrap(),
        b"{}"
    );

    tokio::time::sleep(Duration::from_millis(1100)).await;
    let second = backup_world(&cluster, world).await.unwrap();
    assert_ne!(first.file_name, second.file_name);

    let listed = list_world_backups(&cluster, None).unwrap();
    assert_eq!(listed.len(), 2);
    assert_eq!(listed[0].file_name, second.file_name);
    assert_eq!(listed[1].file_name, first.file_name);

    let filtered = list_world_backups(&cluster, Some(world)).unwrap();
    assert_eq!(filtered.len(), 2);
    assert!(list_world_backups(&cluster, Some("Some Other World"))
        .unwrap()
        .is_empty());
    assert!(list_world_backups(&cluster, Some("../escape")).is_err());
}

#[tokio::test]
async fn rapid_backups_get_distinct_files() {
    let cluster = setup("world backups rapid").await;
    let world = "Rapid World";
    make_world(&cluster, world, b"level");

    let first = backup_world(&cluster, world).await.unwrap();
    let second = backup_world(&cluster, world).await.unwrap();
    assert_ne!(first.file_name, second.file_name);
    assert_ne!(first.path, second.path);
    assert!(first.path.is_file());
    assert!(second.path.is_file());
    assert_eq!(list_world_backups(&cluster, Some(world)).unwrap().len(), 2);
}

#[tokio::test]
async fn restore_replaces_live_world_and_brings_back_deleted_world() {
    let cluster = setup("world backups restore").await;
    let world = "Restore World";
    let dir = make_world(&cluster, world, b"original-level");
    write_world_file(&dir, "data/old.txt", b"old-data");

    let backup = backup_world(&cluster, world).await.unwrap();

    std::fs::write(dir.join("level.dat"), b"changed-level").unwrap();
    std::fs::write(dir.join("data/new.txt"), b"new-data").unwrap();
    restore_world_backup(&cluster, world, &backup.file_name)
        .await
        .unwrap();

    assert_eq!(std::fs::read(dir.join("level.dat")).unwrap(), b"original-level");
    assert_eq!(std::fs::read(dir.join("data/old.txt")).unwrap(), b"old-data");
    assert!(!dir.join("data/new.txt").exists());
    assert!(restore_dirs(&saves_dir(&cluster), world).is_empty());
    assert!(list_cluster_worlds(&cluster)
        .unwrap()
        .iter()
        .any(|info| info.folder_name == world));

    std::fs::remove_dir_all(&dir).unwrap();
    assert!(!list_cluster_worlds(&cluster)
        .unwrap()
        .iter()
        .any(|info| info.folder_name == world));

    restore_world_backup(&cluster, world, &backup.file_name)
        .await
        .unwrap();
    assert_eq!(std::fs::read(dir.join("level.dat")).unwrap(), b"original-level");
    assert_eq!(std::fs::read(dir.join("data/old.txt")).unwrap(), b"old-data");
    assert!(restore_dirs(&saves_dir(&cluster), world).is_empty());
    let worlds = list_cluster_worlds(&cluster).unwrap();
    assert!(worlds.iter().any(|info| info.folder_name == world));
}

#[tokio::test]
async fn non_world_zip_is_rejected_and_existing_world_is_kept() {
    let cluster = setup("world backups invalid zip").await;
    let world = "Keep World";
    let dir = make_world(&cluster, world, b"keep-level");

    let bad_name = "20250101-000000.zip";
    let bad_path = cluster
        .dir()
        .unwrap()
        .join("backups")
        .join("worlds")
        .join(world)
        .join(bad_name);
    write_zip(&bad_path, &[("notes.txt", b"not a world")]).await;

    let err = worlds_error(
        restore_world_backup(&cluster, world, bad_name).await,
    );
    assert!(matches!(err, WorldsError::NotWorldBackup(name) if name == bad_name));

    assert_eq!(std::fs::read(dir.join("level.dat")).unwrap(), b"keep-level");
    assert!(restore_dirs(&saves_dir(&cluster), world).is_empty());
}

#[tokio::test]
async fn delete_backup_removes_file_and_missing_or_invalid_names_are_reported() {
    let cluster = setup("world backups delete").await;
    let world = "Delete Backup World";
    make_world(&cluster, world, b"level");

    let backup = backup_world(&cluster, world).await.unwrap();
    delete_world_backup(&cluster, world, &backup.file_name).unwrap();
    assert!(!backup.path.exists());
    assert!(list_world_backups(&cluster, None).unwrap().is_empty());

    let missing_delete = worlds_error(delete_world_backup(&cluster, world, &backup.file_name));
    assert!(matches!(missing_delete, WorldsError::BackupNotFound(name) if name == backup.file_name));

    let missing_restore = worlds_error(
        restore_world_backup(&cluster, world, &backup.file_name).await,
    );
    assert!(matches!(missing_restore, WorldsError::BackupNotFound(name) if name == backup.file_name));

    for bad in ["../escape", "nested/world", "", "..", "."] {
        let err = worlds_error(backup_world(&cluster, bad).await);
        assert!(matches!(err, WorldsError::InvalidName(_)), "world name {bad:?} -> {err:?}");
    }

    let missing_world = worlds_error(backup_world(&cluster, "Missing World").await);
    assert!(matches!(missing_world, WorldsError::NotFound(name) if name == "Missing World"));

    for (bad_world, bad_file) in [
        (world, "../backup.zip"),
        (world, "notes.txt"),
        ("../escape", "20250101-000000.zip"),
    ] {
        let deleted = worlds_error(delete_world_backup(&cluster, bad_world, bad_file));
        assert!(
            matches!(deleted, WorldsError::InvalidName(_)),
            "delete {bad_world:?}/{bad_file:?} -> {deleted:?}"
        );
        let restored = worlds_error(
            restore_world_backup(&cluster, bad_world, bad_file).await,
        );
        assert!(
            matches!(restored, WorldsError::InvalidName(_)),
            "restore {bad_world:?}/{bad_file:?} -> {restored:?}"
        );
    }
}
