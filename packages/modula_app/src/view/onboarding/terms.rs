use freya::prelude::*;
use freya::router::RouterContext;

use crate::components::{
    Button, Icon, IconType, Markdown, MarkdownStyle, ScrollArea, Segment, SegmentedControl,
};
use crate::hooks::{
    has_migration_data, terms_document, use_dispatch, use_migration, use_onboarding_selection,
    use_settings_snapshot, use_terms,
};
use crate::i18n::t;
use crate::routes::Route;
use crate::theme::{colors, rounded};
use crate::ui::{self, border_all_color};
use crate::view::onboarding::{onboarding_page, onboarding_stage, step_heading};

#[derive(Clone, Copy, PartialEq)]
enum LegalTab {
    Terms,
    Privacy,
}

#[derive(PartialEq)]
pub struct OnboardingTerms;

impl Component for OnboardingTerms {
    fn render(&self) -> impl IntoElement {
        let settings = use_settings_snapshot().settings;
        let dispatch = use_dispatch();
        let query = use_terms();
        let migration_query = use_migration();

        let document = terms_document(&query);
        let tab = use_state(|| LegalTab::Terms);

        let returning = settings.seen_onboarding;
        let next = if returning {
            Route::Home {}
        } else if has_migration_data(&migration_query) {
            Route::OnboardingMigration {}
        } else {
            Route::OnboardingLanguage {}
        };
        let back = (!returning).then(|| {
            if *use_onboarding_selection().picks_location.read() {
                Route::OnboardingLocation {}
            } else {
                Route::OnboardingWelcome {}
            }
        });

        let terms_version = document.as_ref().map(|doc| doc.version).unwrap_or(1);
        let privacy_version = document
            .as_ref()
            .map(|doc| doc.privacy_version())
            .unwrap_or(1);

        let doc_terms = document
            .as_ref()
            .map(|d| d.terms.as_str())
            .unwrap_or("Modula Launcher is local-first open-source software licensed under GPL-3.0-only.");
        let doc_privacy = document
            .as_ref()
            .and_then(|d| d.privacy_body())
            .unwrap_or("All instance data and SmartTune presets stay locally in your Modula folder with zero tracking telemetry.");

        let active_md = match *tab.read() {
            LegalTab::Privacy => doc_privacy,
            LegalTab::Terms => doc_terms,
        };

        let content = rect()
            .vertical()
            .width(Size::fill())
            .spacing(16.)
            .child(step_heading(
                if returning {
                    t("modula.onboarding.terms.updated.title")
                } else {
                    t("modula.onboarding.terms.title")
                },
                if returning {
                    t("modula.onboarding.terms.updated.subtitle")
                } else {
                    t("modula.onboarding.terms.subtitle")
                },
            ))
            .child(tab_switcher(tab))
            .child(markdown_body(active_md))
            .into_element();

        let accept_dispatch = dispatch.clone();
        let accept_next = next.clone();
        let nav = terms_nav(back, move || {
            accept_dispatch.accept_tos(terms_version, privacy_version);
            let _ = RouterContext::get().replace(accept_next.clone());
        });

        onboarding_page(
            onboarding_stage(
                IconType::File02,
                t("modula.onboarding.stage.terms.title"),
                t("modula.onboarding.stage.terms.subtitle"),
            ),
            content,
            nav,
        )
    }
}

fn panel(child: impl IntoElement) -> impl IntoElement {
    rect()
        .vertical()
        .width(Size::fill())
        .height(Size::px(240.))
        .content(Content::Flex)
        .corner_radius(rounded(12.))
        .background(ui::glass_card())
        .border(border_all_color(1., ui::glass_border_color()))
        .child(child)
}

fn tab_switcher(tab: State<LegalTab>) -> Element {
    SegmentedControl::new(tab)
        .segment(Segment::new(LegalTab::Terms).label(t("modula.onboarding.terms.tab.terms")))
        .segment(Segment::new(LegalTab::Privacy).label(t("modula.onboarding.terms.tab.privacy")))
        .into_element()
}

fn markdown_body(markdown: &str) -> Element {
    panel(
        ScrollArea::new()
            .width(Size::fill())
            .height(Size::flex(1.0))
            .padding(Gaps::new_all(16.))
            .child(
                Markdown::new(markdown.to_string())
                    .width(Size::fill())
                    .style(MarkdownStyle {
                        color: colors::fg_primary(),
                        color_link: colors::brand(),
                        color_code: colors::fg_primary(),
                        background_code: colors::component_bg(),
                        background_blockquote: colors::component_bg(),
                        border_blockquote: colors::brand(),
                        background_divider: colors::component_border(),
                        headings: [20., 17., 15., 14., 13., 12.],
                        paragraph_size: 13.,
                        code_font_size: 12.,
                        ..MarkdownStyle::default()
                    }),
            ),
    )
    .into_element()
}

fn terms_nav(back: Option<Route>, on_accept: impl FnMut() + 'static) -> Element {
    let mut on_accept = on_accept;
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
                .min_width(Size::px(176.))
                .on_press(move |_| on_accept())
                .text(t("modula.onboarding.terms.accept"))
                .child(Icon::new(IconType::Check).size(16.)),
        )
        .into_element()
}
