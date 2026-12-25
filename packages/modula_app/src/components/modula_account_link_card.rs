//! Connects the launcher to a Modula website account.
//!
//! Used by onboarding, Settings → Accounts and Settings → Skins whenever the launcher is
//! not linked yet. Pressing the connect button generates a code, opens the website (where
//! the user signs in with email or Discord, claims a Minecraft username and confirms the
//! code) and polls until the session comes back. The website's `{SCHEME}://link` callback
//! wakes the poll loop early so the account is adopted almost immediately.

use std::time::Duration;

use freya::prelude::*;
use freya::radio::{RadioStation, use_radio_station};

use crate::components::{Button, Icon, IconType};
use crate::i18n::{t, tf};
use crate::modula_link::{
    self, LINK_POLL_FIRST_MS, LINK_POLL_INTERVAL_MS, LINK_TTL_MS, SyncState,
};
use crate::platform;
use crate::state::{AppChannel, AppState};
use crate::theme::{colors, rounded, text_size};
use crate::ui::border_all_color;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkCardVariant {
    Onboarding,
    Settings,
}

#[derive(Clone, PartialEq)]
enum LinkStep {
    Idle,
    Waiting { code: String },
    Expired,
}

/// Every piece of card state in one `Copy` bundle so async tasks can own a snapshot of the
/// handles.
#[derive(Clone, Copy)]
struct CardStates {
    station: RadioStation<AppState, AppChannel>,
    /// Scope of the page hosting the card, so tasks outlive the pressed button but not the page.
    scope: ScopeId,
    step: State<LinkStep>,
    error: State<Option<String>>,
    attempt: State<u64>,
    copied: State<bool>,
}

fn use_card_states() -> CardStates {
    CardStates {
        scope: current_scope_id(),
        station: use_radio_station::<AppState, AppChannel>(),
        step: use_state(|| LinkStep::Idle),
        error: use_state(|| None),
        attempt: use_state(|| 0u64),
        copied: use_state(|| false),
    }
}

fn error_text(err: &modula_services::website_skin::WebsiteSkinError) -> String {
    use modula_services::website_skin::WebsiteSkinError;
    match err {
        WebsiteSkinError::NotLinked => t("modula.settings.skins.error.not_linked").to_string(),
        WebsiteSkinError::SessionExpired => {
            t("modula.settings.skins.error.session_expired").to_string()
        }
        WebsiteSkinError::CodeExpired => t("modula.settings.skins.error.code_expired").to_string(),
        WebsiteSkinError::Pending => t("modula.settings.skins.error.pending").to_string(),
        WebsiteSkinError::Network => t("modula.settings.skins.error.network").to_string(),
        WebsiteSkinError::Api(message) => {
            let message: &dyn std::fmt::Display = message;
            tf("modula.settings.skins.error.api", &[message])
        }
        WebsiteSkinError::Storage(message) => {
            let message: &dyn std::fmt::Display = message;
            tf("modula.settings.skins.error.storage", &[message])
        }
    }
}

