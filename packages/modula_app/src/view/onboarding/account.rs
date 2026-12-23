use freya::prelude::*;
use modula_auth::MinecraftAccount;

use crate::components::{
    Avatar, Button, Icon, IconType, use_microsoft_login, use_offline_account_dialog,
};
use crate::hooks::{try_default_account, use_current_account};
use crate::i18n::t;
use crate::routes::Route;
use crate::theme::{colors, rounded, text_size};
use crate::ui;
use crate::view::onboarding::{
    onboarding_nav_action, onboarding_page, onboarding_stage, step_heading,
};

#[derive(PartialEq)]
pub struct OnboardingAccount;

impl Component for OnboardingAccount {
    fn render(&self) -> impl IntoElement {
        let account_query = use_current_account();
        let msa = use_microsoft_login();
        let offline = use_offline_account_dialog();

        let account = try_default_account(&account_query);
        let has_account = account.is_some();

        let content = rect()
            .vertical()
            .width(Size::fill())
            .spacing(24.)
            .child(step_heading(
                t("modula.onboarding.account.title"),
                t("modula.onboarding.account.subtitle"),
            ))
            .child(match &account {
                Some(account) => account_preview(account).into_element(),
                None => {
                    let start = msa.clone();
                    let open_offline = offline.clone();
                    sign_in_card(
                        msa.pending,
                        msa.error.clone(),
                        move |_| start.start(),
                        move |_| open_offline.open(),
                    )
                    .into_element()
                }
            })
            .into_element();

        let page = onboarding_page(
            onboarding_stage(
                IconType::Users01,
                t("modula.onboarding.stage.account.title"),
                t("modula.onboarding.stage.account.subtitle"),
            ),
            content,
            onboarding_nav_action(
                Some(Route::OnboardingLanguage {}),
                if has_account {
                    t("modula.common.next")
                } else {
                    t("modula.onboarding.account.skip")
                },
                true,
                move |()| {
                    let _ = freya::router::RouterContext::get()
                        .replace(Route::OnboardingSmartTune {});
                },
            ),
        );

        rect()
            .width(Size::fill())
            .height(Size::fill())
            .child(page)
            .maybe_child(offline.popup())
            .maybe_child(msa.popup())
    }
}

fn account_preview(account: &MinecraftAccount) -> impl IntoElement {
    let kind_text = if account.is_offline() {
        t("modula.settings.accounts.kind.offline")
    } else {
        "Microsoft"
    };
    rect()
        .horizontal()
        .width(Size::fill())
        .padding(Gaps::new_symmetric(14., 16.))
        .corner_radius(rounded(12.))
        .background(ui::glass_card())
        .border(ui::border_all_color(1., ui::glass_border_color()))
        .spacing(14.)
        .cross_align(Alignment::Center)
        .child(
            rect()
                .horizontal()
                .spacing(12.)
                .cross_align(Alignment::Center)
                .child(
                    Avatar::new(account.id.to_string())
                        .width(Size::px(48.))
                        .height(Size::px(48.)),
                )
                .child(
                    rect()
                        .vertical()
                        .spacing(4.)
                        .child(
                            label()
                                .text(account.username.clone())
                                .font_size(text_size(16.))
                                .font_weight(FontWeight::SEMI_BOLD)
                                .color(colors::fg_primary()),
                        )
                        .child(
                            label()
                                .text(format!("{kind_text} · {}", account.id))
                                .font_size(text_size(12.))
                                .color(colors::fg_secondary()),
                        ),
                ),
        )
        .into_element()
}

fn sign_in_card(
    pending: bool,
    error: Option<String>,
    on_add_microsoft: impl FnMut(Event<PressEventData>) + 'static,
    on_add_offline: impl FnMut(Event<PressEventData>) + 'static,
) -> impl IntoElement {
    rect()
        .vertical()
        .spacing(12.)
        .cross_align(Alignment::Start)
        .child(
            rect()
                .horizontal()
                .width(Size::fill())
                .content(Content::wrap_spacing(10.))
                .spacing(10.)
                .child(
                    Button::new()
                        .primary()
                        .large()
                        .enabled(!pending)
                        .on_press(on_add_microsoft)
                        .child(Icon::new(IconType::Globe01).size(16.))
                        .text(if pending {
                            t("modula.onboarding.account.signing_in")
                        } else {
                            t("modula.onboarding.account.add")
                        }),
                )
                .child(
                    Button::new()
                        .secondary()
                        .large()
                        .enabled(!pending)
                        .on_press(on_add_offline)
                        .child(Icon::new(IconType::Plus).size(16.))
                        .text(t("modula.settings.accounts.add_offline")),
                ),
        )
        .maybe_child(error.map(|message| {
            rect()
                .horizontal()
                .cross_align(Alignment::Center)
                .spacing(6.)
                .child(
                    Icon::new(IconType::AlertTriangle)
                        .size(13.)
                        .color(colors::danger()),
                )
                .child(
                    label()
                        .text(message)
                        .font_size(text_size(12.))
                        .color(colors::danger()),
                )
                .into_element()
        }))
        .into_element()
}
