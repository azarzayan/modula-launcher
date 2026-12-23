use freya::prelude::*;

use crate::components::{Icon, IconType, ScrollArea};
use crate::hooks::{
    Actions, has_migration_data, use_dispatch, use_migration, use_onboarding_selection,
    use_settings_snapshot,
};
use crate::i18n::{t, tf};
use crate::routes::Route;
use crate::theme::{colors, rounded, text_size};
use crate::translations;
use crate::ui::{self, border_all_color};
use crate::view::onboarding::{
    onboarding_nav, onboarding_page, onboarding_stage, step_heading,
};

const LIST_MAX_H: f32 = 360.;

#[derive(PartialEq)]
pub struct OnboardingLanguage;

impl Component for OnboardingLanguage {
    fn render(&self) -> impl IntoElement {
        let current = use_settings_snapshot().settings.language;
        let dispatch = use_dispatch();
        let language = use_onboarding_selection().language;
        let migration_query = use_migration();
        let back = if has_migration_data(&migration_query) {
            Route::OnboardingMigration {}
        } else {
            Route::OnboardingTerms {}
        };

        let rows: Vec<Element> = translations::choices()
            .into_iter()
            .map(|code| {
                let active = code == current;
                language_row(code, active, dispatch.clone(), language)
            })
            .collect();

        let content = rect()
            .vertical()
            .width(Size::fill())
            .spacing(16.)
            .child(step_heading(
                "Modula Launcher",
                t("modula.onboarding.welcome.subtitle"),
            ))
            .child(
                label()
                    .text(t("modula.onboarding.language.choose"))
                    .font_size(text_size(18.))
                    .font_weight(FontWeight::MEDIUM)
                    .color(colors::fg_primary()),
            )
            .child(
                ScrollArea::new()
                    .width(Size::fill())
                    .max_height(Size::px(LIST_MAX_H))
                    .show_scrollbar(true)
                    .spacing(4.)
                    .children(rows),
            )
            .into_element();

        onboarding_page(
            onboarding_stage(
                IconType::Globe01,
                t("modula.onboarding.stage.language.title"),
                t("modula.onboarding.stage.language.subtitle"),
            ),
            content,
            onboarding_nav(Some(back), Route::OnboardingAccount {}, true),
        )
    }
}

fn language_row(
    code: Option<String>,
    active: bool,
    dispatch: Actions,
    mut chosen: State<String>,
) -> Element {
    let (name, english) = translations::names(code.as_deref());
    let coverage = translations::coverage(code.as_deref());

    let (background, border_color) = if active {
        (colors::brand().with_a(32), colors::brand())
    } else {
        (ui::glass_card(), ui::glass_border_color())
    };

    rect()
        .horizontal()
        .width(Size::fill())
        .content(Content::Flex)
        .cross_align(Alignment::Center)
        .padding(Gaps::new_symmetric(12., 16.))
        .corner_radius(rounded(10.))
        .background(background)
        .border(border_all_color(if active { 1.5 } else { 1. }, border_color))
        .a11y_role(AccessibilityRole::Button)
        .cursor(CursorIcon::Pointer)
        .on_press({
            let name = name.clone();
            move |_| {
                let code = code.clone();
                dispatch.edit_settings(|settings| settings.language = code);
                chosen.set(name.clone());
            }
        })
        .child(
            rect()
                .horizontal()
                .width(Size::flex(1.0))
                .cross_align(Alignment::Center)
                .spacing(8.)
                .child(
                    label()
                        .text(name)
                        .font_size(text_size(14.5))
                        .font_weight(FontWeight::MEDIUM)
                        .color(colors::fg_primary()),
                )
                .maybe_child((!english.is_empty()).then(|| {
                    label()
                        .text(english)
                        .font_size(text_size(12.))
                        .color(colors::fg_secondary().with_a(180))
                        .into_element()
                })),
        )
        .maybe_child(coverage.map(|percentage| {
            label()
                .text(tf(
                    "modula.onboarding.language.localized",
                    &[&percentage],
                ))
                .font_size(text_size(12.))
                .font_weight(if active { FontWeight::MEDIUM } else { FontWeight::NORMAL })
                .color(if active {
                    colors::brand()
                } else {
                    colors::fg_secondary()
                })
                .into_element()
        }))
        .maybe_child(active.then(|| {
            rect()
                .margin(Gaps::new(0., 0., 0., 10.))
                .child(Icon::new(IconType::Check).size(15.).color(colors::brand()))
                .into_element()
        }))
        .into_element()
}
