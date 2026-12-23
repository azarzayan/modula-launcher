use std::path::PathBuf;

use freya::prelude::*;
use freya::router::RouterContext;
use modula_tune::{
    HardwareProbe, TunePlan, TunePreset, apply_options_with_snapshot, compute_plan,
    read_backup_sync, restore_options_snapshot,
};
use modula_common::patch::Patch;
use modula_core::clusters::Cluster;
use modula_core::settings::ProfileUpdate;

use crate::Route;
use crate::components::{Button, Icon, IconType, ScrollArea, Segment, SegmentedControl};
use crate::hooks::{
    settled_or_loading, use_clusters, use_dispatch, use_game_snapshot, use_settings_snapshot,
};
use crate::i18n::{t, tf};
use crate::theme::{self, colors, rounded, text_size};
use crate::ui::{border_all_color, glass_border_color, glass_surface};
use crate::view::app::cluster::{
    format_ram_gb, friendly_gc_summary, friendly_visual_summary, simple_preset_summary,
};

#[derive(PartialEq)]
pub struct SmartTuneHub;

impl Component for SmartTuneHub {
    fn render(&self) -> impl IntoElement {
        let clusters = settled_or_loading(&use_clusters()).unwrap_or_default();
        let game = use_game_snapshot();
        let dispatch = use_dispatch();
        let global = use_settings_snapshot().settings.global_game_settings;

        let selected_preset = use_state(|| TunePreset::Smp);
        let show_tech = use_state(|| false);
        let mut busy = use_state(|| false);
        let mut revision = use_state(|| 0u32);
        let hardware = use_hook(HardwareProbe::detect);

        let preset = *selected_preset.read();
        let tech_open = *show_tech.read();
        let _rev = *revision.read();
        let is_busy = *busy.read();

        let cluster_running = |cluster: &Cluster| -> bool {
            let dir = cluster.game_dir().ok();
            game.is_running(cluster.id)
                || dir.as_ref().is_some_and(|d| {
                    game.running_clusters().any(|id| {
                        clusters
                            .iter()
                            .any(|c| c.id == id && c.game_dir().is_ok_and(|other| &other == d))
                    })
                })
        };

        let sample_plan = compute_plan(
            preset,
            &hardware,
            "1.21.4",
            modula_common::domain::GameLoader::Fabric,
            None,
        );

        let eligible_targets: Vec<(i64, String, PathBuf, TunePlan)> = clusters
            .iter()
            .filter(|c| !cluster_running(c))
            .filter_map(|c| {
                let dir = c.game_dir().ok()?;
                let plan = compute_plan(preset, &hardware, &c.mc_version, c.mc_loader, None);
                Some((c.id, c.name.clone(), dir, plan))
            })
            .collect();

        let tune_all_targets = eligible_targets.clone();
        let tune_all_dispatch = dispatch.clone();
        let can_tune_all = !is_busy && !eligible_targets.is_empty();

        rect()
            .vertical()
            .width(Size::fill())
            .height(Size::fill())
            .overflow(Overflow::Clip)
            .child(
                ScrollArea::new()
                    .width(Size::fill())
                    .height(Size::fill())
                    .scrollbar_gutter(true)
                    .child(
                        rect()
                            .vertical()
                            .width(Size::fill())
                            .padding(Gaps::new(8., 28., 24., 16.))
                            .spacing(16.)
                            .child(hub_header(&hardware))
                            .child(hardware_telemetry_card(
                                &hardware,
                                selected_preset,
                                preset,
                                &sample_plan,
                                global.mem_max.unwrap_or_else(modula_common::default_mem_max),
                                show_tech,
                                tech_open,
                                can_tune_all,
                                eligible_targets.len(),
                                move || {
                                    let targets = tune_all_targets.clone();
                                    let dispatch = tune_all_dispatch.clone();
                                    if targets.is_empty() {
                                        return;
                                    }
                                    for (id, _, _, plan) in &targets {
                                        dispatch.update_cluster_profile(
                                            *id,
                                            ProfileUpdate {
                                                mem_max: Patch::Set(plan.target_heap_mb),
                                                launch_args: Patch::Set(plan.launch_args_string()),
                                                ..Default::default()
                                            },
                                        );
                                    }
                                    busy.set(true);
                                    spawn(async move {
                                        let mut updated = 0usize;
                                        let mut failed = 0usize;
                                        for (_, _, dir, plan) in targets {
                                            match apply_options_with_snapshot(&dir, &plan).await {
                                                Ok(_) => updated += 1,
                                                Err(_) => failed += 1,
                                            }
                                        }
                                        *revision.write() += 1;
                                        busy.set(false);
                                        if failed == 0 {
                                            dispatch
                                                .notify(tf(
                                                    "modula.smart_tune.bulk.applied.title",
                                                    &[&preset.label()],
                                                ))
                                                .body(tf(
                                                    "modula.smart_tune.bulk.applied.body",
                                                    &[&updated],
                                                ))
                                                .info()
                                                .toast_only()
                                                .send();
                                        } else {
                                            dispatch
                                                .notify(t("modula.smart_tune.bulk.warnings.title"))
                                                .body(tf(
                                                    "modula.smart_tune.bulk.warnings.body",
                                                    &[&updated, &failed],
                                                ))
                                                .error()
                                                .toast_only()
                                                .send();
                                        }
                                    });
                                },
                            ))
                            .child(instances_section(
                                &clusters,
                                &hardware,
                                preset,
                                is_busy,
                                &cluster_running,
                                dispatch.clone(),
                                busy,
                                revision,
                            )),
                    ),
            )
            .into_element()
    }
}

