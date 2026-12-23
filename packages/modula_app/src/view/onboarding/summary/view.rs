use freya::prelude::*;
use freya::router::RouterContext;

use crate::components::{ART_PREVIEW_EDGE, Button, DynamicArt, Icon, IconType, ScrollArea};
use crate::hooks::ClusterBundles;
use crate::i18n::{t, tf};
use crate::routes::Route;
use crate::theme::{colors, rounded, text_size};
use crate::ui::{self, border_all_color};
use crate::view::onboarding::{onboarding_page, onboarding_stage, step_heading};

pub(super) struct SummaryView<'a> {
    pub items: &'a [ClusterBundles],
    pub smart_tune_preset: &'static str,
    pub smart_tune_heap_mb: u32,
    pub smart_tune_gc: &'static str,
    pub language: &'a str,
    pub theme: String,
    pub background: String,
    pub reduce_motion: bool,
    pub parallax: bool,
    pub account_name: String,
    pub migration: Option<(String, String, String)>,
    pub ready: bool,
    /// A run is in flight both buttons stay down until it settles
    pub finishing: bool,
    pub failure: Option<String>,
}

pub(super) fn summary_view(
    view: SummaryView<'_>,
    on_finish: impl FnMut(Event<PressEventData>) + 'static,
    on_continue: impl FnMut(Event<PressEventData>) + 'static,
) -> impl IntoElement {
    let SummaryView {
        items,
        smart_tune_preset,
        smart_tune_heap_mb,
        smart_tune_gc,
        language,
        theme,
        background,
        reduce_motion,
        parallax,
        account_name,
        migration,
        ready,
        finishing,
        failure,
    } = view;

    let migration_section: Element = match migration {
        Some((source, folder, target)) => {
            let mut rows = vec![
                summary_line(t("modula.onboarding.summary.migration.from"), &source),
                summary_line(t("modula.onboarding.summary.migration.files"), &folder),
            ];
            if !target.is_empty() {
                rows.push(summary_line(
                    t("modula.onboarding.summary.migration.destination"),
                    &target,
                ));
            }
            summary_section(
                t("modula.onboarding.summary.migration.title"),
                None,
                rows,
            )
            .into_element()
        }
        None => rect().into_element(),
    };

    let failed = failure.is_some();

    let content = rect()
        .vertical()
        .width(Size::fill())
        .spacing(16.)
        .child(step_heading(
            t("modula.onboarding.summary.title"),
            t("modula.onboarding.summary.subtitle"),
        ))
        .child(
            ScrollArea::new()
                .width(Size::fill())
                .max_height(Size::px(360.))
                .show_scrollbar(true)
                .spacing(16.)
                .child(summary_section(
                    t("modula.onboarding.summary.general.title"),
                    None,
                    vec![
                        summary_line(t("modula.onboarding.summary.general.language"), language),
                        summary_line(
                            t("modula.onboarding.summary.general.account"),
                            &account_name,
                        ),
                    ],
                ))
                .child(migration_section)
                .child(summary_section(
                    t("modula.onboarding.summary.accessibility.title"),
                    None,
                    vec![
                        summary_line(
                            t("modula.onboarding.summary.accessibility.theme"),
                            &theme,
                        ),
                        summary_line(
                            t("modula.onboarding.summary.accessibility.background"),
                            &background,
                        ),
                        summary_line(
                            t("modula.onboarding.summary.accessibility.animations"),
                            if reduce_motion {
                                t("modula.common.off")
                            } else {
                                t("modula.common.on")
                            },
                        ),
                        summary_line(
                            t("modula.onboarding.summary.accessibility.parallax"),
                            if parallax {
                                t("modula.common.on")
                            } else {
                                t("modula.common.off")
                            },
                        ),
                    ],
                ))
                .child(summary_section(
                    "SmartTune Default Profile",
                    Some("Applied as your global JVM memory & collector baseline."),
                    vec![
                        summary_line("Preset", smart_tune_preset),
                        summary_line("Target Heap", &format!("{smart_tune_heap_mb} MiB")),
                        summary_line("Collector Strategy", smart_tune_gc),
                    ],
                )),
        )
        .maybe_child(failure.map(|reason| failure_notice(&reason)));

    let nav = rect()
        .horizontal()
        .width(Size::fill())
        .main_align(Alignment::End)
        .cross_align(Alignment::Center)
        .spacing(10.)
        .padding(Gaps::new_symmetric(14., 24.))
        .child(if failed {
            Button::new()
                .secondary()
                .width(Size::auto())
                .min_width(Size::px(168.))
                .enabled(ready && !finishing)
                .on_press(on_continue)
                .text(t("modula.onboarding.summary.continue_anyway"))
                .into_element()
        } else {
            Button::new()
                .secondary()
                .width(Size::auto())
                .min_width(Size::px(116.))
                .enabled(!finishing)
                .on_press(move |_| {
                    let _ = RouterContext::get().replace(Route::OnboardingBackground {});
                })
                .text(t("modula.common.back"))
                .into_element()
        })
        .child(
            Button::new()
                .primary()
                .width(Size::auto())
                .min_width(Size::px(150.))
                .enabled(ready && !finishing)
                .on_press(on_finish)
                .text(if failed {
                    t("modula.common.try_again")
                } else {
                    t("modula.onboarding.summary.finish")
                })
                .child(Icon::new(IconType::Check).size(16.)),
        );

    rect()
        .vertical()
        .width(Size::fill())
        .height(Size::fill())
        .content(Content::Flex)
        .child(
            rect()
                .width(Size::fill())
                .height(Size::flex(1.0))
                .child(onboarding_page(
                    onboarding_stage(
                        IconType::CheckCircle,
                        t("modula.onboarding.stage.summary.title"),
                        t("modula.onboarding.stage.summary.subtitle"),
                    ),
                    content,
                    nav,
                )),
        )
        .child(prefetch_art(items))
}