fn start_link(st: CardStates, on_linked: Option<EventHandler<()>>) {
    let mut st = st;
    let code = modula_services::website_skin::generate_code();
    let attempt = *st.attempt.peek() + 1;
    st.attempt.set(attempt);
    st.step.set(LinkStep::Waiting { code: code.clone() });
    st.error.set(None);
    st.copied.set(false);
    platform::open_url(&modula_link::link_url(&code));

    spawn_in_scope(
        async move {
            let mut callbacks = modula_link::subscribe_callback();
            let deadline = modula_link::now_ms() + LINK_TTL_MS;
            let mut wait_ms = LINK_POLL_FIRST_MS;
            loop {
                modula_link::sleep_or_callback(&mut callbacks, Duration::from_millis(wait_ms))
                    .await;
                wait_ms = LINK_POLL_INTERVAL_MS;
                if *st.attempt.peek() != attempt {
                    return;
                }
                if modula_link::now_ms() >= deadline {
                    st.step.set(LinkStep::Expired);
                    return;
                }
                match modula_services::website_skin::link(&code).await {
                    Ok(session) => {
                        if *st.attempt.peek() != attempt {
                            // Cancelled or left the page while the code was being confirmed.
                            modula_services::website_skin::unlink().await;
                            return;
                        }
                        // Do not steal the active account from an existing Microsoft
                        // account: the Modula account becomes default only when there is
                        // none (or the old default was another Modula entry).
                        match modula_link::adopt_linked_session(&session, false).await {
                            Ok(SyncState::Linked(_)) => {
                                st.step.set(LinkStep::Idle);
                                st.error.set(None);
                                if let Some(handler) = &on_linked {
                                    handler.call(());
                                }
                                modula_link::refresh_after_link(st.station).await;
                            }
                            Ok(SyncState::NeedsUsername) => {
                                // The website only confirms after a username is claimed, so this
                                // is a half-linked state: drop it and ask for a fresh link.
                                modula_link::unlink(st.station).await;
                                st.step.set(LinkStep::Idle);
                                st.error
                                    .set(Some(t("modula.account_link.needs_username").to_string()));
                            }
                            Ok(SyncState::Unlinked) => {
                                st.step.set(LinkStep::Idle);
                                st.error
                                    .set(Some(t("modula.settings.skins.error.not_linked").to_string()));
                            }
                            Err(err) => {
                                // The session was stored by the exchange; do not keep a session
                                // that has no matching local account.
                                modula_services::website_skin::unlink().await;
                                st.step.set(LinkStep::Idle);
                                st.error.set(Some(error_text(&err)));
                            }
                        }
                        return;
                    }
                    // Not confirmed on the website yet, or a hiccup on the way there: keep polling.
                    Err(modula_services::website_skin::WebsiteSkinError::Pending)
                    | Err(modula_services::website_skin::WebsiteSkinError::Network) => {}
                    Err(modula_services::website_skin::WebsiteSkinError::CodeExpired) => {
                        st.step.set(LinkStep::Expired);
                        return;
                    }
                    Err(err) => {
                        st.step.set(LinkStep::Idle);
                        st.error.set(Some(error_text(&err)));
                        return;
                    }
                }
            }
        },
        st.scope,
    );
}

fn cancel_link(st: CardStates) {
    let mut st = st;
    let attempt = *st.attempt.peek() + 1;
    st.attempt.set(attempt);
    st.step.set(LinkStep::Idle);
    st.error.set(None);
    st.copied.set(false);
}

fn copy_code(st: CardStates, code: &str) {
    let mut st = st;
    match freya::text_edit::Clipboard::set(modula_services::website_skin::format_code(code)) {
        Ok(()) => {
            st.copied.set(true);
            st.error.set(None);
        }
        Err(err) => {
            tracing::warn!("clipboard copy failed: {err:?}");
            st.copied.set(false);
            st.error
                .set(Some(t("modula.settings.skins.link.copy_failed").to_string()));
        }
    }
}

/// "Connect your Modula account" card. Rendered only while the launcher is not linked;
/// on success it refreshes the account queries and republishes the active website skin, so
/// the parent re-renders into its linked view.
#[derive(PartialEq)]
pub struct ModulaAccountLinkCard {
    variant: LinkCardVariant,
    on_linked: Option<EventHandler<()>>,
}

impl ModulaAccountLinkCard {
    pub fn new(variant: LinkCardVariant) -> Self {
        Self {
            variant,
            on_linked: None,
        }
    }

    pub fn on_linked(mut self, handler: impl Into<EventHandler<()>>) -> Self {
        self.on_linked = Some(handler.into());
        self
    }
}

impl Component for ModulaAccountLinkCard {
    fn render(&self) -> impl IntoElement {
        let st = use_card_states();
        let variant = self.variant;
        let on_linked = self.on_linked.clone();
        let boot_handler = on_linked.clone();

        use_hook(move || {
            // Cold start from the website callback (the launcher was closed while the user
            // confirmed the code): start a fresh code so the already signed-in website can
            // complete the redirect again.
            if modula_link::take_boot_callback() {
                start_link(st, boot_handler);
            }
        });

        let step = (*st.step.read()).clone();
        let error = (*st.error.read()).clone();
        let copied = *st.copied.read();

        let mut children: Vec<Element> = Vec::new();
        if let Some(error) = error {
            children.push(message_line(IconType::AlertTriangle, error, colors::danger()));
        }
        match step {
            LinkStep::Idle => children.push(link_intro(st, variant, on_linked.clone())),
            LinkStep::Waiting { code } => {
                let formatted = modula_services::website_skin::format_code(&code);
                children.push(link_card(link_waiting(st, &code, &formatted, copied)));
            }
            LinkStep::Expired => children.push(link_expired(st, on_linked.clone())),
        }
        children.push(hint_line());

        rect()
            .vertical()
            .width(Size::fill())
            .spacing(10.)
            .children(children)
            .into_element()
    }
}