fn hub_header(hardware: &HardwareProbe) -> Element {
    rect()
        .horizontal()
        .width(Size::fill())
        .content(Content::Flex)
        .cross_align(Alignment::Center)
        .spacing(12.)
        .child(
            rect()
                .vertical()
                .width(Size::flex(1.0))
                .spacing(4.)
                .child(
                    label()
                        .text(t("modula.smart_tune.title"))
                        .font_size(text_size(28.))
                        .font_weight(FontWeight::BOLD)
                        .color(colors::fg_primary()),
                )
                .child(
                    label()
                        .text(t("modula.smart_tune.subtitle"))
                        .width(Size::fill())
                        .font_size(text_size(13.))
                        .color(colors::fg_secondary()),
                ),
        )
        .child(
            rect()
                .padding(Gaps::new_symmetric(6., 12.))
                .corner_radius(rounded(999.))
                .background(glass_surface())
                .border(border_all_color(1., glass_border_color()))
                .child(
                    label()
                        .text(tf(
                            "modula.smart_tune.ram_badge",
                            &[&format_ram_gb(hardware.total_ram_mb)],
                        ))
                        .max_lines(1)
                        .font_size(text_size(12.))
                        .font_weight(FontWeight::MEDIUM)
                        .color(colors::brand()),
                ),
        )
        .into_element()
}

