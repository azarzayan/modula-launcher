mod account;
mod background;
mod bundle_picker;
mod bundles;
mod language;
mod location;
mod migration;
mod preferences;
mod selection;
mod smart_tune;
mod summary;
mod terms;
#[cfg(test)]
pub(crate) mod test_support;
mod welcome;

pub(crate) use selection::{
    UNCREATED_CLUSTER, bundle_plan, bundle_taken, default_selection,
    is_default_bundle, is_default_file, pkg_key, set_archive_selected,
};

pub use account::OnboardingAccount;
pub use background::OnboardingBackground;
pub use bundle_picker::OnboardingBundlePicker;
pub use bundles::OnboardingBundles;
pub use language::OnboardingLanguage;
pub use location::OnboardingLocation;
pub use migration::OnboardingMigration;
pub(crate) use migration::matching_new_cluster_id;
pub use preferences::OnboardingPreferences;
pub use smart_tune::OnboardingSmartTune;
pub use summary::OnboardingSummary;
pub use terms::OnboardingTerms;
pub use welcome::OnboardingWelcome;

use std::sync::atomic::{AtomicUsize, Ordering};

use freya::animation::*;
use freya::prelude::*;
use freya::router::{RouterContext, use_route};

use crate::Route;
use crate::components::{Button, Icon, IconType};
use crate::hooks::{has_migration_data, use_migration, use_onboarding_selection};
use crate::i18n::t;
use crate::theme::{colors, rounded, text_size};
use crate::ui::{self, border_all_color, entrance_motion_layer};

pub fn onboarding_total(has_migration: bool, picks_location: bool) -> usize {
    8 + usize::from(has_migration) + usize::from(picks_location)
}

pub fn onboarding_step_index(route: &Route, has_migration: bool, picks_location: bool) -> usize {
    let location = usize::from(picks_location);
    let shift = location + usize::from(has_migration);

    match route {
        Route::OnboardingWelcome {} => 0,
        Route::OnboardingLocation {} => 1,
        Route::OnboardingTerms {} => 1 + location,
        Route::OnboardingMigration {} => 2 + location,
        Route::OnboardingLanguage {} => 2 + shift,
        Route::OnboardingAccount {} => 3 + shift,
        Route::OnboardingSmartTune {} => 4 + shift,
        Route::OnboardingPreferences {} => 5 + shift,
        Route::OnboardingBackground {} => 6 + shift,
        Route::OnboardingSummary {} => 7 + shift,
        _ => 0,
    }
}

static LAST_STEP: AtomicUsize = AtomicUsize::new(0);

const SLIDE_DISTANCE: f32 = 44.;

pub(crate) fn onboarding_slide(content: impl IntoElement) -> impl IntoElement {
    let route = use_route::<Route>();
    let migration_query = use_migration();
    let selection = use_onboarding_selection();
    let step = onboarding_step_index(
        &route,
        has_migration_data(&migration_query),
        *selection.picks_location.read(),
    );
    let reduce_motion = selection.reduce_motion;

    let direction = use_hook(|| {
        let prev = LAST_STEP.swap(step, Ordering::Relaxed);
        if step >= prev { 1.0_f32 } else { -1.0 }
    });

    let anim = use_animation(|conf| {
        conf.on_creation(OnCreation::Run);
        AnimNum::new(0., 1.)
            .time(320)
            .ease(Ease::Out)
            .function(Function::Cubic)
    });

    let anim_finished = *anim.has_run_yet().read() && !*anim.is_running().read();
    let motion = !*reduce_motion.read();

    use_side_effect_with_deps(&anim_finished, move |&finished| {
        if finished {
            Platform::get().current_window().request_redraw();
        }
    });

    let p = if anim_finished {
        1.0
    } else {
        anim.get().value()
    };
    let slide_x = if motion {
        direction * (1. - p) * SLIDE_DISTANCE
    } else {
        0.
    };
    let opacity = if motion && !anim_finished { p } else { 1. };

    rect()
        .width(Size::fill())
        .height(Size::flex(1.0))
        .child(entrance_motion_layer(slide_x, 0., opacity, content))
        .into_element()
}

