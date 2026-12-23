use std::path::Path;
use std::sync::Arc;

use modula_cluster::ClusterKind;
use modula_common::paths;
use sqlx::SqlitePool;

use crate::{LauncherResult, LauncherState};

const LEGACY_BUNDLED_JARS: [&str; 2] = ["oneclient", "polyplus"];
const LEGACY_POLYPLUS_PROJECT_ID: &str = "Iw9mZi4a";

#[derive(Debug, Default, PartialEq, Eq)]
pub struct LegacyCleanupReport {
    pub removed_clusters: usize,
    pub removed_artifacts: usize,
    pub removed_mod_files: usize,
}

impl LegacyCleanupReport {
    #[must_use]
    pub fn did_change(&self) -> bool {
        self.removed_clusters > 0 || self.removed_artifacts > 0 || self.removed_mod_files > 0
    }
}

fn is_legacy_upstream_jar_name(file_name: &str) -> bool {
    let lower = file_name.to_ascii_lowercase();
    let is_mod_file = lower.ends_with(".jar") || lower.ends_with(".jar.disabled");
    is_mod_file
        && LEGACY_BUNDLED_JARS
            .iter()
            .any(|prefix| lower.starts_with(prefix))
}

async fn has_entries(dir: &Path) -> bool {
    let Ok(mut entries) = modula_io::read_dir(dir).await else {
        return false;
    };
    matches!(entries.next_entry().await, Ok(Some(_)))
}

async fn remove_legacy_jars_in_dir(dir: &Path) -> usize {
    let Ok(mut entries) = modula_io::read_dir(dir).await else {
        return 0;
    };

    let mut removed = 0;
    while let Ok(Some(entry)) = entries.next_entry().await {
        let file_name = entry.file_name().to_string_lossy().into_owned();
        if !is_legacy_upstream_jar_name(&file_name) {
            continue;
        }
        let path = entry.path();
        if modula_io::stat(&path)
            .await
            .is_ok_and(|meta| meta.is_file())
            && modula_io::remove_file(&path).await.is_ok()
        {
            removed += 1;
        }
    }
    removed
}

async fn clear_bundle_tables(pool: &SqlitePool) -> Result<usize, sqlx::Error> {
    let artifacts = sqlx::query(
        r#"
        DELETE FROM cluster_artifacts
        WHERE bundle_name IS NOT NULL
           OR package_id = ?
           OR LOWER(cluster_file_name) LIKE 'oneclient%'
           OR LOWER(cluster_file_name) LIKE 'polyplus%'
        "#,
    )
    .bind(LEGACY_POLYPLUS_PROJECT_ID)
    .execute(pool)
    .await?
    .rows_affected() as usize;

    sqlx::query("UPDATE clusters SET takes_bundles = 0 WHERE takes_bundles <> 0")
        .execute(pool)
        .await?;

    for sql in [
        "DELETE FROM bundles",
        "DELETE FROM cluster_bundle_overrides",
        "DELETE FROM cluster_bundle_choices",
        "DELETE FROM cluster_bundle_type_opt_outs",
        "DELETE FROM cluster_optional_mods",
    ] {
        sqlx::query(sql).execute(pool).await?;
    }

    Ok(artifacts)
}

async fn user_added_non_bundle_artifacts(pool: &SqlitePool, cluster_id: i64) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar::<_, i64>(
        r#"
        SELECT COUNT(*)
        FROM cluster_artifacts
        WHERE cluster_id = ?
          AND bundle_name IS NULL
          AND COALESCE(package_id, '') <> ?
          AND LOWER(cluster_file_name) NOT LIKE 'oneclient%'
          AND LOWER(cluster_file_name) NOT LIKE 'polyplus%'
        "#,
    )
    .bind(cluster_id)
    .bind(LEGACY_POLYPLUS_PROJECT_ID)
    .fetch_one(pool)
    .await
}

