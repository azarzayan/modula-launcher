use std::collections::BTreeSet;

use freya::prelude::*;
use freya::router::RouterContext;
use modula_common::patch::Patch;
use modula_core::clusters::Cluster;
use modula_core::game::{crashdata, diagnosis};
use modula_core::settings::ProfileUpdate;
use modula_events::{CrashRemedy, GameCrash};
use modula_tune::{
    DiagnosticCategory, DiagnosticSeverity, HardwareProbe, TunePlan, TunePreset,
    apply_options_with_snapshot, compute_plan, diagnose_log_text,
};

use crate::Route;
use crate::components::{Button, Dropdown, Icon, IconType, ScrollArea, TextInput};
use crate::hooks::{
    Actions, settled_or_loading, try_cluster_logs, try_log_content, use_cluster_logs,
    use_clusters, use_dispatch, use_game_snapshot, use_log_content,
};
use crate::i18n::{t, tf};
use crate::theme::{self, colors, rounded, text_size};
use crate::ui::{border_all_color, glass_border_color, glass_surface};
use crate::view::app::cluster::format_ram_gb;

const SAMPLE_OOM: &str = "[14:22:10] [Render thread/INFO]: Reloading ResourceManager: Default, fabric\n\
[14:22:19] [Render thread/ERROR]: Failed to handle packet net.minecraft.class_2668\n\
java.lang.OutOfMemoryError: Java heap space\n\
\tat java.base/java.util.Arrays.copyOf(Arrays.java:3512)\n\
\tat net.minecraft.class_761.method_22710(WorldRenderer.java:912)";

const SAMPLE_JAVA: &str = "Exception in thread \"main\" java.lang.UnsupportedClassVersionError: net/fabricmc/loader/impl/launch/knot/KnotClient has been compiled by a more recent version of the Java Runtime (class file version 65.0), this version of the Java Runtime only recognizes class file versions up to 61.0\n\
\tat java.base/java.lang.ClassLoader.defineClass1(Native Method)";

const SAMPLE_OPENGL: &str = "[18:04:01] [Render thread/INFO]: Backend library: LWJGL version 3.3.3+5\n\
[18:04:02] [Render thread/ERROR]: Couldn't set pixel format\n\
org.lwjgl.LWJGLException: Pixel format not accelerated\n\
[18:04:02] [Render thread/ERROR]: GLFW error 65542: WGL: The driver does not appear to support OpenGL";

const SAMPLE_MOD_CONFLICT: &str = "[19:15:33] [main/ERROR]: Minecraft has crashed!\n\
net.fabricmc.loader.impl.FormattedException: org.spongepowered.asm.mixin.transformer.throwables.MixinTransformerError: An unexpected critical error was encountered\n\
Caused by: org.spongepowered.asm.mixin.injection.throwables.InjectionError: Critical injection failure: Callback method onRenderOverlay in sodium-extra.mixins.json:gui.MixinInGameHud from mod sodium-extra failed injection check";

const SAMPLE_CLEAN: &str = "[14:20:01] [Render thread/INFO]: Sound engine started\n\
[14:20:03] [Render thread/INFO]: OpenGL: NVIDIA GeForce RTX 3050/PCIe/SSE2\n\
[14:20:05] [Render thread/INFO]: Created: 1024x512x4 minecraft:textures/atlas/blocks.png-atlas";

pub(crate) fn recommended_preset_for_category(cat: DiagnosticCategory) -> Option<TunePreset> {
    match cat {
        DiagnosticCategory::OutOfMemory => Some(TunePreset::Smp),
        DiagnosticCategory::GraphicsDriver | DiagnosticCategory::ServerOverload => {
            Some(TunePreset::Potato)
        }
        _ => None,
    }
}