#[allow(clippy::too_many_arguments)]
fn hardware_telemetry_card(
    hardware: &HardwareProbe,
    selected_preset: State<TunePreset>,
    preset: TunePreset,
    plan: &TunePlan,
    global_mem: u32,
    mut show_tech: State<bool>,
    tech_open: bool,
    can_tune_all: bool,
    eligible_count: usize,
    on_tune_all: impl FnMut() + 'static,
) -> Element {
    let mut on_tune_all = on_tune_all;

    let control = SegmentedControl::new(selected_preset)
        .equal_width(96.)
        .segments(TunePreset::ALL.into_iter().map(|p| {
            Segment::new(p)
                .label(p.label())
                .tooltip(simple_preset_summary(p))
        }));

    rect()
        .vertical()
        .width(Size::fill())
        .padding(Gaps::new_symmetric(14., 18.))
        .spacing(12.)
        .corner_radius(rounded(12.))
        .background(glass_surface())
        .border(border_all_color(1., glass_border_color()))
        .child(
            rect()
                .horizontal()
                .width(Size::fill())
                .content(Content::Flex)
                .cross_align(Alignment::Center)
                .spacing(12.)
                .child(control)
                .child(
                    label()
                        .text(simple_preset_summary(preset))
                        .width(Size::flex(1.0))
                        .font_size(text_size(12.5))
                        .color(colors::fg_secondary()),
                )
                .child(
                    Button::new()
                        .medium()
                        .primary()
                        .enabled(can_tune_all)
                        .maybe(can_tune_all, |el| el.on_press(move |_| on_tune_all()))
                        .child(Icon::new(IconType::Sliders04).size(15.))
                        .text(tf("modula.smart_tune.optimize_all", &[&eligible_count])),
                ),
        )
        .child(
            rect()
                .horizontal()
                .width(Size::fill())
                .content(Content::Flex)
                .cross_align(Alignment::Center)
                .spacing(10.)
                .child(
                    label()
                        .text(tf(
                            "modula.smart_tune.plan_line",
                            &[
                                &format_ram_gb(plan.target_heap_mb),
                                &friendly_visual_summary(plan),
                                &friendly_gc_summary(plan),
                            ],
                        ))
                        .width(Size::flex(1.0))
                        .max_lines(1)
                        .font_size(text_size(12.))
                        .color(colors::fg_secondary()),
                )
                .child(
                    rect()
                        .horizontal()
                        .cross_align(Alignment::Center)
                        .spacing(6.)
                        .padding(Gaps::new_symmetric(5., 10.))
                        .corner_radius(rounded(999.))
                        .background(colors::component_bg())
                        .border(border_all_color(1., colors::component_border()))
                        .cursor(CursorIcon::Pointer)
                        .on_press(move |_| {
                            let next = !*show_tech.peek();
                            show_tech.set(next);
                        })
                        .child(
                            Icon::new(if tech_open {
                                IconType::ChevronDown
                            } else {
                                IconType::ChevronRight
                            })
                            .size(12.)
                            .color(colors::fg_secondary()),
                        )
                        .child(
                            label()
                                .text(t("modula.smart_tune.technical_details"))
                                .max_lines(1)
                                .font_size(text_size(11.5))
                                .color(colors::fg_secondary()),
                        ),
                ),
        )
        .maybe_child(tech_open.then(|| {
            rect()
                .vertical()
                .width(Size::fill())
                .spacing(10.)
                .child(
                    rect()
                        .horizontal()
                        .width(Size::fill())
                        .content(Content::Flex)
                        .spacing(10.)
                        .child(stat_tile(
                            t("modula.smart_tune.detected_cpu"),
                            format!(
                                "{} ({}c/{}t)",
                                hardware.cpu_brand, hardware.physical_cores, hardware.logical_cores
                            ),
                            colors::fg_primary(),
                        ))
                        .child(stat_tile(
                            t("modula.smart_tune.memory_budget"),
                            tf(
                                "modula.smart_tune.memory_budget_value",
                                &[&plan.target_heap_mb, &plan.reserved_os_mb],
                            ),
                            colors::brand(),
                        ))
                        .child(stat_tile(
                            t("modula.smart_tune.collector_policy"),
                            tf(
                                "modula.smart_tune.collector_policy_value",
                                &[&plan.gc_strategy.label(), &global_mem],
                            ),
                            colors::fg_primary(),
                        )),
                )
                .child(
                    rect()
                        .width(Size::fill())
                        .padding(Gaps::new_symmetric(8., 12.))
                        .corner_radius(rounded(8.))
                        .background(colors::page())
                        .border(border_all_color(1., colors::component_border()))
                        .child(
                            label()
                                .text(tf(
                                    "modula.smart_tune.generated_flags",
                                    &[&preset.label(), &plan.launch_args_string()],
                                ))
                                .width(Size::fill())
                                .font_family(theme::mono_font())
                                .font_size(text_size(11.5))
                                .color(colors::fg_secondary()),
                        ),
                )
                .into_element()
        }))
        .into_element()
}