const COMPACT_PAGE_WIDTH: f32 = 1100.;
const SHORT_PAGE_HEIGHT: f32 = 720.;

/// Narrow windows drop the illustration column (see `onboarding_page`)
pub(crate) fn onboarding_compact() -> bool {
    Platform::get().current_window().root_size.read().width < COMPACT_PAGE_WIDTH
}

/// Narrow or short windows, where steps should tighten up to keep their choices on screen
pub(crate) fn onboarding_dense() -> bool {
    let size = *Platform::get().current_window().root_size.read();
    onboarding_needs_scroll(size.width, size.height)
}

fn onboarding_needs_scroll(width: f32, height: f32) -> bool {
    width < COMPACT_PAGE_WIDTH || height < SHORT_PAGE_HEIGHT
}

pub(crate) fn onboarding_page(
    stage: impl IntoElement,
    content: impl IntoElement,
    nav: impl IntoElement,
) -> impl IntoElement {
    onboarding_page_inner(stage, content, nav, false)
}

/// Page layout for steps that can outgrow the window at any size (the Appearance step with
/// its three style cards). Uses the fixed-height scroll card so the content scrolls under a
/// pinned footer instead of overflowing the window
pub(crate) fn onboarding_page_scroll(
    stage: impl IntoElement,
    content: impl IntoElement,
    nav: impl IntoElement,
) -> impl IntoElement {
    onboarding_page_inner(stage, content, nav, true)
}

fn onboarding_page_inner(
    stage: impl IntoElement,
    content: impl IntoElement,
    nav: impl IntoElement,
    always_scroll: bool,
) -> impl IntoElement {
    // Below this width the left Starfield showcase drops out so the frosted setup card
    // fills the width comfortably over the centered Starfield backdrop.
    let size = *Platform::get().current_window().root_size.read();
    let compact = size.width < COMPACT_PAGE_WIDTH;
    let scrollable = always_scroll || onboarding_needs_scroll(size.width, size.height);

    let glass_card = |inner: Element, fill_height: bool| -> Element {
        let mut card = rect()
            .vertical()
            .width(Size::fill())
            .max_width(Size::px(640.))
            .corner_radius(rounded(20.))
            .background(ui::glass_surface())
            .border(border_all_color(1., ui::glass_border_color()))
            .overflow(Overflow::Clip);

        if fill_height {
            card = card.height(Size::fill()).content(Content::Flex);
        }

        card.child(if scrollable || fill_height {
            ScrollView::new()
                .width(Size::fill())
                .height(Size::flex(1.0))
                .child(
                    rect()
                        .vertical()
                        .width(Size::fill())
                        .padding(Gaps::new(26., 28., 22., 28.))
                        .child(inner),
                )
                .into_element()
        } else {
            rect()
                .vertical()
                .width(Size::fill())
                .padding(Gaps::new(28., 30., 22., 30.))
                .child(inner)
                .into_element()
        })
        .child(
            rect()
                .width(Size::fill())
                .height(Size::px(1.))
                .background(ui::hairline_color()),
        )
        .child(
            rect()
                .width(Size::fill())
                .background(ui::glass_card())
                .child(nav),
        )
        .into_element()
    };

    let body = if compact {
        rect()
            .vertical()
            .width(Size::fill())
            .height(Size::fill())
            .center()
            .padding(Gaps::new(16., 28., 28., 28.))
            .child(glass_card(content.into_element(), scrollable))
            .into_element()
    } else {
        rect()
            .horizontal()
            .width(Size::fill())
            .height(Size::fill())
            .content(Content::Flex)
            .child(
                // Left zone leaves the orbiting Starfield vortex + centered "Modula" wordmark
                // unobstructed, anchoring a quiet frosted phase badge near the bottom rim.
                rect()
                    .vertical()
                    .width(Size::percent(44.0))
                    .height(Size::fill())
                    .content(Content::Flex)
                    .main_align(Alignment::End)
                    .cross_align(Alignment::Center)
                    .padding(Gaps::new(24., 32., 48., 32.))
                    .interactive(false)
                    .child(stage),
            )
            .child(
                rect()
                    .vertical()
                    .width(Size::flex(1.0))
                    .height(Size::fill())
                    .center()
                    .padding(Gaps::new(16., 48., 28., 12.))
                    .child(glass_card(content.into_element(), scrollable)),
            )
            .into_element()
    };

    rect()
        .vertical()
        .width(Size::fill())
        .height(Size::fill())
        .content(Content::Flex)
        .child(onboarding_slide(body))
        .into_element()
}