fn failure_notice(reason: &str) -> Element {
    rect()
        .vertical()
        .width(Size::fill())
        .spacing(4.)
        .padding(Gaps::new_all(14.))
        .corner_radius(rounded(12.))
        .background(colors::danger().with_a(26))
        .border(border_all_color(1., colors::danger().with_a(128)))
        .child(
            label()
                .text(t("modula.onboarding.summary.failure.title"))
                .font_size(text_size(14.))
                .font_weight(FontWeight::SEMI_BOLD)
                .color(colors::fg_primary()),
        )
        .child(
            label()
                .text(tf(
                    "modula.onboarding.summary.failure.description",
                    &[&reason.trim_end_matches('.')],
                ))
                .font_size(text_size(11.))
                .color(colors::fg_secondary()),
        )
        .into_element()
}

fn prefetch_art(items: &[ClusterBundles]) -> impl IntoElement {
    rect()
        .horizontal()
        .width(Size::fill())
        .height(Size::px(1.))
        .overflow(Overflow::Clip)
        .opacity(0.)
        .interactive(false)
        .children(items.iter().map(|cb| {
            rect()
                .width(Size::px(1.))
                .height(Size::px(1.))
                .child(DynamicArt::for_cluster(&cb.cluster).max_edge(ART_PREVIEW_EDGE))
                .into_element()
        }))
        .into_element()
}

fn summary_section(title: &str, note: Option<&str>, rows: Vec<Element>) -> impl IntoElement {
    rect()
        .vertical()
        .width(Size::fill())
        .spacing(8.)
        .child(
            label()
                .text(title.to_string())
                .font_size(text_size(13.))
                .font_weight(FontWeight::SEMI_BOLD)
                .color(colors::fg_secondary()),
        )
        .maybe_child(note.map(|text| {
            label()
                .text(text.to_string())
                .font_size(text_size(11.))
                .color(colors::fg_secondary())
                .into_element()
        }))
        .child(
            rect()
                .vertical()
                .width(Size::fill())
                .spacing(2.)
                .corner_radius(rounded(12.))
                .background(ui::glass_card())
                .border(border_all_color(1., ui::glass_border_color()))
                .padding(Gaps::new_symmetric(6., 4.))
                .children(rows),
        )
        .into_element()
}

fn summary_line(label_text: &str, value: &str) -> Element {
    rect()
        .horizontal()
        .width(Size::fill())
        .content(Content::Flex)
        .cross_align(Alignment::Center)
        .padding(Gaps::new_symmetric(10., 12.))
        .child(
            rect().width(Size::flex(1.0)).child(
                label()
                    .text(label_text.to_string())
                    .font_size(text_size(14.))
                    .color(colors::fg_primary()),
            ),
        )
        .child(
            label()
                .text(value.to_string())
                .font_size(text_size(14.))
                .font_weight(FontWeight::MEDIUM)
                .color(colors::fg_primary()),
        )
        .into_element()
}
