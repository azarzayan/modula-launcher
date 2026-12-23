use freya::prelude::*;
use modula_tune::{HardwareProbe, TunePreset, compute_plan};
use modula_common::domain::GameLoader;

use crate::components::{Icon, IconType, Segment, SegmentedControl};
use crate::hooks::use_onboarding_selection;
use crate::i18n::t;
use crate::routes::Route;
use crate::theme::{self, colors, rounded, text_size};
use crate::ui::{self, border_all_color};
use crate::view::onboarding::{
    onboarding_nav, onboarding_page, onboarding_stage, step_heading,
};

#[derive(PartialEq)]
pub struct OnboardingSmartTune;

impl Component for OnboardingSmartTune {
    fn render(&self) -> impl IntoElement {
        let selection = use_onboarding_selection();
        let selected_preset = selection.smart_tune_preset;
        let hardware = use_hook(HardwareProbe::detect);

        let preset = *selected_preset.read();
        let plan = compute_plan(preset, &hardware, "1.21.4", GameLoader::Fabric, None);

        let picker = SegmentedControl::new(selected_preset)
            .equal_width(96.)
            .segments(TunePreset::ALL.into_iter().map(|p| {
                Segment::new(p).label(p.label()).tooltip(p.summary())
            }));

        let hardware_banner = rect()
            .horizontal()
            .width(Size::fill())
            .content(Content::Flex)
            .cross_align(Alignment::Center)
            .padding(Gaps::new_symmetric(12., 16.))
            .spacing(12.)
            .corner_radius(rounded(10.))
            .background(ui::glass_card())
            .border(border_all_color(1., ui::glass_border_color()))
            .child(
                Icon::new(IconType::Sliders04)
                    .size(18.)
                    .color(colors::brand()),
            )
            .child(
                rect()
                    .vertical()
                    .width(Size::flex(1.0))
                    .spacing(2.)
                    .child(
                        label()
                            .text(hardware.cpu_brand.clone())
                            .font_size(text_size(13.))
                            .font_weight(FontWeight::SEMI_BOLD)
                            .color(colors::fg_primary()),
                    )
                    .child(
                        label()
                            .text(format!(
                                "{} MiB RAM ({} MiB available) · {} cores / {} threads",
                                hardware.total_ram_mb,
                                hardware.available_ram_mb,
                                hardware.physical_cores,
                                hardware.logical_cores
                            ))
                            .font_size(text_size(11.))
                            .color(colors::fg_secondary()),
                    ),
            );

        let plan_card = rect()
            .vertical()
            .width(Size::fill())
            .padding(Gaps::new_symmetric(14., 16.))
            .spacing(10.)
            .corner_radius(rounded(12.))
            .background(ui::glass_card())
            .border(border_all_color(1., ui::glass_border_color()))
            .child(
                label()
                    .text(preset.summary())
                    .width(Size::fill())
                    .font_size(text_size(12.))
                    .color(colors::fg_secondary()),
            )
            .child(stat_row(
                "Target Heap Allocation",
                format!(
                    "{} MiB (preserves {} MiB for Windows/OS)",
                    plan.target_heap_mb, plan.reserved_os_mb
                ),
            ))
            .child(stat_row(
                "Garbage Collector",
                format!("{} (Java {}+ baseline)", plan.gc_strategy.label(), plan.effective_java_major),
            ))
            .child(
                rect()
                    .width(Size::fill())
                    .padding(Gaps::new_symmetric(8., 10.))
                    .corner_radius(rounded(8.))
                    .background(colors::page().with_a(180))
                    .border(border_all_color(1., ui::glass_border_color()))
                    .child(
                        label()
                            .text(plan.launch_args_string())
                            .width(Size::fill())
                            .font_family(theme::mono_font())
                            .font_size(text_size(11.))
                            .color(colors::fg_secondary()),
                    ),
            );

        let content = rect()
            .vertical()
            .width(Size::fill())
            .spacing(16.)
            .child(step_heading(
                t("modula.onboarding.smart_tune.title"),
                t("modula.onboarding.smart_tune.subtitle"),
            ))
            .child(hardware_banner)
            .child(picker)
            .child(plan_card)
            .into_element();

        onboarding_page(
            onboarding_stage(
                IconType::Sliders04,
                t("modula.onboarding.stage.smart_tune.title"),
                t("modula.onboarding.stage.smart_tune.subtitle"),
            ),
            content,
            onboarding_nav(
                Some(Route::OnboardingAccount {}),
                Route::OnboardingPreferences {},
                true,
            ),
        )
    }
}

fn stat_row(key: &str, value: String) -> Element {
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
                .font_size(text_size(12.))
                .font_weight(FontWeight::MEDIUM)
                .color(colors::brand()),
        )
        .into_element()
}
