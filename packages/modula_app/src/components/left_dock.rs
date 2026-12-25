use freya::prelude::*;
use freya::router::{RouterContext, use_route};
use modula_core::clusters::Cluster;

use crate::Route;
use crate::components::{
    Avatar, DynamicArt, Icon, IconType, ScrollArea, TooltipPlacement, use_tooltip_anchor,
};
use crate::hooks::{
    settled_or_loading, try_default_account, use_active_cluster_id, use_clusters,
    use_current_account, use_dispatch,
};
use crate::theme::{self, colors, rounded, text_size};
use crate::ui;
use crate::utils::{default_cluster, sort_clusters_for_home};

const DOCK_PADDING: Gaps = Gaps::new(10., 0., 10., 0.);
const PINNED_MAX: usize = 12;

#[derive(Clone, Copy)]
pub struct CreateInstanceModalState(pub State<bool>);

pub fn use_provide_create_instance_modal(open: State<bool>) {
    use_provide_root_context(move || CreateInstanceModalState(open));
}

pub fn use_create_instance_modal() -> Option<State<bool>> {
    try_consume_root_context::<CreateInstanceModalState>().map(|s| s.0)
}

#[derive(PartialEq)]
pub struct LeftDock;

impl Component for LeftDock {
    fn render(&self) -> impl IntoElement {
        let route = use_route::<Route>();
        let mut active_id = use_active_cluster_id();
        let clusters = settled_or_loading(&use_clusters()).unwrap_or_default();
        let current_account = use_current_account();
        let dispatch = use_dispatch();
        let create_modal = use_create_instance_modal();

        let account_uuid = try_default_account(&current_account)
            .map(|a| a.id.to_string())
            .unwrap_or_else(|| uuid::Uuid::nil().to_string());

        let router = RouterContext::get();
        let can_back = router.can_go_back();

        let on_settings = is_settings_route(&route);
        let on_discover = matches!(route, Route::Browser { .. } | Route::BrowserPackage { .. });
        let on_smart_tune = route == Route::SmartTune {};
        let on_diagnostics = route == Route::Diagnostics {};
        let route_cluster = cluster_id_from_route(&route);

        let mut pinned = sort_clusters_for_home(clusters.clone());
        let extra = if pinned.len() > PINNED_MAX {
            route_cluster
                .and_then(|rc| pinned.iter().skip(PINNED_MAX).position(|c| c.id == rc))
                .map(|idx| pinned.remove(PINNED_MAX + idx))
        } else {
            None
        };
        pinned.truncate(PINNED_MAX);
        if let Some(active_c) = extra {
            if !pinned.is_empty() {
                let last = pinned.len() - 1;
                pinned[last] = active_c;
            } else {
                pinned.push(active_c);
            }
        }

        let discover_target = match default_cluster(clusters, *active_id.read()) {
            Some(c) => Route::Browser {
                cluster_id: c.id,
                package_type: crate::view::app::browser::browsable_type("modpack", &c),
                pick_cluster: true,
            },
            None => Route::Clusters {},
        };

        let open_control = move |_| dispatch.toggle_control_center();

        let avatar_tip = use_tooltip_anchor(
            Some("Account & Quick Controls".into()),
            TooltipPlacement::Right,
        );

        rect()
            .height(Size::fill())
            .padding(Gaps::new(4., 0., 12., 12.))
            .child(
                rect()
                    .vertical()
                    .width(Size::px(theme::APP_DOCK_WIDTH_PX))
                    .height(Size::fill())
                    .content(Content::Flex)
                    .padding(DOCK_PADDING)
                    .cross_align(Alignment::Center)
                    .spacing(6.)
                    .corner_radius(rounded(16.))
                    .background(ui::glass_surface())
                    .border(ui::border_all_color(1., ui::glass_border_color()))
                    .child(
                        DockButton::new(IconType::ArrowLeft, "Back")
                            .disabled(!can_back)
                            .on_press(move |_| {
                                let r = RouterContext::get();
                                if r.can_go_back() {
                                    r.go_back();
                                }
                            }),
                    )
                    .child(
                        avatar_tip.attach(
                            rect()
                                .width(Size::px(38.))
                                .height(Size::px(38.))
                                .corner_radius(rounded(19.))
                                .border(ui::border_all_color(1., ui::glass_border_color()))
                                .overflow(Overflow::Clip)
                                .center()
                                .cursor(CursorIcon::Pointer)
                                .on_press(open_control)
                                .child(Avatar::new(account_uuid).size(36.).radius(18.)),
                        ),
                    )
                    .child(
                        DockButton::new(IconType::DotsGrid, "Discover Mods & Modpacks")
                            .active(on_discover)
                            .on_press(move |_| {
                                let _ = RouterContext::get().push(discover_target.clone());
                            }),
                    )
                    .child(dock_divider())
                    .child(
                        ScrollArea::new()
                            .width(Size::fill())
                            .height(Size::flex(1.))
                            .show_scrollbar(false)
                            .scrollbar_gutter(false)
                            .spacing(6.)
                            .children(pinned.into_iter().map(|cluster| {
                                let cid = cluster.id;
                                let selected = route_cluster == Some(cid);
                                rect()
                                    .key(cid as u64)
                                    .width(Size::fill())
                                    .horizontal()
                                    .main_align(Alignment::Center)
                                    .child(DockClusterTile {
                                        cluster,
                                        active: selected,
                                        on_press: EventHandler::new(move |_| {
                                            active_id.set(Some(cid));
                                            let _ = RouterContext::get()
                                                .push(Route::ClusterOverview { cluster_id: cid });
                                        }),
                                    })
                                    .into_element()
                            })),
                    )
                    .child(
                        DockButton::new(IconType::Plus, "Create New Profile")
                            .on_press(move |_| {
                                if let Some(mut modal) = create_modal {
                                    modal.set(true);
                                } else {
                                    let _ = RouterContext::get().push(Route::Clusters {});
                                }
                            }),
                    )
                    .child(dock_divider())
                    .child(
                        DockButton::new(IconType::Sliders04, "SmartTune")
                            .active(on_smart_tune)
                            .on_press(move |_| {
                                let _ = RouterContext::get().push(Route::SmartTune {});
                            }),
                    )
                    .child(
                        DockButton::new(IconType::Terminal, "Diagnostics")
                            .active(on_diagnostics)
                            .on_press(move |_| {
                                let _ = RouterContext::get().push(Route::Diagnostics {});
                            }),
                    )
                    .child(
                        DockButton::new(IconType::Settings02, "Global Settings")
                            .active(on_settings)
                            .on_press(move |_| {
                                let _ = RouterContext::get().push(Route::SettingsLauncher {});
                            }),
                    ),
            )
    }
}