pub(crate) fn onboarding_stage(icon: IconType, title: &str, subtitle: &str) -> Element {
    rect()
        .horizontal()
        .cross_align(Alignment::Center)
        .spacing(12.)
        .padding(Gaps::new_symmetric(10., 16.))
        .corner_radius(rounded(14.))
        .background(ui::glass_pill())
        .border(border_all_color(1., ui::glass_border_color()))
        .child(
            rect()
                .width(Size::px(32.))
                .height(Size::px(32.))
                .center()
                .corner_radius(rounded(9.))
                .background(colors::brand().with_a(36))
                .border(border_all_color(1., colors::brand().with_a(96)))
                .child(Icon::new(icon).size(16.).color(colors::brand())),
        )
        .child(
            rect()
                .vertical()
                .spacing(2.)
                .child(
                    label()
                        .text(title.to_string())
                        .font_size(text_size(12.5))
                        .font_weight(FontWeight::SEMI_BOLD)
                        .color(colors::fg_primary()),
                )
                .child(
                    label()
                        .text(subtitle.to_string())
                        .font_size(text_size(11.))
                        .color(colors::fg_secondary()),
                ),
        )
        .into_element()
}

pub(crate) fn onboarding_nav(
    back: Option<Route>,
    next: Route,
    next_enabled: bool,
) -> impl IntoElement {
    onboarding_nav_action(back, t("modula.common.next"), next_enabled, move |()| {
        let _ = RouterContext::get().replace(next.clone());
    })
}

pub(crate) fn onboarding_nav_action(
    back: Option<Route>,
    next_label: &str,
    next_enabled: bool,
    on_next: impl FnMut(()) + 'static,
) -> impl IntoElement {
    let mut on_next = on_next;

    rect()
        .horizontal()
        .width(Size::fill())
        .main_align(Alignment::End)
        .cross_align(Alignment::Center)
        .spacing(10.)
        .padding(Gaps::new_symmetric(14., 24.))
        .maybe_child(back.map(|route| {
            Button::new()
                .secondary()
                .width(Size::auto())
                .min_width(Size::px(116.))
                .on_press(move |_| {
                    let _ = RouterContext::get().replace(route.clone());
                })
                .text(t("modula.common.back"))
                .into_element()
        }))
        .child(
            Button::new()
                .primary()
                .width(Size::auto())
                .min_width(Size::px(138.))
                .enabled(next_enabled)
                .on_press(move |_| on_next(()))
                .text(next_label.to_string())
                .child(Icon::new(IconType::ArrowRight).size(16.)),
        )
        .into_element()
}

pub(crate) fn choice_row(
    title: &str,
    subtitle: &str,
    active: bool,
    on_press: impl FnMut(()) + 'static,
) -> Element {
    choice_row_sized(
        title,
        subtitle,
        active,
        Size::auto(),
        colors::fg_primary(),
        on_press,
    )
}