/// Removes auto-provisioned upstream Polyfrost/OneClient instances, bundle mod rows,
/// and cached bundle jars from prior runs while preserving user-created profiles and saves.
#[tracing::instrument(skip(state))]
pub async fn cleanup_legacy_upstream_oneclient(
    state: &Arc<LauncherState>,
) -> LauncherResult<LegacyCleanupReport> {
    let mut report = LegacyCleanupReport::default();

    let Ok(clusters) = state.clusters.list().await else {
        return Ok(report);
    };

    for cluster in clusters {
        if !cluster.user_created && cluster.kind == ClusterKind::Modula {
            let user_mods = user_added_non_bundle_artifacts(&state.services.db, cluster.id)
                .await
                .unwrap_or(1);
            let has_local_saves = match cluster.dir().ok().map(|dir| dir.join("saves")) {
                Some(saves) => has_entries(&saves).await,
                None => false,
            };

            if user_mods == 0 && !has_local_saves {
                match state.clusters.delete(cluster.id, true).await {
                    Ok(()) => {
                        report.removed_clusters += 1;
                        continue;
                    }
                    Err(err) => {
                        tracing::warn!(
                            cluster_id = cluster.id,
                            error = %err,
                            "could not remove auto-provisioned OneClient instance"
                        );
                    }
                }
            } else {
                let _ = sqlx::query(
                    "UPDATE clusters SET user_created = 1, takes_bundles = 0 WHERE id = ?",
                )
                .bind(cluster.id)
                .execute(&state.services.db)
                .await;
            }
        }

        if let Ok(mods_dir) = paths::cluster_mods_dir(&cluster.folder_name) {
            report.removed_mod_files += remove_legacy_jars_in_dir(&mods_dir).await;
        }
    }

    if let Ok(shared_mods) = paths::shared_mods_dir(None) {
        report.removed_mod_files += remove_legacy_jars_in_dir(&shared_mods).await;
    }
    if let Ok(groups) = state.clusters.list_shared_groups().await {
        for group in groups {
            if let Ok(mods_dir) = paths::shared_mods_dir(Some(&group)) {
                report.removed_mod_files += remove_legacy_jars_in_dir(&mods_dir).await;
            }
        }
    }

    report.removed_artifacts = clear_bundle_tables(&state.services.db).await?;

    if let Ok(bundles_dir) = paths::bundles_dir()
        && modula_io::try_exists(&bundles_dir).await.unwrap_or(false)
    {
        let _ = modula_io::remove_dir_all(&bundles_dir).await;
    }
    if let Ok(caches) = paths::caches_dir() {
        let versions_json = caches.join("versions.json");
        if modula_io::try_exists(&versions_json).await.unwrap_or(false) {
            let _ = modula_io::remove_file(&versions_json).await;
        }
    }

    if report.did_change() {
        tracing::info!(
            removed_clusters = report.removed_clusters,
            removed_artifacts = report.removed_artifacts,
            removed_mod_files = report.removed_mod_files,
            "cleaned legacy upstream OneClient instances and bundle mods"
        );
    }

    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use modula_db::dao::cluster as cluster_dao;
    use modula_db::models::NewCluster;

    #[test]
    fn recognizes_legacy_upstream_jars() {
        assert!(is_legacy_upstream_jar_name("OneClient-1.21.5.jar"));
        assert!(is_legacy_upstream_jar_name("polyplus-2.5.0+1.21.11.jar"));
        assert!(is_legacy_upstream_jar_name("polyplus-2.5.0.jar.disabled"));
        assert!(!is_legacy_upstream_jar_name("sodium-fabric-0.6.0.jar"));
        assert!(!is_legacy_upstream_jar_name("polyplus-readme.txt"));
    }

    #[tokio::test]
    async fn clears_bundle_tables_and_flags() {
        let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::migrate!("../modula_db/migrations")
            .run(&pool)
            .await
            .unwrap();

        let cluster = cluster_dao::insert(
            &pool,
            &NewCluster {
                name: "Test",
                folder_name: "test",
                mc_version: "1.21.1",
                mc_loader: 1,
                mc_loader_version: None,
                setting_profile_name: None,
                stage: 0,
                kind: 0,
                user_created: 0,
                description: None,
                tags: "[]",
                cover_path: None,
            },
        )
        .await
        .unwrap();
        cluster_dao::set_takes_bundles(&pool, cluster.id)
            .await
            .unwrap();

        sqlx::query(
            "INSERT INTO artifacts (hash, content_type, path, file_name, size_bytes) VALUES ('h1', 0, '/tmp/p.jar', 'polyplus-1.0.jar', 10), ('h2', 0, '/tmp/u.jar', 'sodium.jar', 10)",
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO cluster_artifacts (cluster_id, hash, cluster_file_name, enabled, bundle_name, package_id) VALUES (?, 'h1', 'polyplus-1.0.jar', 1, 'Core', 'Iw9mZi4a'), (?, 'h2', 'sodium.jar', 1, NULL, 'AANobbMI')",
        )
        .bind(cluster.id)
        .bind(cluster.id)
        .execute(&pool)
        .await
        .unwrap();

        assert_eq!(user_added_non_bundle_artifacts(&pool, cluster.id).await.unwrap(), 1);
        let removed = clear_bundle_tables(&pool).await.unwrap();
        assert_eq!(removed, 1);

        let updated = cluster_dao::get_by_id(&pool, cluster.id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(updated.takes_bundles, 0);
        let remaining_mods: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM cluster_artifacts WHERE cluster_id = ?")
            .bind(cluster.id)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(remaining_mods, 1);
    }

    #[tokio::test]
    async fn removes_only_legacy_jars_from_mods_dir() {
        let dir = std::env::temp_dir().join(format!("modula-cleanup-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let legacy = dir.join("OneClient-26.1.jar");
        let disabled = dir.join("polyplus-2.5.0.jar.disabled");
        let user_mod = dir.join("iris-mc1.21.jar");
        std::fs::write(&legacy, b"legacy").unwrap();
        std::fs::write(&disabled, b"disabled").unwrap();
        std::fs::write(&user_mod, b"user").unwrap();

        let removed = remove_legacy_jars_in_dir(&dir).await;
        assert_eq!(removed, 2);
        assert!(!legacy.exists());
        assert!(!disabled.exists());
        assert!(user_mod.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
