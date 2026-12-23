use freya::prelude::*;
use freya::router::RouterContext;
use modula_events::LaunchStage;

use crate::Route;
use crate::components::{AssetImage, Icon, IconType, keycap, use_quick_action};
use crate::hooks::{use_dispatch, use_game_snapshot, use_notifications_snapshot};
use crate::i18n::t;
use crate::theme::{self, colors, rounded, text_size};
use crate::ui;

#[derive(PartialEq)]
pub struct Navbar;

impl Component for Navbar {
    fn render(&self) -> impl IntoElement {
        let dispatch = use_dispatch();
        let quick_action = use_quick_action();
        let unread = use_notifications_snapshot().unread_count();
        let game = use_game_snapshot();

        let running = game
            .stages
            .iter()
            .filter(|(_, stage)| **stage == LaunchStage::Running)
            .map(|(id, _)| *id)
            .collect::<Vec<_>>();
        let running_count = running.len();
        let first_running = running.first().copied();

        let open_notifications = move |_| {
            dispatch.toggle_notification_center();
        };

        let open_quick_action = move |_| {
            if let Some(mut open) = quick_action {
                open.set(true);
            }
        };

        let status_label = if running_count > 0 {
            format!("{running_count} Running")
        } else {
            "Ready · Local".to_string()
        };

        rect()
            .width(Size::fill())
            .height(Size::px(theme::APP_TOPBAR_HEIGHT_PX))
            .horizontal()
            .content(Content::Flex)
            .cross_align(Alignment::Center)
            .padding(Gaps::new_symmetric(0., 14.))
            .spacing(8.)
            .layer(Layer::OverlayLevel(4))
            .child(
                rect()
                    .window_drag()
                    .horizontal()
                    .cross_align(Alignment::Center)
                    .spacing(8.)
                    .padding(Gaps::new(0., 8., 0., 2.))
                    .child(AssetImage::new("modula-logo.png", 18.))
                    .child(
                        label()
                            .text("MODULA")
                            .font_size(text_size(11.))
                            .font_weight(FontWeight::BOLD)
                            .color(colors::fg_secondary()),
                    ),
            )
            .child(
                rect()
                    .window_drag()
                    .width(Size::flex(1.))
                    .height(Size::fill()),
            )
            .child(
                TopPill::new()
                    .child(
                        rect()
                            .width(Size::px(7.))
                            .height(Size::px(7.))
                            .corner_radius(rounded(4.))
                            .background(if running_count > 0 {
                                colors::brand()
                            } else {
                                colors::success()
                            }),
                    )
                    .child(pill_text(status_label))
                    .on_press(move |_| {
                        if let Some(cluster_id) = first_running {
                            let _ = RouterContext::get().push(Route::ClusterOverview { cluster_id });
                        } else {
                            let _ = RouterContext::get().push(Route::Diagnostics {});
                        }
                    }),
            )
            .child(
                TopPill::new()
                    .child(Icon::new(IconType::SearchMd).size(13.).color(colors::fg_secondary()))
                    .child(pill_text("Quick Action"))
                    .child(keycap("Ctrl+K"))
                    .on_press(open_quick_action),
            )
            .child(
                super::navbar_button(None)
                    .width(Size::px(30.))
                    .height(Size::px(28.))
                    .tooltip(t("modula.components.navbar.notifications"))
                    .child(notification_badge(unread))
                    .on_press(open_notifications),
            )
            .child(
                TopPill::new()
                    .child(Icon::new(IconType::HelpCircle).size(13.).color(colors::fg_secondary()))
                    .child(pill_text("Help"))
                    .on_press(move |_| {
                        let _ = RouterContext::get().push(Route::Diagnostics {});
                    }),
            )
            .child(
                TopPill::new()
                    .child(
                        Icon::new(IconType::Announcement01)
                            .size(13.)
                            .color(colors::fg_secondary()),
                    )
                    .child(pill_text("Updates"))
                    .on_press(move |_| {
                        let _ = RouterContext::get().push(Route::SettingsChangelog {});
                    }),
            )
            .child(super::window_controls_with(None, super::close_launcher))
    }
}

fn pill_text(text: impl Into<String>) -> Element {
    label()
        .text(text.into())
        .font_size(text_size(11.5))
        .font_weight(FontWeight::MEDIUM)
        .color(colors::fg_primary())
        .into_element()
}

#[derive(PartialEq)]
struct TopPill {
    children: Vec<Element>,
    on_press: Option<EventHandler<()>>,
}

impl TopPill {
    fn new() -> Self {
        Self {
            children: Vec::new(),
            on_press: None,
        }
    }

    fn child(mut self, el: impl IntoElement) -> Self {
        self.children.push(el.into_element());
        self
    }

    fn on_press(mut self, handler: impl FnMut(()) + 'static) -> Self {
        self.on_press = Some(EventHandler::new(handler));
        self
    }
}

impl Component for TopPill {
    fn render(&self) -> impl IntoElement {
        let mut hovering = use_state(|| false);
        let on_press = self.on_press.clone();

        rect()
            .horizontal()
            .height(Size::px(26.))
            .cross_align(Alignment::Center)
            .padding(Gaps::new_symmetric(0., 10.))
            .spacing(6.)
            .corner_radius(rounded(13.))
            .background(if *hovering.read() {
                colors::ghost_overlay_hover()
            } else {
                ui::glass_pill()
            })
            .border(ui::border_all_color(
                1.,
                if *hovering.read() {
                    colors::brand().with_a(120)
                } else {
                    ui::glass_border_color()
                },
            ))
            .cursor(CursorIcon::Pointer)
            .on_pointer_over(move |_| hovering.set(true))
            .on_pointer_out(move |_| hovering.set(false))
            .on_press(move |_| {
                if let Some(h) = &on_press {
                    h.call(());
                }
            })
            .children(self.children.clone())
    }
}

fn notification_badge(unread: usize) -> impl IntoElement {
    rect()
        .width(Size::px(18.))
        .height(Size::px(18.))
        .center()
        .child(Icon::new(IconType::CheckCircle).size(15.))
        .maybe_child((unread > 0).then(|| {
            rect()
                .position(Position::new_absolute().top(-3.).right(-3.))
                .width(Size::px(13.))
                .height(Size::px(13.))
                .corner_radius(rounded(7.))
                .background(colors::danger())
                .center()
                .child(
                    label()
                        .text(if unread > 9 {
                            "9+".to_string()
                        } else {
                            unread.to_string()
                        })
                        .font_size(text_size(8.5))
                        .font_weight(FontWeight::SEMI_BOLD)
                        .color(Color::WHITE),
                )
                .into_element()
        }))
}