fn stat_tile(title: &str, value: String, value_color: Color) -> Element {
    rect()
        .vertical()
        .width(Size::flex(1.0))
        .padding(Gaps::new_all(12.))
        .spacing(4.)
        .corner_radius(rounded(10.))
        .background(colors::card())
        .border(border_all_color(1., colors::component_border()))
        .child(
            label()
                .text(title.to_string())
                .font_size(text_size(11.))
                .color(colors::fg_secondary()),
        )
        .child(
            label()
                .text(value)
                .width(Size::fill())
                .font_size(text_size(13.))
                .font_weight(FontWeight::SEMI_BOLD)
                .color(value_color),
        )
        .into_element()
}

#[allow(clippy::too_many_arguments)]
fn instances_section(
    clusters: &[Cluster],
    hardware: &HardwareProbe,
    preset: TunePreset,
    is_busy: bool,
    is_running: &dyn Fn(&Cluster) -> bool,
    dispatch: crate::hooks::Actions,
    busy: State<bool>,
    revision: State<u32>,
) -> Element {
    let mut section = rect().vertical().width(Size::fill()).spacing(12.).child(
        label()
            .text(tf("modula.smart_tune.managed_instances", &[&clusters.len()]))
            .font_size(text_size(16.))
            .font_weight(FontWeight::SEMI_BOLD)
            .color(colors::fg_primary()),
    );

    if clusters.is_empty() {
        return section
            .child(
                rect()
                    .width(Size::fill())
                    .padding(Gaps::new_symmetric(22., 24.))
                    .corner_radius(rounded(12.))
                    .background(colors::page_elevated())
                    .border(border_all_color(1., colors::component_border()))
                    .horizontal()
                    .content(Content::Flex)
                    .cross_align(Alignment::Center)
                    .spacing(12.)
                    .child(
                        label()
                            .text(t("modula.smart_tune.no_instances"))
                            .width(Size::flex(1.0))
                            .font_size(text_size(13.))
                            .color(colors::fg_secondary()),
                    )
                    .child(
                        Button::new()
                            .medium()
                            .secondary()
                            .on_press(|_| {
                                let _ = RouterContext::get().push(Route::Clusters {});
                            })
                            .text(t("modula.smart_tune.go_to_instances")),
                    ),
            )
            .into_element();
    }

    for cluster in clusters {
        section = section.child(instance_tune_row(
            cluster,
            hardware,
            preset,
            is_busy,
            is_running(cluster),
            dispatch.clone(),
            busy,
            revision,
        ));
    }

    section.into_element()
}

