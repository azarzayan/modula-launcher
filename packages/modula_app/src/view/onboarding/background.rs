use freya::prelude::*;

use crate::components::IconType;
use crate::hooks::{use_dispatch, use_settings_snapshot};
use crate::i18n::t;
use crate::routes::Route;
use crate::theme::{colors, text_size};
use crate::view::app::settings::appearance_picker::{background_picker, section};
use crate::view::onboarding::{
    onboarding_dense, onboarding_nav, onboarding_page, onboarding_stage, step_heading,
};

#[derive(PartialEq)]
pub struct OnboardingBackground;

impl Component for OnboardingBackground {
    fn render(&self) -> impl IntoElement {
        let settings = use_settings_snapshot().settings;
        let dispatch = use_dispatch();
        let dense = onboarding_dense();

        let content = rect()
            .vertical()
            .width(Size::fill())
            .spacing(if dense { 12. } else { 18. })
            .child(if dense {
                label()
                    .text(t("modula.onboarding.background.title"))
                    .font_size(text_size(24.))
                    .font_weight(FontWeight::BOLD)
                    .color(colors::fg_primary())
                    .into_element()
            } else {
                step_heading(
                    t("modula.onboarding.background.title"),
                    t("modula.onboarding.background.subtitle"),
                )
                .into_element()
            })
            .child(section(
                t("modula.settings.appearance.background.title"),
                background_picker(
                    settings.launcher_background,
                    settings.launcher_background_moving,
                    &dispatch,
                ),
            ))
            .into_element();

        onboarding_page(
            onboarding_stage(
                IconType::LayersThree01,
                t("modula.onboarding.stage.background.title"),
                t("modula.onboarding.stage.background.subtitle"),
            ),
            content,
            onboarding_nav(
                Some(Route::OnboardingPreferences {}),
                Route::OnboardingSummary {},
                true,
            ),
        )
    }
}