pub(crate) fn recommended_crash_preset(crash: &GameCrash) -> Option<TunePreset> {
    if crash.remedy == Some(CrashRemedy::RaiseMemory) {
        return Some(TunePreset::Smp);
    }
    let joined = crash.excerpt.join("\n");
    diagnose_log_text(&joined)
        .into_iter()
        .find_map(|finding| recommended_preset_for_category(finding.category))
}

pub(crate) fn apply_cluster_smart_tune(
    cluster: Cluster,
    preset: TunePreset,
    dispatch: Actions,
    mut on_done: impl FnMut(Result<TunePlan, String>) + 'static,
) {
    let hardware = HardwareProbe::detect();
    let plan = compute_plan(
        preset,
        &hardware,
        &cluster.mc_version,
        cluster.mc_loader,
        None,
    );
    dispatch.update_cluster_profile(
        cluster.id,
        ProfileUpdate {
            mem_max: Patch::Set(plan.target_heap_mb),
            launch_args: Patch::Set(plan.launch_args_string()),
            ..Default::default()
        },
    );
    let game_dir = cluster.game_dir().ok();
    spawn(async move {
        let result = match game_dir {
            Some(dir) => apply_options_with_snapshot(&dir, &plan)
                .await
                .map(|_| plan)
                .map_err(|err| err.to_string()),
            None => Ok(plan),
        };
        on_done(result);
    });
}

fn localized_finding_copy(cat: DiagnosticCategory) -> (&'static str, &'static str, &'static str) {
    match cat {
        DiagnosticCategory::OutOfMemory => (
            t("modula.diagnostics.category.oom.title"),
            t("modula.diagnostics.category.oom.summary"),
            t("modula.diagnostics.category.oom.action"),
        ),
        DiagnosticCategory::JavaMismatch => (
            t("modula.diagnostics.category.java.title"),
            t("modula.diagnostics.category.java.summary"),
            t("modula.diagnostics.category.java.action"),
        ),
        DiagnosticCategory::GraphicsDriver => (
            t("modula.diagnostics.category.opengl.title"),
            t("modula.diagnostics.category.opengl.summary"),
            t("modula.diagnostics.category.opengl.action"),
        ),
        DiagnosticCategory::ModConflict => (
            t("modula.diagnostics.category.mod_conflict.title"),
            t("modula.diagnostics.category.mod_conflict.summary"),
            t("modula.diagnostics.category.mod_conflict.action"),
        ),
        DiagnosticCategory::NativeCrash => (
            t("modula.diagnostics.category.native.title"),
            t("modula.diagnostics.category.native.summary"),
            t("modula.diagnostics.category.native.action"),
        ),
        DiagnosticCategory::CorruptArchive => (
            t("modula.diagnostics.category.corrupt.title"),
            t("modula.diagnostics.category.corrupt.summary"),
            t("modula.diagnostics.category.corrupt.action"),
        ),
        DiagnosticCategory::ServerOverload => (
            t("modula.diagnostics.category.overload.title"),
            t("modula.diagnostics.category.overload.summary"),
            t("modula.diagnostics.category.overload.action"),
        ),
        DiagnosticCategory::Clean => (
            t("modula.diagnostics.category.clean.title"),
            t("modula.diagnostics.category.clean.summary"),
            t("modula.diagnostics.category.clean.action"),
        ),
    }
}

#[derive(PartialEq)]
pub struct DiagnosticsView;

