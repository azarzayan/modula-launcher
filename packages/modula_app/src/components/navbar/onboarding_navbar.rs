use freya::prelude::*;
use freya::router::use_route;

use crate::Route;
use crate::components::{AssetImage, window_controls};
use crate::hooks::{
    has_migration_data, use_migration, use_onboarding_selection, use_settings_snapshot,
};
use crate::theme::{self, colors, rounded, text_size};
use crate::ui;
use crate::view::onboarding::{onboarding_step_index, onboarding_total};

#[derive(PartialEq)]
pub struct OnboardingNavbar;

impl Component for OnboardingNavbar {
    fn render(&self) -> impl IntoElement {
        let route = use_route::<Route>();
        let migration_query = use_migration();
        let selection = use_onboarding_selection();
        let onboarded = use_settings_snapshot().settings.seen_onboarding;
        let show_step_pill = !matches!(route, Route::OnboardingWelcome {})
            && !(onboarded && matches!(route, Route::OnboardingTerms {}));

        let step_idx = onboarding_step_index(
            &route,
            has_migration_data(&migration_query),
            *selection.picks_location.read(),
        );
        let total = onboarding_total(
            has_migration_data(&migration_query),
            *selection.picks_location.read(),
        );
        let display_step = step_idx.max(1);
        let display_total = total.saturating_sub(1).max(1);

        rect()
            .width(Size::fill())
            .height(Size::px(theme::NAVBAR_HEIGHT_PX))
            .child(
                rect()
                    .window_drag()
                    .width(Size::window_percent(100.))
                    .height(Size::px(theme::NAVBAR_HEIGHT_PX))
                    .position(Position::new_absolute().top(0.).left(0.).right(0.)),
            )
            .child(
                rect()
                    .horizontal()
                    .width(Size::fill())
                    .height(Size::fill())
                    .content(Content::Flex)
                    .cross_align(Alignment::Center)
                    .padding(Gaps::new_symmetric(0., 24.))
                    .child(logo())
                    .child(
                        rect()
                            .width(Size::flex(1.0))
                            .height(Size::fill())
                            .center()
                            .interactive(false)
                            .maybe_child(show_step_pill.then(|| {
                                step_pill(&route.title(), display_step, display_total)
                            })),
                    )
                    .child(window_controls()),
            )
    }
}

fn logo() -> impl IntoElement {
    rect()
        .horizontal()
        .cross_align(Alignment::Center)
        .spacing(12.)
        .child(AssetImage::new("modula-logo.png", 32.))
        .child(theme::wordmark(170., 36., colors::fg_primary()))
}

fn step_pill(step_name: &str, step: usize, total: usize) -> Element {
    let clamped = step.min(total);
    rect()
        .horizontal()
        .cross_align(Alignment::Center)
        .spacing(10.)
        .padding(Gaps::new_symmetric(6., 14.))
        .corner_radius(rounded(999.))
        .background(ui::glass_pill())
        .border(ui::border_all_color(1., ui::glass_border_color()))
        .child(
            rect()
                .horizontal()
                .cross_align(Alignment::Center)
                .spacing(5.)
                .children((1..=total).map(|idx| {
                    let active = idx == clamped;
                    let completed = idx < clamped;
                    rect()
                        .key(idx)
                        .width(Size::px(if active { 18. } else { 6. }))
                        .height(Size::px(6.))
                        .corner_radius(rounded(999.))
                        .background(if active {
                            colors::brand()
                        } else if completed {
                            colors::brand().with_a(120)
                        } else {
                            colors::fg_secondary().with_a(65)
                        })
                        .into_element()
                })),
        )
        .child(
            label()
                .text(format!("{step_name} · {clamped}/{total}"))
                .font_size(text_size(12.))
                .font_weight(FontWeight::MEDIUM)
                .color(colors::fg_secondary()),
        )
        .into_element()
}
