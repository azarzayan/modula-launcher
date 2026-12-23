use std::path::PathBuf;

use freya::prelude::*;
use modula_tune::{
    HardwareProbe, TunePlan, TunePreset, apply_options_with_snapshot, compute_plan,
    read_backup_sync, restore_options_snapshot,
};
use modula_common::patch::Patch;
use modula_core::settings::ProfileUpdate;

use crate::components::{Button, Icon, IconType, Segment, SegmentedControl};
use crate::hooks::{
    settled_or_loading, try_game_profile, use_clusters, use_dispatch, use_game_profile,
    use_game_snapshot, use_settings_snapshot,
};
use crate::theme::{self, colors, rounded, text_size};
use crate::ui::border_all_color;

pub(crate) fn format_ram_gb(mb: u32) -> String {
    if mb.is_multiple_of(1024) {
        format!("{} GB", mb / 1024)
    } else {
        format!("{:.1} GB", f64::from(mb) / 1024.0)
    }
}

pub(crate) fn simple_preset_summary(preset: TunePreset) -> &'static str {
    match preset {
        TunePreset::Potato => "Highest FPS on low-spec PCs and integrated graphics.",
        TunePreset::Pvp => "Smooth frame pacing and crisp visibility for combat.",
        TunePreset::Smp => "Recommended balance for multiplayer servers and mods.",
        TunePreset::Quality => "Longer view distance and richer visuals.",
    }
}

pub(crate) fn friendly_visual_summary(plan: &TunePlan) -> String {
    let chunks = plan
        .options_overrides
        .get("renderDistance")
        .map(String::as_str)
        .unwrap_or("12");
    let graphics = match plan.options_overrides.get("graphicsMode").map(String::as_str) {
        Some("fast") => "Fast graphics",
        Some("fancy") => "Fancy graphics",
        Some(other) => other,
        None => "Balanced graphics",
    };
    let fps = match plan.options_overrides.get("maxFps").map(String::as_str) {
        Some("260") => "Uncapped FPS".to_string(),
        Some(v) => format!("{v} FPS cap"),
        None => "Auto FPS".to_string(),
    };
    format!("{chunks} chunks · {graphics} · {fps}")
}

pub(crate) fn friendly_gc_summary(plan: &TunePlan) -> &'static str {
    match plan.gc_strategy {
        modula_tune::GcStrategy::GenerationalZgc => "Low-stutter mode (ZGC)",
        modula_tune::GcStrategy::TunedG1Gc => "Balanced mode (G1GC)",
    }
}

#[derive(PartialEq)]
pub struct SmartTunePanel {
    pub cluster_id: i64,
}