impl Component for DiagnosticsView {
    fn render(&self) -> impl IntoElement {
        let clusters = settled_or_loading(&use_clusters()).unwrap_or_default();
        let game = use_game_snapshot();
        let dispatch = use_dispatch();
        let mut log_text = use_state(|| SAMPLE_CLEAN.to_string());
        let mut selected_cluster = use_state(|| clusters.first().map(|c| c.id));
        let mut active_source = use_state(|| t("modula.diagnostics.source.clean_baseline").to_string());
        let applying_fix = use_state(|| false);
        let applied_fix_note = use_state(|| None::<String>);

        let current_cluster_id = *selected_cluster.read();
        let current_cluster = current_cluster_id
            .and_then(|id| clusters.iter().find(|c| c.id == id).cloned());
        let cluster_running = current_cluster
            .as_ref()
            .is_some_and(|c| game.is_running(c.id));

        let cluster_options: Vec<String> = clusters.iter().map(|c| c.name.clone()).collect();
        let selected_label = current_cluster
            .as_ref()
            .map(|c| c.name.clone())
            .unwrap_or_else(|| t("modula.diagnostics.no_instances").to_string());

        let raw_doc = log_text.read().clone();
        let modula_findings = diagnose_log_text(&raw_doc);
        let core_findings = collect_core_diagnoses(&raw_doc);
        let crash_fixes = crashdata::fixes_for(&raw_doc);
        let mods_mentioned = collect_suspected_mods(&raw_doc);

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
                            .spacing(20.)
                            .child(header())
                            .child(
                                rect()
                                    .vertical()
                                    .width(Size::fill())
                                    .padding(Gaps::new_symmetric(16., 20.))
                                    .spacing(12.)
                                    .corner_radius(rounded(12.))
                                    .background(glass_surface())
                                    .border(border_all_color(1., glass_border_color()))
                                    .child(samples_bar(log_text, active_source))
                                    .maybe_child(current_cluster_id.map(|cluster_id| {
                                        ClusterLogLoader {
                                            cluster_id,
                                            cluster_options: cluster_options.clone(),
                                            selected_label: selected_label.clone(),
                                            on_pick_cluster: (move |idx: usize| {
                                                if let Some(c) = clusters.get(idx) {
                                                    selected_cluster.set(Some(c.id));
                                                }
                                            })
                                            .into(),
                                            on_load_text: (move |(name, doc): (String, String)| {
                                                active_source.set(name);
                                                log_text.set(doc);
                                            })
                                            .into(),
                                        }
                                        .into_element()
                                    }))
                                    .child(
                                        label()
                                            .text(tf(
                                                "modula.diagnostics.source_line",
                                                &[&active_source.read(), &raw_doc.lines().count()],
                                            ))
                                            .font_size(text_size(11.))
                                            .color(colors::fg_secondary()),
                                    )
                                    .child(
                                        TextInput::new(log_text)
                                            .multiline(true)
                                            .width(Size::fill())
                                            .height(Size::px(210.))
                                            .font_family(theme::mono_font())
                                            .font_size(text_size(12.))
                                            .placeholder(t("modula.diagnostics.input_placeholder")),
                                    ),
                            )
                            .maybe_child(applied_fix_note.read().clone().map(|note| {
                                rect()
                                    .horizontal()
                                    .width(Size::fill())
                                    .cross_align(Alignment::Center)
                                    .spacing(10.)
                                    .padding(Gaps::new_symmetric(10., 16.))
                                    .corner_radius(rounded(10.))
                                    .background(colors::success().with_a(28))
                                    .border(border_all_color(1., colors::success().with_a(110)))
                                    .child(Icon::new(IconType::CheckCircle).size(16.).color(colors::success()))
                                    .child(
                                        label()
                                            .text(note)
                                            .width(Size::flex(1.0))
                                            .font_size(text_size(12.5))
                                            .color(colors::fg_primary()),
                                    )
                                    .into_element()
                            }))
                            .child(findings_section(
                                &modula_findings,
                                &core_findings,
                                &crash_fixes,
                                &mods_mentioned,
                                current_cluster,
                                cluster_running,
                                dispatch,
                                applying_fix,
                                applied_fix_note,
                            )),
                    ),
            )
            .into_element()
    }
}

fn header() -> Element {
    rect()
        .vertical()
        .spacing(4.)
        .child(
            label()
                .text(t("modula.diagnostics.title"))
                .font_size(text_size(32.))
                .font_weight(FontWeight::BOLD)
                .color(colors::fg_primary()),
        )
        .child(
            label()
                .text(t("modula.diagnostics.subtitle"))
                .width(Size::fill())
                .font_size(text_size(13.))
                .color(colors::fg_secondary()),
        )
        .into_element()
}

