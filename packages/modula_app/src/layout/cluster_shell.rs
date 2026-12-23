use freya::animation::*;
use freya::prelude::*;
use freya::router::*;
use modula_common::parse_mc_version;
use modula_content::packages::ContentType;

use crate::components::{Button, ButtonColorful, Icon, IconType, TabBar, TabItem};
use crate::hooks::{
    cluster_content_items, query_is_loading, use_bisect, use_cluster, use_cluster_content,
    use_dispatch, use_game_snapshot, use_launcher, use_version_metadata,
};
use crate::i18n::t;
use crate::routes::Route;
use crate::theme::{colors, rounded, text_size};
use crate::ui::{self, entrance_motion_layer};
use crate::view::app::ExportInstanceModal;
use crate::view::app::cluster::is_litematica;
use crate::view::app::{launch_button_state, launch_syncing, use_shared_dir_taken};

const HEADER_HEIGHT: f32 = 56.;
const TABS_HEIGHT: f32 = 38.;
const BAR_SPACING: f32 = 12.;
const SIDE_PADDING: f32 = 32.;
const ACTION_HEIGHT: f32 = 38.;
const ACTION_ICON_SIZE: f32 = 18.;

#[derive(Clone, Copy)]
pub(crate) struct ClusterShareModalState(pub State<bool>);

pub(crate) fn use_cluster_share_modal() -> Option<State<bool>> {
    try_consume_root_context::<ClusterShareModalState>().map(|s| s.0)
}

#[derive(PartialEq, Clone, Copy)]
pub enum ClusterViewShellTab {
    Overview,
    Logs,
    Screenshots,
    Mods,
    Shaders,
    Textures,
    Worlds,
    DataPacks,
    Litematica,
    Settings,
}

impl ClusterViewShellTab {
    fn label(&self) -> &'static str {
        match self {
            Self::Overview => t("modula.layout.cluster.tab.overview"),
            Self::Logs => t("modula.layout.cluster.tab.logs"),
            Self::Screenshots => t("modula.layout.cluster.tab.screenshots"),
            Self::Mods => t("modula.layout.cluster.tab.mods"),
            Self::Shaders => t("modula.layout.cluster.tab.shaders"),
            Self::Textures => t("modula.layout.cluster.tab.textures"),
            Self::Worlds => t("modula.layout.cluster.tab.worlds"),
            Self::DataPacks => t("modula.layout.cluster.tab.data_packs"),
            Self::Litematica => t("modula.layout.cluster.tab.litematica"),
            Self::Settings => t("modula.layout.cluster.tab.settings"),
        }
    }

    fn route(&self, cluster_id: i64) -> Option<Route> {
        match self {
            Self::Overview => Some(Route::ClusterOverview { cluster_id }),
            Self::Logs => Some(Route::ClusterLogs { cluster_id }),
            Self::Screenshots => Some(Route::ClusterScreenshots { cluster_id }),
            Self::Mods => Some(Route::ClusterMods { cluster_id }),
            Self::Shaders => Some(Route::ClusterShaders { cluster_id }),
            Self::Textures => Some(Route::ClusterTextures { cluster_id }),
            Self::Worlds => Some(Route::ClusterWorlds { cluster_id }),
            Self::DataPacks => Some(Route::ClusterDataPacks { cluster_id }),
            Self::Litematica => Some(Route::ClusterLitematica { cluster_id }),
            Self::Settings => Some(Route::ClusterSettings { cluster_id }),
        }
    }

    fn index(self) -> i32 {
        match self {
            Self::Overview => 0,
            Self::Logs => 1,
            Self::Screenshots => 2,
            Self::Mods => 3,
            Self::Shaders => 4,
            Self::Textures => 5,
            Self::Worlds => 6,
            Self::DataPacks => 7,
            Self::Litematica => 8,
            Self::Settings => 9,
        }
    }
}

pub fn cluster_content() -> Rect {
    rect().vertical().width(Size::fill()).height(Size::fill())
}