fn link_card(inner: impl IntoElement) -> Element {
    rect()
        .vertical()
        .width(Size::fill())
        .spacing(12.)
        .padding(Gaps::new_all(18.))
        .corner_radius(rounded(12.))
        .background(colors::page_elevated())
        .border(border_all_color(1., colors::component_border()))
        .child(inner)
        .into_element()
}

fn link_intro(st: CardStates, variant: LinkCardVariant, on_linked: Option<EventHandler<()>>) -> Element {
    let action = match variant {
        LinkCardVariant::Onboarding => t("modula.account_link.connect"),
        LinkCardVariant::Settings => t("modula.settings.skins.link.action"),
    };
    link_card(
        rect()
            .vertical()
            .width(Size::fill())
            .spacing(10.)
            .child(
                rect()
                    .width(Size::px(40.))
                    .height(Size::px(40.))
                    .center()
                    .corner_radius(rounded(10.))
                    .background(colors::brand().with_a(28))
                    .child(Icon::new(IconType::Link03).size(20.).color(colors::brand())),
            )
            .child(
                label()
                    .text(t("modula.settings.skins.account.unlinked_title"))
                    .font_size(text_size(18.))
                    .font_weight(FontWeight::SEMI_BOLD)
                    .color(colors::fg_primary()),
            )
            .child(
                label()
                    .text(t("modula.settings.skins.account.unlinked_body"))
                    .font_size(text_size(12.5))
                    .color(colors::fg_secondary()),
            )
            .child(
                rect()
                    .horizontal()
                    .width(Size::fill())
                    .padding(Gaps::new(6., 0., 0., 0.))
                    .child(
                        Button::new()
                            .primary()
                            .large()
                            .on_press(move |_| start_link(st, on_linked.clone()))
                            .child(Icon::new(IconType::Link03).size(15.))
                            .text(action),
                    ),
            ),
    )
}

fn link_waiting(st: CardStates, code: &str, formatted: &str, copied: bool) -> Element {
    let copy = code.to_string();
    let open = code.to_string();
    rect()
        .vertical()
        .width(Size::fill())
        .spacing(12.)
        .child(
            label()
                .text(t("modula.settings.skins.link.code_label"))
                .font_size(text_size(11.))
                .font_weight(FontWeight::MEDIUM)
                .color(colors::fg_secondary()),
        )
        .child(
            rect()
                .horizontal()
                .width(Size::fill())
                .content(Content::wrap_spacing(10.))
                .spacing(10.)
                .cross_align(Alignment::Center)
                .child(
                    rect()
                        .padding(Gaps::new_symmetric(8., 16.))
                        .corner_radius(rounded(10.))
                        .background(colors::component_bg())
                        .border(border_all_color(1., colors::component_border()))
                        .child(
                            label()
                                .text(formatted.to_string())
                                .font_size(text_size(30.))
                                .font_weight(FontWeight::SEMI_BOLD)
                                .color(colors::fg_primary()),
                        ),
                )
                .child(
                    Button::new()
                        .secondary()
                        .on_press(move |_| copy_code(st, &copy))
                        .child(
                            Icon::new(if copied {
                                IconType::Check
                            } else {
                                IconType::Copy01
                            })
                            .size(15.)
                            .color(if copied {
                                colors::brand()
                            } else {
                                colors::fg_secondary()
                            }),
                        )
                        .text(if copied {
                            t("modula.settings.skins.link.copied")
                        } else {
                            t("modula.settings.skins.link.copy")
                        }),
                ),
        )
        .child(
            rect()
                .vertical()
                .width(Size::fill())
                .spacing(8.)
                .child(step_line(
                    "1",
                    t("modula.settings.skins.link.step_open").to_string(),
                ))
                .child(step_line(
                    "2",
                    t("modula.settings.skins.link.step_confirm").to_string(),
                )),
        )
        .child(
            label()
                .text(t("modula.settings.skins.link.expires"))
                .font_size(text_size(11.))
                .color(colors::fg_secondary()),
        )
        .child(
            rect()
                .horizontal()
                .width(Size::fill())
                .content(Content::wrap_spacing(8.))
                .spacing(8.)
                .child(
                    Button::new()
                        .primary()
                        .on_press(move |_| platform::open_url(&modula_link::link_url(&open)))
                        .child(Icon::new(IconType::LinkExternal01).size(15.))
                        .text(t("modula.settings.skins.link.open_website")),
                )
                .child(
                    Button::new()
                        .secondary()
                        .on_press(move |_| cancel_link(st))
                        .text(t("modula.settings.skins.link.cancel")),
                ),
        )
        .into_element()
}

