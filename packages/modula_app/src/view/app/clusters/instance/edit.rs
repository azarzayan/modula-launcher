use std::path::PathBuf;

use freya::prelude::*;
use modula_cluster::naming::{MAX_NAME_CHARS, validate_name};
use modula_common::domain::GameLoader;
use modula_core::GameVersionKind;
use modula_core::clusters::ClusterKind;

use super::details::{DetailsState, details_body, field};
use super::rail::{Rail, facts_card, rail, version_art};
use super::shell::{Shell, shell};
use crate::components::Dropdown;
use crate::hooks::{
    ClusterAction, game_versions, loader_versions, settled_or_loading, use_cluster_mutation,
    use_game_snapshot, use_game_versions, use_loader_versions, use_version_loaders,
};
use crate::i18n::t;

#[derive(Clone, PartialEq)]
pub struct InstanceFacts {
    pub cluster_id: i64,
    pub name: String,
    pub description: Option<String>,
    pub tags: Vec<String>,
    pub cover: Option<PathBuf>,
    pub mc_version: String,
    pub mc_loader: GameLoader,
    pub mc_loader_version: Option<String>,
    pub kind: ClusterKind,
    pub modpack: bool,
}

#[derive(PartialEq)]
pub struct EditInstanceModal {
    facts: InstanceFacts,
    on_close: EventHandler<()>,
}

impl EditInstanceModal {
    pub fn new(facts: InstanceFacts, on_close: impl Into<EventHandler<()>>) -> Self {
        Self {
            facts,
            on_close: on_close.into(),
        }
    }
}

fn name_limit(modpack: bool) -> Option<usize> {
    (!modpack).then_some(MAX_NAME_CHARS)
}

fn kind_label(kind: ClusterKind) -> &'static str {
    match kind {
        ClusterKind::Modula => "Modula",
        ClusterKind::Vanilla => "Vanilla",
        ClusterKind::Modded => t("modula.clusters.instance.edit.kind.modded"),
    }
}

const ALL_LOADERS: [GameLoader; 6] = [
    GameLoader::Vanilla,
    GameLoader::Fabric,
    GameLoader::NeoForge,
    GameLoader::Forge,
    GameLoader::Quilt,
    GameLoader::Ornithe,
];

impl Component for EditInstanceModal {
    fn render(&self) -> impl IntoElement {
        let mutation = use_cluster_mutation();
        let cluster_id = self.facts.cluster_id;
        let game_running = use_game_snapshot().is_active(cluster_id);

        let state = DetailsState::seeded(
            &self.facts.name,
            self.facts.description.as_deref(),
            &self.facts.tags,
        );
        let mut mc_version = use_state({
            let v = self.facts.mc_version.clone();
            move || v
        });
        let mut mc_loader = use_state({
            let l = self.facts.mc_loader;
            move || l
        });
        let mut mc_loader_version = use_state({
            let v = self.facts.mc_loader_version.clone();
            move || v
        });

        let picked_version = mc_version.read().clone();
        let picked_loader = *mc_loader.read();
        let picked_loader_version = mc_loader_version.read().clone();

        let versions_query = use_game_versions();
        let loaders_query = use_version_loaders(picked_version.clone());
        let loader_builds_query = use_loader_versions(picked_version.clone(), picked_loader);

        let mut version_options: Vec<String> = game_versions(&versions_query)
            .map(|list| {
                list.iter()
                    .filter(|v| v.kind == GameVersionKind::Release)
                    .map(|v| v.id.clone())
                    .collect()
            })
            .unwrap_or_default();
        if !version_options.contains(&picked_version) {
            version_options.insert(0, picked_version.clone());
        }

        let mut loader_options: Vec<GameLoader> = settled_or_loading(&loaders_query)
            .filter(|list| !list.is_empty())
            .unwrap_or_else(|| ALL_LOADERS.to_vec());
        if !loader_options.contains(&picked_loader) {
            loader_options.insert(0, picked_loader);
        }

        let existing = self.facts.cover.clone();
        let preview = state.preview_cover(existing.clone());
        let tags = state.tags.read().clone();
        let typed = state.typed_name();
        let name_problem = if typed == self.facts.name {
            None
        } else {
            validate_name(&typed, name_limit(self.facts.modpack)).err()
        };
        let ready = !typed.is_empty() && name_problem.is_none();

        let description = state.description.read().trim().to_string();
        let subtitle = if description.is_empty() {
            format!("{} · {}", kind_label(self.facts.kind), picked_version)
        } else {
            description
        };

        let title = if typed.is_empty() {
            self.facts.name.clone()
        } else {
            typed.clone()
        };

        let art = version_art(Some(&picked_version), Some(picked_loader));
        let art = match &preview {
            Some((path, true)) => art.picked_cover(Some(path.clone())),
            Some((path, false)) => art.cover(Some(path.clone())),
            None => art,
        };

        let loader = picked_loader.to_string();
        let loader_builds = loader_versions(&loader_builds_query);

        let version_controls = if game_running {
            rect().into_element()
        } else {
            let loader_labels: Vec<String> = loader_options.iter().map(ToString::to_string).collect();
            let mut build_options: Vec<String> = vec!["Latest".to_string()];
            build_options.extend(loader_builds.iter().cloned());
            let selected_build = picked_loader_version
                .clone()
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| "Latest".to_string());

            rect()
                .vertical()
                .width(Size::fill())
                .spacing(16.)
                .child(
                    rect()
                        .horizontal()
                        .width(Size::fill())
                        .content(Content::Flex)
                        .spacing(12.)
                        .child(
                            rect().width(Size::flex(1.0)).child(field(
                                t("modula.clusters.instance.edit.facts.version"),
                                Dropdown::new(picked_version.clone(), version_options.clone())
                                    .width(Size::fill())
                                    .height(Size::px(36.))
                                    .on_select({
                                        let options = version_options.clone();
                                        move |idx: usize| {
                                            if let Some(next) = options.get(idx)
                                                && *mc_version.peek() != *next
                                            {
                                                mc_version.set(next.clone());
                                                mc_loader_version.set(None);
                                            }
                                        }
                                    })
                                    .into_element(),
                            )),
                        )
                        .child(
                            rect().width(Size::flex(1.0)).child(field(
                                t("modula.clusters.instance.edit.facts.loader"),
                                Dropdown::new(loader.clone(), loader_labels)
                                    .width(Size::fill())
                                    .height(Size::px(36.))
                                    .on_select({
                                        let options = loader_options.clone();
                                        move |idx: usize| {
                                            if let Some(&next) = options.get(idx)
                                                && *mc_loader.peek() != next
                                            {
                                                mc_loader.set(next);
                                                mc_loader_version.set(None);
                                            }
                                        }
                                    })
                                    .into_element(),
                            )),
                        ),
                )
                .maybe_child((picked_loader != GameLoader::Vanilla).then(|| {
                    field(
                        t("modula.cluster.settings.loader.title"),
                        Dropdown::new(selected_build, build_options.clone())
                            .width(Size::fill())
                            .height(Size::px(36.))
                            .on_select(move |idx: usize| {
                                if idx == 0 {
                                    mc_loader_version.set(None);
                                } else if let Some(build) = build_options.get(idx) {
                                    mc_loader_version.set(Some(build.clone()));
                                }
                            })
                            .into_element(),
                    )
                }))
                .into_element()
        };