fn dock_divider() -> Element {
    rect()
        .width(Size::px(28.))
        .height(Size::px(1.))
        .margin(Gaps::new_symmetric(2., 0.))
        .background(ui::hairline_color())
        .into_element()
}

#[derive(PartialEq)]
struct DockButton {
    icon: IconType,
    tooltip: &'static str,
    active: bool,
    disabled: bool,
    on_press: Option<EventHandler<()>>,
}

impl DockButton {
    fn new(icon: IconType, tooltip: &'static str) -> Self {
        Self {
            icon,
            tooltip,
            active: false,
            disabled: false,
            on_press: None,
        }
    }

    fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    fn on_press(mut self, handler: impl FnMut(()) + 'static) -> Self {
        self.on_press = Some(EventHandler::new(handler));
        self
    }
}

impl Component for DockButton {
    fn render(&self) -> impl IntoElement {
        let mut hovering = use_state(|| false);
        let active = self.active;
        let disabled = self.disabled;
        let on_press = self.on_press.clone();

        let bg = if active {
            colors::brand()
        } else if *hovering.read() && !disabled {
            colors::ghost_overlay_hover()
        } else {
            Color::TRANSPARENT
        };

        let fg = if active {
            colors::on_brand()
        } else if disabled {
            colors::fg_primary_disabled()
        } else if *hovering.read() {
            colors::fg_primary()
        } else {
            colors::fg_secondary()
        };

        let tip = use_tooltip_anchor(Some(self.tooltip.into()), TooltipPlacement::Right);

        tip.attach(
            rect()
                .width(Size::px(42.))
                .height(Size::px(42.))
                .corner_radius(rounded(11.))
                .background(bg)
                .maybe(active, |el| {
                    el.border(ui::border_all_color(1., colors::brand().with_a(180)))
                })
                .center()
                .opacity(if disabled { 0.45 } else { 1.0 })
                .cursor(if disabled {
                    CursorIcon::Default
                } else {
                    CursorIcon::Pointer
                })
                .on_pointer_over(move |_| hovering.set(true))
                .on_pointer_out(move |_| hovering.set(false))
                .on_press(move |_| {
                    if !disabled
                        && let Some(h) = &on_press
                    {
                        h.call(());
                    }
                })
                .child(Icon::new(self.icon).size(20.).color(fg)),
        )
    }
}