fn route_cluster(route: &Route) -> Option<(i64, ClusterViewShellTab)> {
    Some(match route {
        Route::ClusterOverview { cluster_id } => (*cluster_id, ClusterViewShellTab::Overview),
        Route::ClusterLogs { cluster_id } => (*cluster_id, ClusterViewShellTab::Logs),
        Route::ClusterScreenshots { cluster_id } => (*cluster_id, ClusterViewShellTab::Screenshots),
        Route::ClusterMods { cluster_id } => (*cluster_id, ClusterViewShellTab::Mods),
        Route::ClusterShaders { cluster_id } => (*cluster_id, ClusterViewShellTab::Shaders),
        Route::ClusterTextures { cluster_id } => (*cluster_id, ClusterViewShellTab::Textures),
        Route::ClusterWorlds { cluster_id } => (*cluster_id, ClusterViewShellTab::Worlds),
        Route::ClusterDataPacks { cluster_id } => (*cluster_id, ClusterViewShellTab::DataPacks),
        Route::ClusterLitematica { cluster_id } => (*cluster_id, ClusterViewShellTab::Litematica),
        Route::ClusterSettings { cluster_id } => (*cluster_id, ClusterViewShellTab::Settings),
        _ => return None,
    })
}

#[derive(PartialEq)]
pub struct ClusterShell;

impl Component for ClusterShell {
    fn render(&self) -> impl IntoElement {
        let route = use_route::<Route>();
        let (cluster_id, active_tab) =
            route_cluster(&route).unwrap_or((0, ClusterViewShellTab::Overview));
        let is_hero = active_tab == ClusterViewShellTab::Overview;

        let dispatch = use_dispatch();
        let game = use_game_snapshot();
        let launcher = use_launcher();
        let cluster = use_cluster(cluster_id);
        let syncing = launch_syncing(&launcher, cluster.as_ref().is_none_or(|c| c.uses_bundles()));
        let shared_dir_taken = use_shared_dir_taken(cluster_id);
        let show_datapacks = cluster
            .as_ref()
            .is_none_or(|c| crate::view::app::cluster::supports_datapacks(&c.mc_version));
        let show_mod_tabs = cluster.as_ref().is_none_or(|c| !c.lacks_mod_loader());
        let mods_query = use_cluster_content(cluster_id, ContentType::Mod);
        let show_litematica = is_litematica(&cluster_content_items(&mods_query));
        let launch_state = launch_button_state(&game, cluster_id, syncing, shared_dir_taken);
        let bisecting = use_bisect(cluster_id).is_some();
        let mut question_hidden = use_state(|| false);
        let mut sharing = use_state(|| false);
        let open_game_output = use_state(|| false);
        use_hook(move || {
            provide_root_context(crate::view::app::cluster::OpenGameOutput(open_game_output));
            provide_root_context(ClusterShareModalState(sharing));
        });
        use_side_effect_with_deps(&cluster_id, move |_: &i64| question_hidden.set(false));

        let hidden_tab = (!show_litematica
            && !query_is_loading(&mods_query)
            && active_tab == ClusterViewShellTab::Litematica)
            || !show_mod_tabs
                && matches!(
                    active_tab,
                    ClusterViewShellTab::Mods | ClusterViewShellTab::Shaders
                );
        use_side_effect_with_deps(
            &hidden_tab.then_some(cluster_id),
            move |redirect: &Option<i64>| {
                if let Some(cluster_id) = *redirect {
                    let _ = RouterContext::get().replace(Route::ClusterOverview { cluster_id });
                }
            },
        );

        let parsed = cluster
            .as_ref()
            .and_then(|c| parse_mc_version(&c.mc_version));
        let metadata = use_version_metadata(
            parsed.as_ref().map(|p| p.major),
            parsed.and_then(|p| p.key()),
            cluster.as_ref().map(|c| c.mc_loader),
        );

        let header = (!is_hero).then(|| {
            cluster.as_ref().map(|cluster| {
                let loader_version = format!("{} {}", cluster.mc_loader, cluster.mc_version);
                let description = cluster.description.clone().filter(|d| !d.trim().is_empty());
                let title = if cluster.has_own_name() {
                    cluster.name.clone()
                } else {
                    loader_version.clone()
                };
                let subtitle = if cluster.user_created {
                    description.unwrap_or(loader_version)
                } else {
                    description
                        .or_else(|| metadata.and_then(|m| m.long_description))
                        .unwrap_or_else(|| cluster.name.clone())
                };
                cluster_header(
                    title,
                    subtitle,
                    cluster_id,
                    dispatch,
                    launch_state,
                    game.is_running(cluster_id),
                    cluster.dir().ok(),
                    sharing,
                )
                .into_element()
            })
        }).flatten();

        let subpage_bar = (!is_hero).then(|| {
            rect()
                .vertical()
                .width(Size::fill())
                .margin(Gaps::new(6., SIDE_PADDING, 10., SIDE_PADDING))
                .padding(Gaps::new(14., 20., 0., 20.))
                .spacing(BAR_SPACING)
                .corner_radius(rounded(16.))
                .background(ui::glass_surface())
                .border(ui::border_all_color(1., ui::glass_border_color()))
                .maybe_child(header)
                .maybe_child(bisecting.then(|| {
                    crate::view::app::cluster::BisectBanner {
                        cluster_id,
                        question_hidden,
                    }
                    .into_element()
                }))
                .child(cluster_tabs(
                    active_tab,
                    cluster_id,
                    show_datapacks,
                    show_mod_tabs,
                    show_litematica,
                ))
                .into_element()
        });

        let hero_bisect = (is_hero && bisecting).then(|| {
            rect()
                .width(Size::fill())
                .padding(Gaps::new(12., SIDE_PADDING, 0., SIDE_PADDING))
                .child(crate::view::app::cluster::BisectBanner {
                    cluster_id,
                    question_hidden,
                })
                .into_element()
        });

        rect()
            .vertical()
            .width(Size::fill())
            .height(Size::fill())
            .content(Content::Flex)
            .overflow(Overflow::Clip)
            .maybe_child(subpage_bar)
            .maybe_child(hero_bisect)
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::flex(1.0))
                    .overflow(Overflow::Clip)
                    .padding(if is_hero {
                        Gaps::new_all(0.)
                    } else {
                        Gaps::new(6., SIDE_PADDING, SIDE_PADDING, SIDE_PADDING)
                    })
                    .child(AnimatedRouter::<Route>::new(ClusterContentOutlet)),
            )
            .maybe_child(bisecting.then(|| {
                crate::view::app::cluster::BisectQuestion {
                    cluster_id,
                    hidden: question_hidden,
                }
                .into_element()
            }))
            .maybe_child(cluster.as_ref().filter(|_| *sharing.read()).map(|cluster| {
                ExportInstanceModal::new(cluster_id, cluster.name.clone(), move |()| {
                    sharing.set(false)
                })
                .into_element()
            }))
    }
}

