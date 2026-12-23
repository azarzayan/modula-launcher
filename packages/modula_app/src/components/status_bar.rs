use std::collections::HashSet;

use freya::animation::{AnimNum, Ease, Function, OnCreation, use_animation};
use freya::prelude::*;
use freya::router::{RouterContext, use_route};
use modula_net::status::{self, ServiceStatus};

use crate::components::{Icon, IconType};
use crate::hooks::{
    try_default_account, use_current_account, use_dispatch, use_settings_snapshot,
};
use crate::i18n::{t, tf};
use crate::routes::Route;
use crate::theme::{colors, rounded, text_size};

const BAR_HEIGHT: f32 = 34.;
const AMBER: Color = Color::from_rgb(191, 122, 26);

/// `Layer::RelativeOverlay(n)` saturates at `n = 16` putting children on the same
/// (unordered) layer as the bar background
/// 14 leaves headroom above every popup
const BAR_LAYER: u8 = 14;

#[derive(Clone, Copy)]
struct Announcement {
    id: &'static str,
    message_key: &'static str,
    action_label_key: &'static str,
    route: fn() -> Route,
}

impl PartialEq for Announcement {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Eq for Announcement {}

impl std::hash::Hash for Announcement {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.id.hash(state);
    }
}

const MALAYALAM_ANNOUNCEMENT: Announcement = Announcement {
    id: "malayalam-2.0",
    message_key: "modula.components.status_bar.announcement.malayalam",
    action_label_key: "modula.components.status_bar.announcement.try_language",
    route: || Route::SettingsLanguage {},
};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Issue {
    NoInternet,
    SignedOut,
    McAuthDown,
    Announcement(&'static Announcement),
}

/// What the bar reacts to the network probe plus whether the active account
/// lost its sign-in or a Modula announcement should be shown
#[derive(Clone, PartialEq)]
struct Conditions {
    status: ServiceStatus,
    signed_out_as: Option<String>,
    show_malayalam_promo: bool,
}

impl Issue {
    fn is_active(self, c: &Conditions) -> bool {
        let s = &c.status;
        match self {
            Self::NoInternet => !s.online,
            Self::SignedOut => c.signed_out_as.is_some(),
            Self::McAuthDown => s.online && !s.mc_auth_up,
            Self::Announcement(a) => a.id == MALAYALAM_ANNOUNCEMENT.id && c.show_malayalam_promo,
        }
    }

    fn message(self, c: &Conditions) -> String {
        match self {
            Self::NoInternet => t("modula.components.status_bar.no_internet").to_string(),
            Self::SignedOut => match c.signed_out_as.as_deref() {
                Some(name) => tf("modula.components.status_bar.signed_out", &[&name]),
                None => t("modula.components.status_bar.signed_out_unknown").to_string(),
            },
            Self::McAuthDown => t("modula.components.status_bar.mc_auth_down").to_string(),
            Self::Announcement(a) => t(a.message_key).to_string(),
        }
    }

    fn icon(self) -> IconType {
        match self {
            Self::NoInternet | Self::Announcement(_) => IconType::Globe01,
            Self::SignedOut => IconType::Users01,
            Self::McAuthDown => IconType::AlertTriangle,
        }
    }

    fn background(self) -> Color {
        match self {
            Self::NoInternet | Self::SignedOut => colors::danger(),
            Self::McAuthDown => AMBER,
            Self::Announcement(_) => colors::brand(),
        }
    }

    fn closeable(self) -> bool {
        !matches!(self, Self::NoInternet)
    }

    /// Where pressing the action button takes the user, plus its label
    fn action(self) -> Option<(&'static str, Route)> {
        match self {
            Self::SignedOut => Some((
                t("modula.components.status_bar.sign_in"),
                Route::SettingsAccounts {},
            )),
            Self::Announcement(a) => Some((t(a.action_label_key), (a.route)())),
            Self::NoInternet | Self::McAuthDown => None,
        }
    }
}

fn route_allows_announcement(route: &Route) -> bool {
    !matches!(
        route,
        Route::Startup {}
            | Route::Relocating {}
            | Route::SettingsLanguage {}
            | Route::OnboardingWelcome {}
            | Route::OnboardingLocation {}
            | Route::OnboardingTerms {}
            | Route::OnboardingMigration {}
            | Route::OnboardingLanguage {}
            | Route::OnboardingAccount {}
            | Route::OnboardingSmartTune {}
            | Route::OnboardingPreferences {}
            | Route::OnboardingBackground {}
            | Route::OnboardingBundlePicker {}
            | Route::OnboardingBundles {}
            | Route::OnboardingSummary {}
    )
}

fn active_issues(c: &Conditions) -> Vec<Issue> {
    [
        Issue::NoInternet,
        Issue::SignedOut,
        Issue::McAuthDown,
        Issue::Announcement(&MALAYALAM_ANNOUNCEMENT),
    ]
    .into_iter()
    .filter(|i| i.is_active(c))
    .collect()
}

#[derive(PartialEq)]
pub struct StatusBar;

impl Component for StatusBar {
    fn render(&self) -> impl IntoElement {
        let mut status = use_state(status::current);
        let mut dismissed = use_state(HashSet::<Issue>::new);
        let current_account = use_current_account();
        let settings = use_settings_snapshot().settings;
        let route = use_route::<Route>();

        use_hook(move || {
            status::request_recheck();
            let mut rx = status::subscribe();
            spawn(async move {
                while rx.changed().await.is_ok() {
                    status.set(*rx.borrow());
                }
            });
        });

        let show_malayalam_promo = route_allows_announcement(&route)
            && settings.language.as_deref() != Some("ml_IN")
            && settings.dismissed_announcement.as_deref() != Some(MALAYALAM_ANNOUNCEMENT.id);

        let conditions = move || Conditions {
            status: *status.read(),
            signed_out_as: try_default_account(&current_account)
                .filter(|a| a.needs_sign_in())
                .map(|a| a.username),
            show_malayalam_promo,
        };

        // A dismissal lasts only while its issue does so the next sign-out
        // shows the bar again
        use_side_effect(move || {
            let c = conditions();
            let cur = dismissed.peek().clone();
            let next: HashSet<Issue> = cur.iter().copied().filter(|i| i.is_active(&c)).collect();
            if next != cur {
                dismissed.set(next);
            }
        });

        let c = conditions();
        let dset = dismissed.read();
        let visible = active_issues(&c).into_iter().find(|i| !dset.contains(i));

        match visible {
            Some(issue) => StatusBanner {
                issue,
                text: issue.message(&c),
                dismissed,
            }
            .into_element(),
            None => rect().into_element(),
        }
    }
}

#[derive(PartialEq)]
struct StatusBanner {
    issue: Issue,
    text: String,
    dismissed: State<HashSet<Issue>>,
}

impl Component for StatusBanner {
    fn render(&self) -> impl IntoElement {
        let issue = self.issue;
        let mut dismissed = self.dismissed;
        let dispatch = use_dispatch();

        let intro = use_animation(|conf| {
            conf.on_creation(OnCreation::Run);
            AnimNum::new(0., 1.)
                .time(260)
                .ease(Ease::Out)
                .function(Function::Cubic)
        });
        let p = intro.get().value();

        let mut close_hover = use_state(|| false);

        let close = issue.closeable().then(|| {
            rect()
                .center()
                .width(Size::px(22.))
                .height(Size::px(22.))
                .corner_radius(rounded(6.))
                .background(if *close_hover.read() {
                    Color::WHITE.with_a(46)
                } else {
                    Color::TRANSPARENT
                })
                .cursor(CursorIcon::Pointer)
                .on_pointer_enter(move |_| close_hover.set(true))
                .on_pointer_leave(move |_| close_hover.set(false))
                .on_press(move |_| {
                    dismissed.write().insert(issue);
                    if let Issue::Announcement(announcement) = issue {
                        dispatch.edit_settings(|settings| {
                            settings.dismissed_announcement = Some(announcement.id.to_string());
                        });
                    }
                })
                .child(Icon::new(IconType::XClose).size(14.).color(Color::WHITE))
                .into_element()
        });

        // Flex spacers centre the message absolute positioning pinned the close button
        // to the top of the content box inside the bar's padding
        let leading = rect().width(Size::flex(1.0)).height(Size::fill());

        let mut action_hover = use_state(|| false);

        let action = issue.action().map(|(action_label, route)| {
            rect()
                .center()
                .height(Size::px(22.))
                .padding(Gaps::new_symmetric(0., 8.))
                .corner_radius(rounded(6.))
                .background(if *action_hover.read() {
                    Color::WHITE.with_a(46)
                } else {
                    Color::WHITE.with_a(26)
                })
                .cursor(CursorIcon::Pointer)
                .on_pointer_enter(move |_| action_hover.set(true))
                .on_pointer_leave(move |_| action_hover.set(false))
                .on_press(move |_| {
                    let _ = RouterContext::get().push(route.clone());
                })
                .child(
                    label()
                        .text(action_label)
                        .font_size(text_size(12.))
                        .font_weight(FontWeight::SEMI_BOLD)
                        .color(Color::WHITE),
                )
                .into_element()
        });

        let message = rect()
            .horizontal()
            .height(Size::fill())
            .cross_align(Alignment::Center)
            .spacing(8.)
            .layer(Layer::OverlayLevel(u8::MAX - 20))
            .child(Icon::new(issue.icon()).size(15.).color(Color::WHITE))
            .child(
                label()
                    .text(self.text.clone())
                    .font_size(text_size(12.))
                    .font_weight(FontWeight::MEDIUM)
                    .max_lines(1)
                    .color(Color::WHITE),
            )
            .maybe_child(action);

        let trailing = rect()
            .width(Size::flex(1.0))
            .height(Size::fill())
            .horizontal()
            .main_align(Alignment::End)
            .cross_align(Alignment::Center)
            .layer(Layer::Relative(1))
            .maybe_child(close);

        rect()
            .width(Size::window_percent(100.))
            .height(Size::px(BAR_HEIGHT))
            .position(Position::new_global().bottom(0.).left(0.))
            .layer(Layer::OverlayLevel(BAR_LAYER))
            .background(issue.background())
            .opacity(p)
            .horizontal()
            .content(Content::Flex)
            .cross_align(Alignment::Center)
            .spacing(8.)
            .padding(Gaps::new_symmetric(0., 10.))
            .child(leading)
            .child(message)
            .child(trailing)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn announcements_show_on_app_routes_and_hide_on_onboarding_or_language_settings() {
        assert!(route_allows_announcement(&Route::Home {}));
        assert!(route_allows_announcement(&Route::Diagnostics {}));
        assert!(!route_allows_announcement(&Route::SettingsLanguage {}));
        assert!(!route_allows_announcement(&Route::OnboardingLanguage {}));
        assert!(!route_allows_announcement(&Route::Startup {}));
    }
}