#[derive(PartialEq)]
struct DockClusterTile {
    cluster: Cluster,
    active: bool,
    on_press: EventHandler<()>,
}

impl Component for DockClusterTile {
    fn render(&self) -> impl IntoElement {
        let mut hovering = use_state(|| false);
        let active = self.active;
        let on_press = self.on_press.clone();
        let has_cover = self.cluster.cover_file().is_some();
        let initials = monogram(&self.cluster.name);

        let tip = use_tooltip_anchor(
            Some(
                format!(
                    "{} ({} {})",
                    self.cluster.name, self.cluster.mc_version, self.cluster.mc_loader
                )
                .into(),
            ),
            TooltipPlacement::Right,
        );

        let tile = rect()
            .width(Size::fill())
            .height(Size::fill())
            .child(DynamicArt::for_cluster(&self.cluster).max_edge(96))
            .maybe_child((!has_cover).then(|| {
                rect()
                    .position(Position::new_absolute().bottom(2.).right(2.))
                    .padding(Gaps::new_symmetric(1., 4.))
                    .corner_radius(rounded(4.))
                    .background(Color::from_argb(195, 8, 10, 14))
                    .child(
                        label()
                            .text(initials)
                            .font_size(text_size(9.))
                            .font_weight(FontWeight::BOLD)
                            .color(if active {
                                colors::brand()
                            } else {
                                Color::WHITE
                            }),
                    )
                    .into_element()
            }))
            .into_element();

        tip.attach(
            rect()
                .width(Size::px(42.))
                .height(Size::px(42.))
                .corner_radius(rounded(12.))
                .overflow(Overflow::Clip)
                .border(ui::border_all_color(
                    if active { 2. } else { 1. },
                    if active {
                        colors::brand()
                    } else if *hovering.read() {
                        colors::fg_secondary().with_a(140)
                    } else {
                        ui::glass_border_color()
                    },
                ))
                .cursor(CursorIcon::Pointer)
                .on_pointer_over(move |_| hovering.set(true))
                .on_pointer_out(move |_| hovering.set(false))
                .on_press(move |_| on_press.call(()))
                .child(tile),
        )
    }
}

fn monogram(name: &str) -> String {
    let mut chars = String::new();
    for word in name.split_whitespace() {
        if let Some(ch) = word.chars().find(|c| c.is_alphanumeric()) {
            chars.push(ch.to_ascii_uppercase());
        }
        if chars.len() >= 2 {
            break;
        }
    }
    if chars.is_empty() {
        chars.push('M');
    }
    chars
}

fn is_settings_route(route: &Route) -> bool {
    matches!(
        route,
        Route::SettingsAppearance {}
            | Route::SettingsThemeEditor { .. }
            | Route::SettingsMinecraft {}
            | Route::SettingsAccounts {}
            | Route::SettingsSkins {}
            | Route::SettingsLauncher {}
            | Route::SettingsJava {}
            | Route::SettingsStorage {}
            | Route::SettingsApis {}
            | Route::SettingsLanguage {}
            | Route::SettingsDeveloper {}
            | Route::SettingsChangelog {}
    )
}

fn cluster_id_from_route(route: &Route) -> Option<i64> {
    match route {
        Route::ClusterOverview { cluster_id }
        | Route::ClusterLogs { cluster_id }
        | Route::ClusterScreenshots { cluster_id }
        | Route::ClusterMods { cluster_id }
        | Route::ClusterShaders { cluster_id }
        | Route::ClusterTextures { cluster_id }
        | Route::ClusterWorlds { cluster_id }
        | Route::ClusterDataPacks { cluster_id }
        | Route::ClusterLitematica { cluster_id }
        | Route::ClusterSettings { cluster_id } => Some(*cluster_id),
        _ => None,
    }
}