impl Component for SmartTunePanel {
    fn render(&self) -> impl IntoElement {
        let cluster_id = self.cluster_id;
        let clusters = settled_or_loading(&use_clusters()).unwrap_or_default();
        let Some(cluster) = clusters.iter().find(|c| c.id == cluster_id).cloned() else {
            return rect().into_element();
        };

        let global = use_settings_snapshot().settings.global_game_settings;
        let profile_query = use_game_profile(cluster.setting_profile_name.clone());
        let profile = try_game_profile(&profile_query);
        let dispatch = use_dispatch();
        let game = use_game_snapshot();

        let game_dir = cluster.game_dir().ok();
        let running = game.is_running(cluster_id)
            || game_dir.as_ref().is_some_and(|dir| {
                game.running_clusters().any(|id| {
                    clusters
                        .iter()
                        .any(|c| c.id == id && c.game_dir().is_ok_and(|d| &d == dir))
                })
            });

        let selected_preset = use_state(|| TunePreset::Smp);
        let mut show_details = use_state(|| false);
        let mut busy = use_state(|| false);
        let mut backup_rev = use_state(|| 0u32);
        let hardware = use_hook(HardwareProbe::detect);

        let preset = *selected_preset.read();
        let details_open = *show_details.read();
        let plan = compute_plan(
            preset,
            &hardware,
            &cluster.mc_version,
            cluster.mc_loader,
            None,
        );

        let backup_meta = {
            let _ = *backup_rev.read();
            game_dir.as_deref().and_then(read_backup_sync)
        };

        let active_mem = profile
            .as_ref()
            .and_then(|p| p.mem_max)
            .or(global.mem_max)
            .unwrap_or_else(modula_common::default_mem_max);
        let mem_overridden = profile.as_ref().and_then(|p| p.mem_max).is_some();
        let has_args_override = profile
            .as_ref()
            .and_then(|p| p.launch_args.as_ref())
            .is_some_and(|args| !args.trim().is_empty());

        let is_busy = *busy.read();
        let can_edit = !is_busy && !running && game_dir.is_some();

        let apply_game_dir = game_dir.clone();
        let apply_plan = plan.clone();
        let apply_dispatch = dispatch.clone();
        let apply_cluster_name = cluster.name.clone();

        let rollback_game_dir = game_dir.clone();
        let rollback_dispatch = dispatch.clone();

        let reset_dispatch = dispatch.clone();

        let mut card = rect()
            .vertical()
            .width(Size::fill())
            .spacing(12.)
            .child(header_row(
                &cluster.mc_version,
                &cluster.mc_loader.real_name(),
                &hardware,
                backup_meta.is_some(),
            ))
            .child(preset_picker(selected_preset, preset))
            .child(simple_summary_card(&plan, active_mem, backup_meta.as_ref()))
            .child(details_toggle_row(details_open, move || {
                let next = !*show_details.peek();
                show_details.set(next);
            }))
            .maybe_child(details_open.then(|| {
                technical_details_card(
                    &plan,
                    active_mem,
                    mem_overridden,
                    has_args_override,
                    can_edit,
                    move || {
                        reset_dispatch.update_cluster_profile(
                            cluster_id,
                            ProfileUpdate {
                                mem_max: Patch::Clear,
                                launch_args: Patch::Clear,
                                ..Default::default()
                            },
                        );
                        reset_dispatch
                            .notify("JVM overrides cleared")
                            .body("Profile memory and launch flags now use your global defaults.")
                            .info()
                            .toast_only()
                            .send();
                    },
                )
            }))
            .child(action_row(
                preset,
                can_edit,
                backup_meta.is_some(),
                move || {
                    let Some(dir): Option<PathBuf> = apply_game_dir.clone() else {
                        return;
                    };
                    let plan_for_task = apply_plan.clone();
                    let dispatch_for_task = apply_dispatch.clone();
                    let cluster_name = apply_cluster_name.clone();

                    dispatch_for_task.update_cluster_profile(
                        cluster_id,
                        ProfileUpdate {
                            mem_max: Patch::Set(plan_for_task.target_heap_mb),
                            launch_args: Patch::Set(plan_for_task.launch_args_string()),
                            ..Default::default()
                        },
                    );

                    busy.set(true);
                    spawn(async move {
                        match apply_options_with_snapshot(&dir, &plan_for_task).await {
                            Ok(report) => {
                                *backup_rev.write() += 1;
                                dispatch_for_task
                                    .notify(format!(
                                        "SmartTune ({}) applied",
                                        plan_for_task.preset.label()
                                    ))
                                    .body(format!(
                                        "{cluster_name}: {} RAM · {} settings updated",
                                        format_ram_gb(plan_for_task.target_heap_mb),
                                        report.updated_keys
                                    ))
                                    .info()
                                    .toast_only()
                                    .send();
                            }
                            Err(err) => {
                                dispatch_for_task
                                    .notify("SmartTune failed to save settings")
                                    .body(err.to_string())
                                    .error()
                                    .toast_only()
                                    .send();
                            }
                        }
                        busy.set(false);
                    });
                },
                move || {
                    let Some(dir): Option<PathBuf> = rollback_game_dir.clone() else {
                        return;
                    };
                    let dispatch_for_task = rollback_dispatch.clone();
                    busy.set(true);
                    spawn(async move {
                        match restore_options_snapshot(&dir).await {
                            Ok(true) => {
                                *backup_rev.write() += 1;
                                dispatch_for_task
                                    .notify("Restored previous game settings")
                                    .body("Your original options.txt was restored cleanly.")
                                    .info()
                                    .toast_only()
                                    .send();
                            }
                            Ok(false) => {
                                *backup_rev.write() += 1;
                            }
                            Err(err) => {
                                dispatch_for_task
                                    .notify("Restore failed")
                                    .body(err.to_string())
                                    .error()
                                    .toast_only()
                                    .send();
                            }
                        }
                        busy.set(false);
                    });
                },
            ));

        if running {
            card = card.child(
                label()
                    .text("Close Minecraft in this profile before changing SmartTune settings.")
                    .width(Size::fill())
                    .font_size(text_size(12.))
                    .color(colors::code_warn()),
            );
        }

        card.into_element()
    }
}

