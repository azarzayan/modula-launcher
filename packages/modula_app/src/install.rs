use modula_content::packages::PackageStore;
use modula_events::Level;

use crate::components::IconType;
use crate::i18n::{t, tf};
use crate::notifications::{
    ClusterUpdateItem, ClusterUpdateSummary, NotificationAction, NotificationActionKind,
    NotificationSpec, OptionalModsGroup, PackageUpdateGroup,
};

/// Falls back to a placeholder a missing row must not lose the whole message
pub async fn cluster_display_name(
    cluster_id: i64,
    services: &modula_core::LauncherServices,
) -> String {
    PackageStore::get_cluster(cluster_id, &services.content())
        .await
        .map(|cluster| cluster.name)
        .unwrap_or_else(|_| t("modula.install.cluster_fallback").to_string())
}

pub async fn package_update_group(
    cluster_id: i64,
    updates: &[modula_core::BrowserPackageUpdate],
    services: &modula_core::LauncherServices,
) -> Option<PackageUpdateGroup> {
    if updates.is_empty() {
        return None;
    }

    Some(PackageUpdateGroup {
        cluster_id,
        cluster_name: cluster_display_name(cluster_id, services).await,
        packages: updates.to_vec(),
    })
}

pub fn item_from_bundle_file(file: &modula_core::BundleFile) -> ClusterUpdateItem {
    match &file.kind {
        modula_core::BundleFileKind::Managed {
            provider,
            project_id,
            ..
        } => ClusterUpdateItem {
            provider: *provider,
            github_hosted: false,
            project_id: Some(project_id.clone()),
            fallback: file.display_name(),
            offer: None,
            status: None,
        },
        modula_core::BundleFileKind::External { .. } => ClusterUpdateItem {
            provider: modula_content::packages::ProviderId::Local,
            github_hosted: file.is_github_hosted(),
            project_id: Some(file.kind.metadata_id()),
            fallback: file.display_name(),
            offer: None,
            status: None,
        },
    }
}

fn item_from_optional(package: &modula_core::BundleOptionalPackage) -> ClusterUpdateItem {
    ClusterUpdateItem {
        offer: Some((package.bundle_name.clone(), package.package_id.clone())),
        ..item_from_bundle_file(&package.file)
    }
}

async fn cluster_update_summary(
    cluster_id: i64,
    result: &modula_core::ApplyBundleUpdatesResult,
    services: &modula_core::LauncherServices,
) -> Option<ClusterUpdateSummary> {
    let updated: Vec<ClusterUpdateItem> = result
        .updates_applied
        .iter()
        .map(|u| item_from_bundle_file(&u.new_file))
        .collect();
    let added: Vec<ClusterUpdateItem> = result
        .additions_applied
        .iter()
        .map(|a| item_from_bundle_file(&a.new_file))
        .collect();
    let removed: Vec<ClusterUpdateItem> = result
        .removals_applied
        .iter()
        .map(|r| ClusterUpdateItem {
            provider: r
                .provider
                .unwrap_or(modula_content::packages::ProviderId::Local),
            github_hosted: false,
            project_id: r.project_id.clone(),
            fallback: r
                .display_name
                .clone()
                .unwrap_or_else(|| r.package_id.clone()),
            offer: None,
            status: None,
        })
        .collect();
    let optional: Vec<ClusterUpdateItem> = result
        .optional_available
        .iter()
        .map(item_from_optional)
        .collect();

    if updated.is_empty() && added.is_empty() && removed.is_empty() && optional.is_empty() {
        return None;
    }

    let cluster_name =
        modula_content::packages::PackageStore::get_cluster(cluster_id, &services.content())
            .await
            .map(|c| c.name)
            .unwrap_or_else(|_| t("modula.install.cluster_fallback").to_string());

    Some(ClusterUpdateSummary {
        cluster_id,
        cluster_name,
        updated,
        added,
        removed,
        optional,
    })
}

pub async fn cluster_update_notification(
    cluster_id: i64,
    result: &modula_core::ApplyBundleUpdatesResult,
    services: &modula_core::LauncherServices,
) -> Option<NotificationSpec> {
    let summary = cluster_update_summary(cluster_id, result, services).await?;
    let total = summary.total();
    // A bundle can offer an opt-in mod without changing anything else
    // "0 packages changed" would be both wrong and alarming
    let (title, body) = if total == 0 {
        let offers = summary.optional.len();
        (
            t("modula.install.optional_available.title"),
            if offers == 1 {
                tf(
                    "modula.install.optional_available.body.one",
                    &[&offers, &summary.cluster_name],
                )
            } else {
                tf(
                    "modula.install.optional_available.body.other",
                    &[&offers, &summary.cluster_name],
                )
            },
        )
    } else {
        (
            t("modula.install.cluster_updated.title"),
            if total == 1 {
                tf(
                    "modula.install.cluster_updated.body.one",
                    &[&total, &summary.cluster_name],
                )
            } else {
                tf(
                    "modula.install.cluster_updated.body.other",
                    &[&total, &summary.cluster_name],
                )
            },
        )
    };

    Some(NotificationSpec {
        title: title.to_string(),
        body,
        level: Level::Info,
        icon: Some(IconType::DownloadCloud02),
        progress: None,
        actions: vec![NotificationAction {
            label: t("modula.install.view_changes").to_string(),
            kind: NotificationActionKind::OpenClusterUpdate(vec![summary]),
        }],
        toast_only: false,
    })
}

pub async fn pending_optional_group(
    cluster_id: i64,
    pending: &[modula_core::PendingOptionalMod],
    services: &modula_core::LauncherServices,
) -> Option<OptionalModsGroup> {
    if pending.is_empty() {
        return None;
    }

    let mods: Vec<ClusterUpdateItem> = pending
        .iter()
        .map(|entry| ClusterUpdateItem {
            offer: Some((entry.bundle_name.clone(), entry.package_id.clone())),
            status: Some(entry.status),
            ..item_from_bundle_file(&entry.file)
        })
        .collect();

    Some(OptionalModsGroup {
        cluster_id,
        cluster_name: cluster_display_name(cluster_id, services).await,
        mods,
    })
}

pub use modula_core::install::{IncompatibleMode, InstallBlocked, InstallText, PackageInstall};

pub const TEXT: InstallText = InstallText {
    installing: |name| tf("modula.install.installing", &[&name]),
    required_by: |dependency, project| {
        tf("modula.install.required_by", &[&dependency, &project])
    },
    datapack_target: |name, world| tf("modula.install.datapack.target", &[&name, &world]),
    datapack_no_file: || t("modula.install.datapack.no_file").to_string(),
    datapack_not_zip: || t("modula.install.datapack.not_zip").to_string(),
    added: |name| tf("modula.install.added", &[&name]),
    added_with_dependencies: |name, count| {
        if count == 1 {
            tf(
                "modula.install.added_with_dependencies.one",
                &[&name, &count],
            )
        } else {
            tf(
                "modula.install.added_with_dependencies.other",
                &[&name, &count],
            )
        }
    },
    could_not_add: |missing| tf("modula.install.could_not_add", &[&missing]),
    live_deferred: || t("modula.install.live_deferred").to_string(),
};