pub(crate) fn choice_row_sized(
    title: &str,
    subtitle: &str,
    active: bool,
    height: Size,
    fg: Color,
    on_press: impl FnMut(()) + 'static,
) -> Element {
    let mut on_press = on_press;
    let (bg, border_color) = if active {
        (colors::brand().with_a(28), colors::brand())
    } else {
        (ui::glass_card(), ui::glass_border_color())
    };

    rect()
        .horizontal()
        .width(Size::fill())
        .height(height)
        .content(Content::Flex)
        .cross_align(Alignment::Center)
        .spacing(10.)
        .padding(Gaps::new_symmetric(10., 14.))
        .corner_radius(rounded(10.))
        .background(bg)
        .border(border_all_color(if active { 1.5 } else { 1. }, border_color))
        .a11y_role(AccessibilityRole::Button)
        .cursor(CursorIcon::Pointer)
        .on_press(move |_| on_press(()))
        .child(
            rect()
                .vertical()
                .width(Size::flex(1.0))
                .spacing(2.)
                .child(
                    label()
                        .text(title.to_string())
                        .font_size(text_size(13.))
                        .font_weight(FontWeight::MEDIUM)
                        .color(fg),
                )
                .maybe_child((!subtitle.is_empty()).then(|| {
                    label()
                        .text(subtitle.to_string())
                        .font_size(text_size(11.))
                        .color(fg)
                        .into_element()
                })),
        )
        .maybe_child(active.then(|| Icon::new(IconType::Check).size(15.).color(fg)))
        .into_element()
}

pub(crate) fn version_chip(
    text: &str,
    active: bool,
    on_press: impl FnMut(()) + 'static,
) -> Element {
    let mut on_press = on_press;
    let (bg, border, fg) = if active {
        (
            colors::brand().with_a(38),
            colors::brand(),
            colors::fg_primary(),
        )
    } else {
        (
            Color::TRANSPARENT,
            colors::component_border(),
            colors::fg_secondary(),
        )
    };

    rect()
        .horizontal()
        .height(Size::px(32.))
        .center()
        .padding(Gaps::new_symmetric(0., 14.))
        .corner_radius(rounded(999.))
        .background(bg)
        .border(border_all_color(1.5, border))
        .a11y_role(AccessibilityRole::Button)
        .cursor(CursorIcon::Pointer)
        .on_press(move |_| on_press(()))
        .child(
            label()
                .text(text.to_string())
                .font_size(text_size(13.))
                .font_weight(FontWeight::MEDIUM)
                .color(fg),
        )
        .into_element()
}

pub(crate) fn step_heading(title: &str, subtitle: &str) -> impl IntoElement {
    rect()
        .vertical()
        .width(Size::fill())
        .spacing(6.)
        .child(
            label()
                .text(title.to_string())
                .font_size(text_size(28.))
                .font_weight(FontWeight::BOLD)
                .color(colors::fg_primary()),
        )
        .child(
            label()
                .text(subtitle.to_string())
                .font_size(text_size(14.))
                .color(colors::fg_secondary()),
        )
        .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn onboarding_keeps_content_scrollable_in_wide_short_windows() {
        assert!(onboarding_needs_scroll(1240., 600.));
        assert!(onboarding_needs_scroll(820., 900.));
        assert!(!onboarding_needs_scroll(1240., 900.));
    }

    fn flow(has_migration: bool, picks_location: bool) -> Vec<Route> {
        let mut routes = vec![Route::OnboardingWelcome {}];

        if picks_location {
            routes.push(Route::OnboardingLocation {});
        }

        routes.push(Route::OnboardingTerms {});

        if has_migration {
            routes.push(Route::OnboardingMigration {});
        }

        routes.extend([
            Route::OnboardingLanguage {},
            Route::OnboardingAccount {},
            Route::OnboardingSmartTune {},
            Route::OnboardingPreferences {},
            Route::OnboardingBackground {},
            Route::OnboardingSummary {},
        ]);

        routes
    }

    #[test]
    fn every_run_numbers_its_steps_one_after_another() {
        for has_migration in [false, true] {
            for picks_location in [false, true] {
                let routes = flow(has_migration, picks_location);
                let total = onboarding_total(has_migration, picks_location);

                assert_eq!(
                    routes.len(),
                    total,
                    "the bar is drawn out of {total} but the run has {} steps \
                     (migration: {has_migration}, folder: {picks_location})",
                    routes.len()
                );

                for (position, route) in routes.iter().enumerate() {
                    assert_eq!(
                        onboarding_step_index(route, has_migration, picks_location),
                        position,
                        "{route:?} is numbered off its place in the run \
                         (migration: {has_migration}, folder: {picks_location})"
                    );
                }
            }
        }
    }
}