fn link_expired(st: CardStates, on_linked: Option<EventHandler<()>>) -> Element {
    link_card(
        rect()
            .vertical()
            .width(Size::fill())
            .spacing(10.)
            .child(
                rect()
                    .width(Size::px(40.))
                    .height(Size::px(40.))
                    .center()
                    .corner_radius(rounded(10.))
                    .background(colors::danger().with_a(28))
                    .child(
                        Icon::new(IconType::AlertTriangle)
                            .size(20.)
                            .color(colors::danger()),
                    ),
            )
            .child(
                label()
                    .text(t("modula.settings.skins.link.expired"))
                    .font_size(text_size(13.))
                    .color(colors::fg_primary()),
            )
            .child(
                rect()
                    .horizontal()
                    .width(Size::fill())
                    .padding(Gaps::new(6., 0., 0., 0.))
                    .child(
                        Button::new()
                            .primary()
                            .on_press(move |_| start_link(st, on_linked.clone()))
                            .child(Icon::new(IconType::RefreshCw01).size(15.))
                            .text(t("modula.settings.skins.link.new_code")),
                    ),
            ),
    )
}

fn step_line(number: &'static str, text: String) -> Element {
    rect()
        .horizontal()
        .width(Size::fill())
        .content(Content::Flex)
        .spacing(8.)
        .child(
            rect()
                .width(Size::px(18.))
                .height(Size::px(18.))
                .center()
                .corner_radius(rounded(999.))
                .background(colors::brand().with_a(30))
                .child(
                    label()
                        .text(number)
                        .font_size(text_size(10.))
                        .font_weight(FontWeight::SEMI_BOLD)
                        .color(colors::brand()),
                ),
        )
        .child(
            label()
                .text(text)
                .font_size(text_size(12.))
                .width(Size::flex(1.0))
                .color(colors::fg_primary()),
        )
        .into_element()
}

fn hint_line() -> Element {
    rect()
        .horizontal()
        .width(Size::fill())
        .content(Content::Flex)
        .spacing(8.)
        .padding(Gaps::new_symmetric(2., 4.))
        .child(
            Icon::new(IconType::InfoCircle)
                .size(13.)
                .color(colors::fg_secondary()),
        )
        .child(
            label()
                .text(t("modula.account_link.hint"))
                .font_size(text_size(11.5))
                .width(Size::flex(1.0))
                .color(colors::fg_secondary()),
        )
        .into_element()
}

fn message_line(icon: IconType, text: String, color: Color) -> Element {
    rect()
        .horizontal()
        .width(Size::fill())
        .content(Content::Flex)
        .cross_align(Alignment::Center)
        .spacing(8.)
        .padding(Gaps::new_symmetric(10., 12.))
        .corner_radius(rounded(10.))
        .background(color.with_a(24))
        .border(border_all_color(1., color.with_a(80)))
        .child(Icon::new(icon).size(14.).color(color))
        .child(
            label()
                .text(text)
                .font_size(text_size(12.))
                .width(Size::flex(1.0))
                .color(colors::fg_primary()),
        )
        .into_element()
}
