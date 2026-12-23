use freya::prelude::*;
use freya::query::{MutationCapability, MutationStateData, UseMutation};

use crate::components::{Button, Icon, IconType, OverlayPopup, TextInput};
use crate::hooks::{AddOfflineAccountKeys, AddOfflineAccountMutation, use_add_offline_account};
use crate::i18n::t;
use crate::theme::{colors, rounded, text_size};
use crate::ui;

#[derive(Clone)]
pub struct OfflineAccountDialog {
    open: State<bool>,
    username: State<String>,
    closing: State<bool>,
    add: UseMutation<AddOfflineAccountMutation>,
}

impl OfflineAccountDialog {
    pub fn open(&self) {
        let mut open = self.open;
        let mut username = self.username;
        let mut closing = self.closing;
        closing.set(false);
        username.set(String::new());
        open.set(true);
    }

    pub fn popup(&self) -> Option<Element> {
        if !*self.open.read() {
            return None;
        }

        let mut open = self.open;
        let username = self.username;
        let mut closing = self.closing;
        let add = self.add;

        let trimmed = username.read().trim().to_string();
        let can_submit = !trimmed.is_empty() && !*closing.read();
        let uuid_preview = (!trimmed.is_empty())
            .then(|| modula_auth::offline_uuid(&trimmed).to_string());
        let error = mutation_err_text(&add);

        let submit = move || {
            let name = username.peek().trim().to_string();
            if name.is_empty() || *closing.peek() {
                return;
            }
            add.mutate(AddOfflineAccountKeys { username: name });
            closing.set(true);
        };
        let mut submit_enter = submit;
        let mut submit_btn = submit;

        Some(
            OverlayPopup::new()
                .on_close(move |()| open.set(false))
                .child(
                    rect()
                        .width(Size::window_percent(100.))
                        .height(Size::window_percent(100.))
                        .center()
                        .on_press(move |_| open.set(false))
                        .child(
                            rect()
                                .vertical()
                                .width(Size::px(390.))
                                .max_width(Size::window_percent(90.))
                                .spacing(16.)
                                .padding(Gaps::new_all(20.))
                                .corner_radius(rounded(16.))
                                .background(ui::glass_surface())
                                .border(ui::border_all_color(1., ui::glass_border_color()))
                                .on_press(|e: Event<PressEventData>| e.stop_propagation())
                                .child(
                                    label()
                                        .text(t("modula.settings.accounts.offline.title"))
                                        .font_size(text_size(18.))
                                        .font_weight(FontWeight::SEMI_BOLD)
                                        .color(colors::fg_primary()),
                                )
                                .child(
                                    rect()
                                        .vertical()
                                        .width(Size::fill())
                                        .spacing(6.)
                                        .child(field_label(t(
                                            "modula.settings.accounts.offline.username",
                                        )))
                                        .child(
                                            TextInput::new(username)
                                                .auto_focus(true)
                                                .placeholder(t(
                                                    "modula.settings.accounts.offline.username_placeholder",
                                                ))
                                                .on_submit(move |_| submit_enter()),
                                        ),
                                )
                                .child(
                                    rect()
                                        .vertical()
                                        .width(Size::fill())
                                        .spacing(6.)
                                        .child(field_label("UUID"))
                                        .child(
                                            label()
                                                .text(uuid_preview.unwrap_or_else(|| "-".to_string()))
                                                .font_size(text_size(12.))
                                                .color(colors::fg_secondary()),
                                        ),
                                )
                                .maybe_child(error.map(|msg| {
                                    rect()
                                        .horizontal()
                                        .width(Size::fill())
                                        .content(Content::Flex)
                                        .cross_align(Alignment::Center)
                                        .spacing(6.)
                                        .child(
                                            Icon::new(IconType::AlertTriangle)
                                                .size(13.)
                                                .color(colors::danger()),
                                        )
                                        .child(
                                            label()
                                                .text(msg)
                                                .width(Size::flex(1.0))
                                                .font_size(text_size(12.))
                                                .color(colors::danger()),
                                        )
                                        .into_element()
                                }))
                                .child(
                                    rect()
                                        .horizontal()
                                        .width(Size::fill())
                                        .main_align(Alignment::End)
                                        .spacing(8.)
                                        .child(
                                            Button::new()
                                                .ghost()
                                                .on_press(move |_| open.set(false))
                                                .text(t("modula.common.cancel")),
                                        )
                                        .child(
                                            Button::new()
                                                .primary()
                                                .enabled(can_submit)
                                                .on_press(move |_| submit_btn())
                                                .child(Icon::new(IconType::Plus).size(16.))
                                                .text(t("modula.settings.accounts.offline.confirm")),
                                        ),
                                ),
                        ),
                )
                .into_element(),
        )
    }
}

pub fn use_offline_account_dialog() -> OfflineAccountDialog {
    let mut open = use_state(|| false);
    let mut username = use_state(String::new);
    let mut closing = use_state(|| false);
    let add = use_add_offline_account();

    use_side_effect(move || {
        if !*closing.read() {
            return;
        }
        match &*add.read().state() {
            MutationStateData::Settled { res: Ok(_), .. } => {
                closing.set(false);
                open.set(false);
                username.set(String::new());
            }
            MutationStateData::Settled { res: Err(_), .. } => {
                closing.set(false);
            }
            _ => {}
        }
    });

    OfflineAccountDialog {
        open,
        username,
        closing,
        add,
    }
}

fn field_label(text: &str) -> Element {
    label()
        .text(text.to_string())
        .font_size(text_size(11.))
        .font_weight(FontWeight::MEDIUM)
        .color(colors::fg_secondary())
        .into_element()
}

fn mutation_err_text<M>(mutation: &UseMutation<M>) -> Option<String>
where
    M: MutationCapability,
    M::Err: std::fmt::Display,
{
    match &*mutation.read().state() {
        MutationStateData::Settled { res: Err(err), .. } => Some(err.to_string()),
        MutationStateData::Loading {
            res: Some(Err(err)),
        } => Some(err.to_string()),
        _ => None,
    }
}