fn header_row(
    mc_version: &str,
    loader_name: &str,
    hardware: &HardwareProbe,
    has_backup: bool,
) -> Element {
    let badge = if has_backup {
        info_pill("Backup ready".to_string(), colors::success())
    } else {
        info_pill(
            format!("{} PC", format_ram_gb(hardware.total_ram_mb)),
            colors::fg_secondary(),
        )
    };

    rect()
        .horizontal()
        .width(Size::fill())
        .content(Content::Flex)
        .cross_align(Alignment::Center)
        .spacing(10.)
        .child(
            label()
                .text(format!(
                    "Pick a preset for {mc_version} ({loader_name}) — we handle RAM & settings safely."
                ))
                .width(Size::flex(1.0))
                .font_size(text_size(12.5))
                .color(colors::fg_secondary()),
        )
        .child(badge)
        .into_element()
}

fn info_pill(text: String, text_color: Color) -> Element {
    rect()
        .padding(Gaps::new_symmetric(4., 9.))
        .corner_radius(rounded(999.))
        .background(colors::component_bg())
        .border(border_all_color(1., colors::component_border()))
        .child(
            label()
                .text(text)
                .max_lines(1)
                .font_size(text_size(11.))
                .font_weight(FontWeight::MEDIUM)
                .color(text_color),
        )
        .into_element()
}

fn preset_picker(selected: State<TunePreset>, active: TunePreset) -> Element {
    let control = SegmentedControl::new(selected)
        .equal_width(98.)
        .segments(TunePreset::ALL.into_iter().map(|preset| {
            Segment::new(preset)
                .label(preset.label())
                .tooltip(simple_preset_summary(preset))
        }));

    rect()
        .vertical()
        .width(Size::fill())
        .spacing(8.)
        .child(control)
        .child(
            label()
                .text(simple_preset_summary(active))
                .width(Size::fill())
                .font_size(text_size(12.))
                .color(colors::fg_secondary()),
        )
        .into_element()
}

fn simple_summary_card(
    plan: &TunePlan,
    active_mem: u32,
    backup: Option<&modula_tune::OptionsSnapshot>,
) -> Element {
    let ram_value = if active_mem == plan.target_heap_mb {
        format!("{} (active)", format_ram_gb(plan.target_heap_mb))
    } else {
        format!(
            "{} (was {})",
            format_ram_gb(plan.target_heap_mb),
            format_ram_gb(active_mem)
        )
    };

    let mut card = rect()
        .vertical()
        .width(Size::fill())
        .padding(Gaps::new_all(12.))
        .spacing(8.)
        .corner_radius(rounded(10.))
        .background(colors::card())
        .border(border_all_color(1., colors::component_border()))
        .child(metric_line("Memory Limit", ram_value))
        .child(metric_line("Visuals & FPS", friendly_visual_summary(plan)))
        .child(metric_line(
            "Performance Mode",
            friendly_gc_summary(plan).to_string(),
        ));

    if let Some(snap) = backup {
        card = card.child(
            label()
                .text(format!(
                    "Previous settings backed up ({}). You can undo anytime.",
                    snap.preset.label()
                ))
                .width(Size::fill())
                .font_size(text_size(11.))
                .color(colors::success()),
        );
    }

    card.into_element()
}

fn details_toggle_row(expanded: bool, mut on_toggle: impl FnMut() + 'static) -> Element {
    rect()
        .horizontal()
        .width(Size::fill())
        .content(Content::Flex)
        .cross_align(Alignment::Center)
        .padding(Gaps::new_symmetric(6., 10.))
        .spacing(6.)
        .corner_radius(rounded(8.))
        .background(colors::component_bg())
        .border(border_all_color(1., colors::component_border()))
        .cursor(CursorIcon::Pointer)
        .on_press(move |_| on_toggle())
        .child(
            Icon::new(if expanded {
                IconType::ChevronDown
            } else {
                IconType::ChevronRight
            })
            .size(13.)
            .color(colors::fg_secondary()),
        )
        .child(
            label()
                .text("Technical details")
                .width(Size::flex(1.0))
                .font_size(text_size(12.))
                .font_weight(FontWeight::MEDIUM)
                .color(colors::fg_secondary()),
        )
        .child(
            label()
                .text("JVM flags & options.txt")
                .font_size(text_size(11.))
                .color(colors::fg_secondary()),
        )
        .into_element()
}