fn tab_dir(from: &Route, to: &Route) -> f32 {
    match (route_cluster(from), route_cluster(to)) {
        (Some((_, a)), Some((_, b))) => (b.index() - a.index()).signum() as f32,
        _ => 0.,
    }
}

#[derive(PartialEq)]
struct ClusterContentOutlet;

impl Component for ClusterContentOutlet {
    fn render(&self) -> impl IntoElement {
        let mut router = use_animated_router::<Route>();

        let anim = use_animation(|_conf| {
            AnimNum::new(0., 1.)
                .time(260)
                .ease(Ease::Out)
                .function(Function::Cubic)
        });
        let mut last_to = use_state(|| None::<Route>);

        let (dir, to, is_transition) = match &*router.read() {
            AnimatedRouterContext::FromTo(from, to) => (tab_dir(from, to), to.clone(), true),
            AnimatedRouterContext::In(to) => (0., to.clone(), false),
        };

        if last_to.peek().as_ref() != Some(&to) {
            last_to.set(Some(to.clone()));
            if is_transition {
                anim.run(AnimDirection::Forward);
            }
        }

        let anim_finished = *anim.has_run_yet().read() && !*anim.is_running().read();

        use_side_effect_with_deps(&anim_finished, move |&finished| {
            if finished {
                Platform::get().current_window().request_redraw();
            }
        });

        if anim_finished && matches!(&*router.peek(), AnimatedRouterContext::FromTo(_, _)) {
            router.write().settle();
        }

        const CONTENT_DX: f32 = 36.;
        let p = if anim_finished {
            1.0
        } else {
            anim.get().value()
        };
        let slide_x = if anim_finished || dir == 0. {
            0.
        } else {
            dir * (1.0 - p) * CONTENT_DX
        };
        let opacity = if anim_finished || dir == 0. { 1. } else { p };

        entrance_motion_layer(slide_x, 0., opacity, Outlet::<Route>::new())
    }
}