#[allow(clippy::too_many_arguments)]
fn instance_tune_row(
    cluster: &Cluster,
    hardware: &HardwareProbe,
    preset: TunePreset,
    is_busy: bool,
    running: bool,
    dispatch: crate::hooks::Actions,
    mut busy: State<bool>,
    mut revision: State<u32>,
) -> Element {
    let cluster_id = cluster.id;
    let game_dir = cluster.game_dir().ok();
    let plan = compute_plan(
        preset,
        hardware,
        &cluster.mc_version,
        cluster.mc_loader,
        None,
    );
    let backup = game_dir.as_deref().and_then(read_backup_sync);
    let can_edit = !is_busy && !running && game_dir.is_some();

    let apply_dir = game_dir.clone();
    let apply_plan = plan.clone();
    let apply_dispatch = dispatch.clone();
    let apply_name = cluster.name.clone();

    let rollback_dir = game_dir.clone();
    let rollback_dispatch = dispatch;
    let rollback_name = cluster.name.clone();

    rect()
        .horizontal()
        .width(Size::fill())
        .content(Content::Flex)
        .cross_align(Alignment::Center)
        .padding(Gaps::new_symmetric(14., 18.))
        .spacing(12.)
        .corner_radius(rounded(10.))
        .background(glass_surface())
        .border(border_all_color(1., glass_border_color()))
        .child(
            rect()
                .vertical()
                .width(Size::flex(1.0))
                .spacing(4.)
                .child(
                    rect()
                        .horizontal()
                        .cross_align(Alignment::Center)
                        .spacing(8.)
                        .child(
                            label()
                                .text(cluster.name.clone())
                                .font_size(text_size(14.))
                                .font_weight(FontWeight::SEMI_BOLD)
                                .color(colors::fg_primary()),
                        )
                        .maybe_child(backup.as_ref().map(|snap| {
                            label()
                                .text(tf("modula.smart_tune.snapshot_badge", &[&snap.preset.label()]))
                                .font_size(text_size(11.))
                                .color(colors::success())
                                .into_element()
                        }))
                        .maybe_child(running.then(|| {
                            label()
                                .text(t("modula.smart_tune.running_badge"))
                                .font_size(text_size(11.))
                                .color(colors::code_warn())
                                .into_element()
                        })),
                )
                .child(
                    label()
                        .text(format!(
                            "MC {} ({}) · {} · {}",
                            cluster.mc_version,
                            cluster.mc_loader.real_name(),
                            format_ram_gb(plan.target_heap_mb),
                            friendly_gc_summary(&plan),
                        ))
                        .width(Size::fill())
                        .font_size(text_size(12.))
                        .color(colors::fg_secondary()),
                ),
        )
        .child(
            Button::new()
                .small()
                .primary()
                .enabled(can_edit)
                .maybe(can_edit, |el| {
                    el.on_press(move |_| {
                        let Some(dir) = apply_dir.clone() else {
                            return;
                        };
                        let plan = apply_plan.clone();
                        let dispatch = apply_dispatch.clone();
                        let name = apply_name.clone();

                        dispatch.update_cluster_profile(
                            cluster_id,
                            ProfileUpdate {
                                mem_max: Patch::Set(plan.target_heap_mb),
                                launch_args: Patch::Set(plan.launch_args_string()),
                                ..Default::default()
                            },
                        );

                        busy.set(true);
                        spawn(async move {
                            match apply_options_with_snapshot(&dir, &plan).await {
                                Ok(report) => {
                                    *revision.write() += 1;
                                    dispatch
                                        .notify(tf("modula.smart_tune.applied.title", &[&name]))
                                        .body(tf(
                                            "modula.smart_tune.applied.body",
                                            &[&format_ram_gb(plan.target_heap_mb), &report.updated_keys],
                                        ))
                                        .info()
                                        .toast_only()
                                        .send();
                                }
                                Err(err) => {
                                    dispatch
                                        .notify(tf("modula.smart_tune.failed.title", &[&name]))
                                        .body(err.to_string())
                                        .error()
                                        .toast_only()
                                        .send();
                                }
                            }
                            busy.set(false);
                        });
                    })
                })
                .child(Icon::new(IconType::CheckCircle).size(14.))
                .text(tf("modula.smart_tune.apply_preset", &[&preset.label()])),
        )
        .maybe_child(backup.is_some().then(|| {
            Button::new()
                .small()
                .secondary()
                .enabled(can_edit)
                .maybe(can_edit, |el| {
                    el.on_press(move |_| {
                        let Some(dir) = rollback_dir.clone() else {
                            return;
                        };
                        let dispatch = rollback_dispatch.clone();
                        let name = rollback_name.clone();
                        busy.set(true);
                        spawn(async move {
                            match restore_options_snapshot(&dir).await {
                                Ok(true) => {
                                    *revision.write() += 1;
                                    dispatch
                                        .notify(tf("modula.smart_tune.restored.title", &[&name]))
                                        .body(t("modula.smart_tune.restored.body"))
                                        .info()
                                        .toast_only()
                                        .send();
                                }
                                Ok(false) => *revision.write() += 1,
                                Err(err) => {
                                    dispatch
                                        .notify(t("modula.smart_tune.restore_failed.title"))
                                        .body(err.to_string())
                                        .error()
                                        .toast_only()
                                        .send();
                                }
                            }
                            busy.set(false);
                        });
                    })
                })
                .child(Icon::new(IconType::RefreshCcw02).size(14.))
                .text(t("modula.smart_tune.undo"))
                .into_element()
        }))
        .child(
            Button::new()
                .small()
                .ghost()
                .on_press(move |_| {
                    let _ = RouterContext::get().push(Route::ClusterOverview { cluster_id });
                })
                .child(Icon::new(IconType::ArrowRight).size(14.))
                .text(t("modula.smart_tune.overview")),
        )
        .into_element()
}