fn technical_details_card(
    plan: &TunePlan,
    active_mem: u32,
    mem_overridden: bool,
    has_args_override: bool,
    can_edit: bool,
    mut on_reset_jvm: impl FnMut() + 'static,
) -> Element {
    let mut card = rect()
        .vertical()
        .width(Size::fill())
        .padding(Gaps::new_all(12.))
        .spacing(6.)
        .corner_radius(rounded(10.))
        .background(colors::page())
        .border(border_all_color(1., colors::component_border()))
        .child(metric_line(
            "Exact Heap / OS Reserve",
            format!("{} MiB / {} MiB", plan.target_heap_mb, plan.reserved_os_mb),
        ))
        .child(metric_line(
            "Collector & Java",
            format!("{} · Java {}", plan.gc_strategy.label(), plan.effective_java_major),
        ))
        .child(metric_line(
            "Current Override",
            format!(
                "{} MiB ({})",
                active_mem,
                if mem_overridden { "custom" } else { "global" }
            ),
        ))
        .child(
            rect()
                .width(Size::fill())
                .padding(Gaps::new_symmetric(7., 9.))
                .corner_radius(rounded(6.))
                .background(colors::card())
                .border(border_all_color(1., colors::component_border()))
                .child(
                    label()
                        .text(plan.launch_args_string())
                        .width(Size::fill())
                        .font_family(theme::mono_font())
                        .font_size(text_size(10.5))
                        .color(colors::fg_secondary()),
                ),
        );

    for note in &plan.notes {
        card = card.child(
            label()
                .text(note.clone())
                .width(Size::fill())
                .font_size(text_size(11.))
                .color(colors::code_info()),
        );
    }

    if mem_overridden || has_args_override {
        card = card.child(
            rect()
                .horizontal()
                .width(Size::fill())
                .main_align(Alignment::End)
                .child(
                    Button::new()
                        .small()
                        .ghost()
                        .enabled(can_edit)
                        .maybe(can_edit, |el| el.on_press(move |_| on_reset_jvm()))
                        .text("Reset JVM to global default"),
                ),
        );
    }

    card.into_element()
}

fn metric_line(key: &str, value: String) -> Element {
    rect()
        .horizontal()
        .width(Size::fill())
        .content(Content::Flex)
        .cross_align(Alignment::Center)
        .spacing(8.)
        .child(
            label()
                .text(key.to_string())
                .width(Size::flex(1.0))
                .font_size(text_size(12.))
                .color(colors::fg_secondary()),
        )
        .child(
            label()
                .text(value)
                .max_lines(1)
                .font_size(text_size(12.))
                .font_weight(FontWeight::MEDIUM)
                .color(colors::fg_primary()),
        )
        .into_element()
}

fn action_row(
    preset: TunePreset,
    can_edit: bool,
    has_backup: bool,
    on_apply: impl FnMut() + 'static,
    on_rollback: impl FnMut() + 'static,
) -> Element {
    let mut on_apply = on_apply;
    let mut on_rollback = on_rollback;

    rect()
        .horizontal()
        .width(Size::fill())
        .content(Content::Flex)
        .cross_align(Alignment::Center)
        .spacing(10.)
        .maybe_child(has_backup.then(|| {
            Button::new()
                .medium()
                .secondary()
                .enabled(can_edit)
                .maybe(can_edit, |el| el.on_press(move |_| on_rollback()))
                .child(Icon::new(IconType::RefreshCcw02).size(14.))
                .text("Restore Backup")
                .into_element()
        }))
        .child(rect().width(Size::flex(1.0)))
        .child(
            Button::new()
                .medium()
                .primary()
                .enabled(can_edit)
                .maybe(can_edit, |el| el.on_press(move |_| on_apply()))
                .child(Icon::new(IconType::CheckCircle).size(14.))
                .text(format!("Apply {}", preset.label())),
        )
        .into_element()
}
