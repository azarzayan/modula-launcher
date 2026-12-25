use freya::prelude::*;
use modula_auth::{AccountKind, MinecraftAccount};

use crate::components::{
    Avatar, Button, Icon, IconType, LinkCardVariant, ModulaAccountLinkCard, use_microsoft_login,
};
use crate::hooks::{try_accounts, try_default_account, use_accounts, use_current_account};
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
        let accounts_query = use_accounts();
        let default_query = use_current_account();
        let msa = use_microsoft_login();

        let accounts = try_accounts(&accounts_query).unwrap_or_default();
        let default_account = try_default_account(&default_query);
        let active = default_account.or_else(|| accounts.first().cloned());
        let linked = accounts.iter().any(MinecraftAccount::is_modula);
        let has_microsoft = accounts.iter().any(MinecraftAccount::is_microsoft);
        let has_account = active.is_some();

        let mut body: Vec<Element> = Vec::new();
        if let Some(account) = &active {
            body.push(account_preview(account).into_element());
        }
        if !linked {
            // The Modula account is the main path; Microsoft sign-in stays available next to it.
            body.push(ModulaAccountLinkCard::new(LinkCardVariant::Onboarding).into_element());
        }
        if !has_account && !has_microsoft {
            let start = msa.clone();
            body.push(
                microsoft_option(msa.pending, msa.error.clone(), move |_| start.start())
                    .into_element(),
            );
        }

        let content = rect()
            .vertical()
            .width(Size::fill())
            .spacing(24.)
            .child(step_heading(
                t("modula.onboarding.account.title"),
                t("modula.onboarding.account.subtitle"),
            ))
            .children(body)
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
            .maybe_child(msa.popup())
    }
}

fn kind_label(kind: AccountKind) -> &'static str {
    match kind {
        AccountKind::Microsoft => "Microsoft",
        AccountKind::Offline => t("modula.settings.accounts.kind.offline"),
        AccountKind::Modula => t("modula.settings.accounts.kind.modula"),
    }
}

fn account_preview(account: &MinecraftAccount) -> impl IntoElement {
    let subtitle = if account.is_modula() {
        t("modula.onboarding.account.connected").to_string()
    } else {
        format!("{} · {}", kind_label(account.kind), account.id)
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
                                .text(subtitle)
                                .font_size(text_size(12.))
                                .color(colors::fg_secondary()),
                        ),
                ),
        )
        .into_element()
}

fn microsoft_option(
    pending: bool,
    error: Option<String>,
    on_sign_in: impl FnMut(Event<PressEventData>) + 'static,
) -> impl IntoElement {
    rect()
        .vertical()
        .width(Size::fill())
        .spacing(10.)
        .padding(Gaps::new_symmetric(14., 16.))
        .corner_radius(rounded(12.))
        .background(ui::glass_card())
        .border(ui::border_all_color(1., ui::glass_border_color()))
        .child(
            label()
                .text(t("modula.onboarding.account.microsoft_title"))
                .font_size(text_size(14.))
                .font_weight(FontWeight::SEMI_BOLD)
                .color(colors::fg_primary()),
        )
        .child(
            label()
                .text(t("modula.onboarding.account.microsoft_body"))
                .font_size(text_size(12.))
                .color(colors::fg_secondary()),
        )
        .child(
            Button::new()
                .secondary()
                .large()
                .enabled(!pending)
                .on_press(on_sign_in)
                .child(Icon::new(IconType::Globe01).size(15.))
                .text(if pending {
                    t("modula.onboarding.account.signing_in")
                } else {
                    t("modula.onboarding.account.microsoft_action")
                }),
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