        let body = rect()
            .vertical()
            .width(Size::fill())
            .spacing(18.)
            .child(version_controls)
            .child(details_body(
                state,
                self.facts.name.clone(),
                existing,
                version_art(Some(&picked_version), Some(picked_loader)),
                name_problem,
                name_limit(self.facts.modpack),
            ))
            .into_element();

        let close_x = self.on_close.clone();
        let close_cancel = self.on_close.clone();
        let close_save = self.on_close.clone();
        let orig_version = self.facts.mc_version.clone();
        let orig_loader = self.facts.mc_loader;
        let orig_build = self.facts.mc_loader_version.clone();

        shell(Shell {
            rail: rail(Rail {
                art,
                title,
                subtitle,
                card: facts_card(vec![
                    (
                        t("modula.clusters.instance.edit.facts.type"),
                        kind_label(self.facts.kind).to_string(),
                    ),
                    (
                        t("modula.clusters.instance.edit.facts.version"),
                        picked_version.clone(),
                    ),
                    (t("modula.clusters.instance.edit.facts.loader"), loader),
                ]),
                tags,
            }),
            eyebrow: Some(t("modula.clusters.instance.edit.eyebrow").to_string()),
            title: t("modula.clusters.instance.edit.title").to_string(),
            subtitle: t("modula.clusters.instance.edit.subtitle").to_string(),
            body,
            scrolls_itself: false,
            note: t("modula.clusters.instance.edit.note").to_string(),
            secondary_label: t("modula.common.cancel").to_string(),
            primary_label: t("modula.clusters.instance.edit.save").to_string(),
            primary_enabled: ready,
            primary_busy: false,
            on_close: (move |()| close_x.call(())).into(),
            on_secondary: (move |()| close_cancel.call(())).into(),
            on_primary: (move |()| {
                let next_version = mc_version.read().clone();
                let next_loader = *mc_loader.read();
                let next_build = if next_loader == GameLoader::Vanilla {
                    None
                } else {
                    mc_loader_version.read().clone()
                };
                mutation.mutate(ClusterAction::UpdateInstance {
                    cluster_id,
                    name: state.typed_name(),
                    mc_version: (next_version != orig_version).then_some(next_version),
                    mc_loader: (next_loader != orig_loader).then_some(next_loader),
                    mc_loader_version: (next_build != orig_build).then_some(next_build),
                    description: state.description_value(),
                    tags: state.tags.read().clone(),
                    cover_source: state.cover.read().clone(),
                    clear_cover: *state.cover_cleared.read(),
                });
                close_save.call(());
            })
            .into(),
        })
    }
}