#[expect(clippy::too_many_arguments)]
fn cluster_header(
    title: String,
    subtitle: String,
    cluster_id: i64,
    dispatch: crate::Actions,
    launch_state: (&'static str, bool),
    running: bool,
    folder: Option<std::path::PathBuf>,
    mut sharing: State<bool>,
) -> impl IntoElement {
    let (launch_label, launch_enabled) = launch_state;
    let kill_dispatch = dispatch.clone();
    rect()
        .horizontal()
        .content(Content::Flex)
        .width(Size::fill())
        .min_height(Size::px(HEADER_HEIGHT))
        .cross_align(Alignment::Center)
        .spacing(12.)
        .child(
            Button::new()
                .ghost()
                .icon()
                .width(Size::px(ACTION_HEIGHT))
                .height(Size::px(ACTION_HEIGHT))
                .tooltip("Back to Profile Hero")
                .on_press(move |_| {
                    let _ = RouterContext::get().push(Route::ClusterOverview { cluster_id });
                })
                .child(Icon::new(IconType::ArrowLeft).size(18.)),
        )
        .child(
            rect()
                .vertical()
                .width(Size::flex(1.0))
                .main_align(Alignment::Center)
                .spacing(4.)
                .child(
                    label()
                        .text(title)
                        .font_size(text_size(24.))
                        .font_weight(FontWeight::BOLD)
                        .color(colors::fg_primary()),
                )
                .child(
                    label()
                        .text(subtitle)
                        .font_size(text_size(12.))
                        .font_weight(FontWeight::MEDIUM)
                        .color(colors::fg_secondary()),
                ),
        )
        .child(
            rect()
                .horizontal()
                .cross_align(Alignment::Center)
                .spacing(10.)
                .maybe_child(folder.map(|folder| {
                    crate::components::sized_open_folder_button(folder, ACTION_ICON_SIZE)
                        .width(Size::px(ACTION_HEIGHT))
                        .height(Size::px(ACTION_HEIGHT))
                }))
                .child(
                    Button::new()
                        .secondary()
                        .icon()
                        .width(Size::px(ACTION_HEIGHT))
                        .height(Size::px(ACTION_HEIGHT))
                        .tooltip(t("modula.layout.cluster.share"))
                        .on_press(move |_| sharing.set(true))
                        .child(Icon::new(IconType::Share01).size(ACTION_ICON_SIZE)),
                )
                .maybe(running, |el| {
                    el.child(
                        Button::new()
                            .danger()
                            .icon()
                            .width(Size::px(ACTION_HEIGHT))
                            .height(Size::px(ACTION_HEIGHT))
                            .tooltip(t("modula.layout.cluster.stop_game"))
                            .on_press(move |_| kill_dispatch.kill_cluster(cluster_id))
                            .child(Icon::new(IconType::Square).size(ACTION_ICON_SIZE)),
                    )
                })
                .child(
                    ButtonColorful::new()
                        .label(launch_label)
                        .height(Size::px(ACTION_HEIGHT))
                        .padding(Gaps::new_symmetric(0., 20.))
                        .font_size(14.)
                        .enabled(launch_enabled)
                        .on_press(move |_| {
                            if launch_enabled {
                                dispatch.launch_cluster(cluster_id);
                            }
                        }),
                ),
        )
}

fn cluster_tabs(
    active: ClusterViewShellTab,
    cluster_id: i64,
    show_datapacks: bool,
    show_mod_tabs: bool,
    show_litematica: bool,
) -> impl IntoElement {
    let tabs = [
        Some(ClusterViewShellTab::Overview),
        Some(ClusterViewShellTab::Logs),
        Some(ClusterViewShellTab::Screenshots),
        show_mod_tabs.then_some(ClusterViewShellTab::Mods),
        show_mod_tabs.then_some(ClusterViewShellTab::Shaders),
        Some(ClusterViewShellTab::Textures),
        Some(ClusterViewShellTab::Worlds),
        show_datapacks.then_some(ClusterViewShellTab::DataPacks),
        show_litematica.then_some(ClusterViewShellTab::Litematica),
        Some(ClusterViewShellTab::Settings),
    ];

    let tab_items = tabs.into_iter().flatten().map(|tab| {
        let route = tab.route(cluster_id);
        let mut item = TabItem::new(tab.label(), tab == active);
        if matches!(tab, ClusterViewShellTab::Litematica) {
            item = item.accent(colors::brand());
        }
        if let Some(route) = route {
            item = item.on_press(move |_| {
                let _ = RouterContext::get().push(route.clone());
            });
        }
        item
    });

    rect()
        .horizontal()
        .width(Size::fill())
        .height(Size::px(TABS_HEIGHT))
        .cross_align(Alignment::Center)
        .border(
            Border::new()
                .fill(ui::hairline_color())
                .width(BorderWidth {
                    top: 0.,
                    right: 0.,
                    bottom: 1.,
                    left: 0.,
                }),
        )
        .child(
            TabBar::new()
                .width(Size::auto())
                .height(Size::fill())
                .spacing(20.)
                .font_size(text_size(12.5))
                .tabs(tab_items),
        )
}