fn samples_bar(mut log_text: State<String>, mut active_source: State<String>) -> Element {
    let sample_btn = |title: &'static str, payload: &'static str| {
        Button::new()
            .small()
            .secondary()
            .on_press(move |_| {
                active_source.set(tf("modula.diagnostics.sample_prefix", &[&title]));
                log_text.set(payload.to_string());
            })
            .text(title)
    };

    rect()
        .horizontal()
        .width(Size::fill())
        .content(Content::Flex)
        .cross_align(Alignment::Center)
        .spacing(8.)
        .child(
            label()
                .text(t("modula.diagnostics.test_signature"))
                .font_size(text_size(12.))
                .color(colors::fg_secondary()),
        )
        .child(sample_btn(t("modula.diagnostics.sample.oom"), SAMPLE_OOM))
        .child(sample_btn(t("modula.diagnostics.sample.java"), SAMPLE_JAVA))
        .child(sample_btn(t("modula.diagnostics.sample.opengl"), SAMPLE_OPENGL))
        .child(sample_btn(t("modula.diagnostics.sample.mod_conflict"), SAMPLE_MOD_CONFLICT))
        .child(sample_btn(t("modula.diagnostics.sample.clean"), SAMPLE_CLEAN))
        .child(rect().width(Size::flex(1.0)))
        .child(
            Button::new()
                .small()
                .ghost()
                .on_press(move |_| {
                    active_source.set(t("modula.diagnostics.source.custom_input").to_string());
                    log_text.set(String::new());
                })
                .text(t("modula.diagnostics.clear")),
        )
        .into_element()
}

#[derive(PartialEq)]
struct ClusterLogLoader {
    cluster_id: i64,
    cluster_options: Vec<String>,
    selected_label: String,
    on_pick_cluster: EventHandler<usize>,
    on_load_text: EventHandler<(String, String)>,
}

impl Component for ClusterLogLoader {
    fn render(&self) -> impl IntoElement {
        let cluster_id = self.cluster_id;
        let logs_query = use_cluster_logs(cluster_id);
        let files = try_cluster_logs(&logs_query).unwrap_or_default();
        let target_file = files
            .iter()
            .find(|f| f.name.ends_with(".txt") || f.name.contains("crash"))
            .or_else(|| files.iter().find(|f| f.name == "latest.log"))
            .or_else(|| files.first())
            .cloned();

        let target_path = target_file
            .as_ref()
            .map(|f| f.path.clone())
            .unwrap_or_default();
        let content_query = use_log_content(target_path, None, None, Some(1200));
        let lines = try_log_content(&content_query);

        let on_pick_cluster = self.on_pick_cluster.clone();
        let on_load_text = self.on_load_text.clone();
        let can_load = target_file.is_some() && lines.as_ref().is_some_and(|l| !l.is_empty());
        let file_name = target_file
            .as_ref()
            .map(|f| f.name.clone())
            .unwrap_or_else(|| t("modula.diagnostics.no_logs").to_string());

        rect()
            .horizontal()
            .width(Size::fill())
            .content(Content::Flex)
            .cross_align(Alignment::Center)
            .spacing(10.)
            .child(
                label()
                    .text(t("modula.diagnostics.instance_log"))
                    .font_size(text_size(12.))
                    .color(colors::fg_secondary()),
            )
            .child(
                Dropdown::new(self.selected_label.clone(), self.cluster_options.clone())
                    .width(Size::px(210.))
                    .height(Size::px(30.))
                    .outlined()
                    .on_select(move |idx| on_pick_cluster.call(idx)),
            )
            .child(
                Button::new()
                    .small()
                    .primary()
                    .enabled(can_load)
                    .maybe(can_load, |el| {
                        let file_name = file_name.clone();
                        let lines = lines.clone();
                        el.on_press(move |_| {
                            if let Some(lines) = &lines {
                                let joined: String = lines
                                    .iter()
                                    .map(|l| l.text.as_str())
                                    .collect::<Vec<_>>()
                                    .join("\n");
                                on_load_text.call((
                                    tf("modula.diagnostics.file_prefix", &[&file_name]),
                                    joined,
                                ));
                            }
                        })
                    })
                    .child(Icon::new(IconType::File02).size(14.))
                    .text(tf("modula.diagnostics.load_file", &[&file_name])),
            )
            .child(rect().width(Size::flex(1.0)))
            .child(
                Button::new()
                    .small()
                    .ghost()
                    .on_press(move |_| {
                        let _ = RouterContext::get().push(Route::ClusterLogs { cluster_id });
                    })
                    .child(Icon::new(IconType::Terminal).size(14.))
                    .text(t("modula.diagnostics.full_log_viewer")),
            )
            .into_element()
    }
}

fn collect_core_diagnoses(doc: &str) -> Vec<diagnosis::CrashDiagnosis> {
    let mut results = Vec::new();
    let mut seen_titles = BTreeSet::new();
    for line in doc.lines().take(2000) {
        if let Some(diag) = diagnosis::diagnose(line) {
            let title = diag.title();
            if seen_titles.insert(title) {
                results.push(diag);
            }
        }
    }
    results
}

fn collect_suspected_mods(doc: &str) -> Vec<String> {
    let mut mods = BTreeSet::new();
    for line in doc.lines().take(2000) {
        if let Some(culprit) = diagnosis::mixin_culprit(line) {
            mods.insert(culprit);
        }
        if let Some(list) = diagnosis::suspected_mods(line) {
            mods.extend(list);
        }
    }
    mods.into_iter().collect()
}

#[allow(clippy::too_many_arguments)]
fn findings_section(
    modula_findings: &[modula_tune::DiagnosticFinding],
    core_findings: &[diagnosis::CrashDiagnosis],
    crash_fixes: &[modula_events::CrashFix],
    mods_mentioned: &[String],
    selected_cluster: Option<Cluster>,
    cluster_running: bool,
    dispatch: Actions,
    mut applying_fix: State<bool>,
    mut applied_fix_note: State<Option<String>>,
) -> Element {
    let mut stack = rect().vertical().width(Size::fill()).spacing(12.);
    let selected_cluster_id = selected_cluster.as_ref().map(|c| c.id);
    let busy = *applying_fix.read();

    for finding in modula_findings {
        let (accent, icon) = match finding.severity {
            DiagnosticSeverity::Healthy => (colors::success(), IconType::CheckCircle),
            DiagnosticSeverity::Warning => (colors::code_warn(), IconType::AlertTriangle),
            DiagnosticSeverity::Critical => (colors::danger(), IconType::AlertCircle),
        };
        let (title, summary, action_text) = localized_finding_copy(finding.category);
        let smart_preset = recommended_preset_for_category(finding.category);

        let mut card = rect()
            .vertical()
            .width(Size::fill())
            .padding(Gaps::new_symmetric(14., 18.))
            .spacing(8.)
            .corner_radius(rounded(10.))
            .background(glass_surface())
            .border(border_all_color(1., accent.with_a(110)))
            .child(
                rect()
                    .horizontal()
                    .width(Size::fill())
                    .content(Content::Flex)
                    .cross_align(Alignment::Center)
                    .spacing(8.)
                    .child(Icon::new(icon).size(16.).color(accent))
                    .child(
                        label()
                            .text(title)
                            .width(Size::flex(1.0))
                            .font_size(text_size(14.))
                            .font_weight(FontWeight::SEMI_BOLD)
                            .color(colors::fg_primary()),
                    ),
            )
            .child(
                label()
                    .text(summary)
                    .width(Size::fill())
                    .font_size(text_size(12.))
                    .color(colors::fg_secondary()),
            )
            .child(
                label()
                    .text(tf("modula.diagnostics.recommended_fix", &[&action_text]))
                    .width(Size::fill())
                    .font_size(text_size(12.))
                    .font_weight(FontWeight::MEDIUM)
                    .color(accent),
            );

        if let Some(evidence) = &finding.evidence_line {
            card = card.child(
                rect()
                    .width(Size::fill())
                    .padding(Gaps::new_symmetric(6., 10.))
                    .corner_radius(rounded(6.))
                    .background(colors::page())
                    .child(
                        label()
                            .text(evidence.clone())
                            .width(Size::fill())
                            .font_family(theme::mono_font())
                            .font_size(text_size(11.))
                            .color(colors::fg_secondary()),
                    ),
            );
        }

        if finding.severity != DiagnosticSeverity::Healthy {
            let can_auto_fix =
                !busy && !cluster_running && selected_cluster.is_some() && smart_preset.is_some();

            let fix_button = smart_preset.zip(selected_cluster.clone()).map(|(preset, target)| {
                let target_name = target.name.clone();
                let fix_dispatch = dispatch.clone();
                Button::new()
                    .small()
                    .primary()
                    .enabled(can_auto_fix)
                    .maybe(can_auto_fix, move |el| {
                        let target = target.clone();
                        let fix_dispatch = fix_dispatch.clone();
                        let target_name = target_name.clone();
                        el.on_press(move |_| {
                            applying_fix.set(true);
                            let toast_dispatch = fix_dispatch.clone();
                            let done_name = target_name.clone();
                            apply_cluster_smart_tune(target.clone(), preset, fix_dispatch.clone(), move |res| {
                                applying_fix.set(false);
                                match res {
                                    Ok(plan) => {
                                        let ram = format_ram_gb(plan.target_heap_mb);
                                        let note = tf(
                                            "modula.diagnostics.fixed_banner",
                                            &[&done_name, &preset.label(), &ram],
                                        );
                                        applied_fix_note.set(Some(note));
                                        toast_dispatch
                                            .notify(t("modula.diagnostics.fixed_toast.title"))
                                            .body(tf(
                                                "modula.diagnostics.fixed_toast.body",
                                                &[&done_name, &preset.label(), &ram],
                                            ))
                                            .info()
                                            .toast_only()
                                            .send();
                                    }
                                    Err(err) => {
                                        toast_dispatch
                                            .notify(t("modula.diagnostics.fix_failed.title"))
                                            .body(err)
                                            .error()
                                            .toast_only()
                                            .send();
                                    }
                                }
                            });
                        })
                    })
                    .child(Icon::new(IconType::Sliders04).size(14.))
                    .text(tf("modula.diagnostics.fix_with_smart_tune", &[&preset.label()]))
                    .into_element()
            });

            let nav_row = rect()
                .horizontal()
                .spacing(8.)
                .maybe_child(fix_button)
                .child(
                    Button::new()
                        .small()
                        .secondary()
                        .on_press(|_| {
                            let _ = RouterContext::get().push(Route::SmartTune {});
                        })
                        .child(Icon::new(IconType::Sliders04).size(14.))
                        .text(t("modula.diagnostics.open_smart_tune")),
                )
                .child(
                    Button::new()
                        .small()
                        .secondary()
                        .on_press(|_| {
                            let _ = RouterContext::get().push(Route::SettingsJava {});
                        })
                        .child(Icon::new(IconType::Settings02).size(14.))
                        .text(t("modula.diagnostics.java_settings")),
                )
                .maybe_child(selected_cluster_id.map(|id| {
                    Button::new()
                        .small()
                        .ghost()
                        .on_press(move |_| {
                            let _ =
                                RouterContext::get().push(Route::ClusterSettings { cluster_id: id });
                        })
                        .text(t("modula.diagnostics.instance_settings"))
                        .into_element()
                }));
            card = card.child(nav_row);
        }

        stack = stack.child(card);
    }

    if !mods_mentioned.is_empty() {
        stack = stack.child(
            rect()
                .vertical()
                .width(Size::fill())
                .padding(Gaps::new_symmetric(12., 18.))
                .spacing(6.)
                .corner_radius(rounded(10.))
                .background(colors::card())
                .border(border_all_color(1., colors::component_border()))
                .child(
                    label()
                        .text(t("modula.diagnostics.implicated_mods"))
                        .font_size(text_size(13.))
                        .font_weight(FontWeight::SEMI_BOLD)
                        .color(colors::fg_primary()),
                )
                .child(
                    label()
                        .text(mods_mentioned.join(", "))
                        .width(Size::fill())
                        .font_family(theme::mono_font())
                        .font_size(text_size(12.))
                        .color(colors::code_warn()),
                ),
        );
    }

    if !crash_fixes.is_empty() {
        let mut kb = rect()
            .vertical()
            .width(Size::fill())
            .padding(Gaps::new_symmetric(12., 18.))
            .spacing(6.)
            .corner_radius(rounded(10.))
            .background(colors::card())
            .border(border_all_color(1., colors::component_border()))
            .child(
                label()
                    .text(t("modula.diagnostics.known_issues"))
                    .font_size(text_size(13.))
                    .font_weight(FontWeight::SEMI_BOLD)
                    .color(colors::fg_primary()),
            );
        for fix in crash_fixes.iter().take(5) {
            kb = kb.child(
                label()
                    .text(format!("[{}] {}", fix.kind, fix.text))
                    .width(Size::fill())
                    .font_size(text_size(12.))
                    .color(colors::fg_secondary()),
            );
        }
        stack = stack.child(kb);
    }

    if !core_findings.is_empty() {
        let mut engine = rect()
            .vertical()
            .width(Size::fill())
            .padding(Gaps::new_symmetric(12., 18.))
            .spacing(6.)
            .corner_radius(rounded(10.))
            .background(colors::card())
            .border(border_all_color(1., colors::component_border()))
            .child(
                label()
                    .text(t("modula.diagnostics.crash_engine_matches"))
                    .font_size(text_size(13.))
                    .font_weight(FontWeight::SEMI_BOLD)
                    .color(colors::fg_primary()),
            );
        for diag in core_findings {
            engine = engine.child(
                label()
                    .text(format!("{} — {}", diag.title(), diag.body()))
                    .width(Size::fill())
                    .font_size(text_size(12.))
                    .color(colors::fg_secondary()),
            );
        }
        stack = stack.child(engine);
    }

    stack.into_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use modula_events::GameCrash;

    #[test]
    fn maps_diagnostic_categories_and_crashes_to_smart_tune_presets() {
        assert_eq!(
            recommended_preset_for_category(DiagnosticCategory::OutOfMemory),
            Some(TunePreset::Smp)
        );
        assert_eq!(
            recommended_preset_for_category(DiagnosticCategory::GraphicsDriver),
            Some(TunePreset::Potato)
        );
        assert_eq!(
            recommended_preset_for_category(DiagnosticCategory::JavaMismatch),
            None
        );

        let crash = GameCrash {
            cluster_id: 1,
            cluster_name: "Test".to_string(),
            title: "Out of Memory".to_string(),
            exit: "1".to_string(),
            played_secs: 10,
            cause: None,
            suspects: Vec::new(),
            remedy: Some(CrashRemedy::RaiseMemory),
            fixes: Vec::new(),
            excerpt: Vec::new(),
            game_dir: None,
            mod_issues: Vec::new(),
        };
        assert_eq!(recommended_crash_preset(&crash), Some(TunePreset::Smp));
    }
}
