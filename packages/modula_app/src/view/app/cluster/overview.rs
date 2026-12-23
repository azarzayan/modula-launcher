use freya::prelude::*;
use freya::router::RouterContext;
use modula_content::packages::ContentType;
use modula_tune::{HardwareProbe, TunePreset, compute_plan};

use crate::Route;
use crate::components::{
    Button, ButtonColorful, DynamicArt, Icon, IconType, LocalImage, OVERLAY_MAX_LEVEL,
    OverlayPopup, ScreenshotViewer, copy_screenshot, sized_open_folder_button,
};
use crate::hooks::{
    bundles_with_status_items, cluster_content_items, try_cluster_screenshots,
    use_bundles_with_status, use_cluster, use_cluster_content, use_cluster_screenshots,
    use_dispatch, use_game_snapshot, use_launcher, use_screenshot_folder_watch,
};
use crate::i18n::t;
use crate::layout::use_cluster_share_modal;
use crate::theme::{colors, rounded, text_size};
use crate::ui::{self, last_played_label};
use crate::utils::format_duration;
use crate::view::app::{launch_button_state, launch_syncing, use_shared_dir_taken};

use super::{SmartTunePanel, cluster_not_found};

#[derive(Clone, Copy, PartialEq, Eq)]
enum WidgetTab {
    Content,
    Updates,
}

#[derive(PartialEq)]
pub struct ClusterOverview {
    pub cluster_id: i64,
}

impl Component for ClusterOverview {
    fn render(&self) -> impl IntoElement {
        let cluster_id = self.cluster_id;
        let Some(cluster) = use_cluster(cluster_id) else {
            return cluster_not_found();
        };

        let dispatch = use_dispatch();
        let game = use_game_snapshot();
        let launcher = use_launcher();
        let syncing = launch_syncing(&launcher, cluster.uses_bundles());
        let shared_dir_taken = use_shared_dir_taken(cluster_id);
        let (launch_label, launch_enabled) =
            launch_button_state(&game, cluster_id, syncing, shared_dir_taken);
        let running = game.is_running(cluster_id);

        let shots_folder = cluster.game_dir().ok().map(|d| d.join("screenshots"));
        let shots_query = use_cluster_screenshots(cluster_id);
        use_screenshot_folder_watch(shots_folder, shots_query);
        let shots = try_cluster_screenshots(&shots_query).unwrap_or_default();

        let mods_query = use_cluster_content(cluster_id, ContentType::Mod);
        let packs_query = use_cluster_content(cluster_id, ContentType::ResourcePack);
        let shaders_query = use_cluster_content(cluster_id, ContentType::Shader);
        let bundles_query = use_bundles_with_status(cluster_id);

        let mods = cluster_content_items(&mods_query);
        let packs = cluster_content_items(&packs_query);
        let shaders = cluster_content_items(&shaders_query);
        let bundles = bundles_with_status_items(&bundles_query);

        let mods_enabled = mods.iter().filter(|m| m.enabled).count();
        let packs_enabled = packs.iter().filter(|p| p.enabled).count();
        let shaders_enabled = shaders.iter().filter(|s| s.enabled).count();
        let updates_count = bundles.iter().filter(|b| b.has_updates).count();

        let mut widget_tab = use_state(|| WidgetTab::Content);
        let mut shot_idx = use_state(|| 0usize);
        let mut viewer_open = use_state(|| Option::<usize>::None);
        let mut smart_tune_open = use_state(|| false);
        let mut launch_menu_open = use_state(|| false);

        if !shots.is_empty() && *shot_idx.peek() >= shots.len() {
            shot_idx.set(0);
        }

        let hardware = use_hook(HardwareProbe::detect);
        let tune_plan = compute_plan(
            TunePreset::Smp,
            &hardware,
            &cluster.mc_version,
            cluster.mc_loader,
            None,
        );

        let version_val = if let Some(ref lv) = cluster.mc_loader_version {
            format!("{} - {}{}", cluster.mc_version, cluster.mc_loader, lv)
        } else {
            format!("{} - {}", cluster.mc_version, cluster.mc_loader)
        };
        let playtime_val = format_duration(cluster.overall_played.as_secs() as i64);
        let last_played_val = last_played_label(cluster.last_played);
        let tune_val = format!(
            "{} MiB · {}",
            tune_plan.target_heap_mb,
            tune_plan.gc_strategy.label()
        );

        let own_dir = cluster.dir().ok();
        let share_modal = use_cluster_share_modal();

        let top_bar = rect()
            .horizontal()
            .width(Size::fill())
            .content(Content::Flex)
            .cross_align(Alignment::Start)
            .padding(Gaps::new(18., 34., 0., 26.))
            .spacing(16.)
            .child(
                rect()
                    .vertical()
                    .width(Size::flex(1.))
                    .spacing(12.)
                    .child(
                        label()
                            .text(cluster.name.clone())
                            .font_size(text_size(30.))
                            .font_weight(FontWeight::BOLD)
                            .max_lines(1)
                            .color(colors::fg_primary()),
                    )
                    .child(
                        rect()
                            .horizontal()
                            .cross_align(Alignment::Center)
                            .spacing(28.)
                            .child(meta_item(IconType::Cube01, "VERSION", version_val, false))
                            .child(meta_item(
                                IconType::ClockRewind,
                                "PLAYTIME",
                                playtime_val,
                                false,
                            ))
                            .child(meta_item(
                                IconType::Calendar,
                                "LAST PLAYED",
                                last_played_val,
                                false,
                            ))
                            .child(
                                rect()
                                    .cursor(CursorIcon::Pointer)
                                    .on_press(move |_| smart_tune_open.set(true))
                                    .child(meta_item(
                                        IconType::Sliders04,
                                        "SMARTTUNE",
                                        tune_val,
                                        true,
                                    )),
                            ),
                    ),
            )
            .child(
                rect()
                    .horizontal()
                    .cross_align(Alignment::Center)
                    .spacing(8.)
                    .child(hero_icon_btn(IconType::Terminal, "Logs & Console", move |_| {
                        let _ = RouterContext::get().push(Route::ClusterLogs { cluster_id });
                    }))
                    .maybe_child(own_dir.map(|dir| {
                        sized_open_folder_button(dir, 17.)
                            .width(Size::px(34.))
                            .height(Size::px(34.))
                    }))
                    .child(hero_icon_btn(IconType::Sliders04, "SmartTune", move |_| {
                        smart_tune_open.set(true);
                    }))
                    .child(hero_icon_btn(
                        IconType::Settings02,
                        "Profile Settings",
                        move |_| {
                            let _ =
                                RouterContext::get().push(Route::ClusterSettings { cluster_id });
                        },
                    )),
            );

        let shot_count = shots.len();
        let active_shot = shots.get(*shot_idx.read()).cloned();
        let copy_dispatch = dispatch.clone();

        let media_header = rect()
            .width(Size::fill())
            .height(Size::px(158.))
            .corner_radius(rounded(12.))
            .overflow(Overflow::Clip)
            .background(ui::glass_card())
            .child(match active_shot.clone() {
                Some(shot) => rect()
                    .width(Size::fill())
                    .height(Size::fill())
                    .child(LocalImage::new(shot.path.clone(), 520, true).skeleton(true))
                    .into_element(),
                None => rect()
                    .width(Size::fill())
                    .height(Size::fill())
                    .child(DynamicArt::for_cluster(&cluster).max_edge(420))
                    .child(
                        rect()
                            .position(Position::new_absolute().top(0.).left(0.))
                            .width(Size::fill())
                            .height(Size::px(158.))
                            .background(Color::from_argb(110, 8, 10, 14))
                            .center()
                            .child(
                                rect()
                                    .padding(Gaps::new_symmetric(5., 10.))
                                    .corner_radius(rounded(999.))
                                    .background(Color::from_argb(180, 10, 12, 16))
                                    .border(ui::border_all_color(1., ui::glass_border_color()))
                                    .child(
                                        label()
                                            .text("No screenshots captured yet")
                                            .max_lines(1)
                                            .font_size(text_size(11.5))
                                            .color(colors::fg_secondary()),
                                    ),
                            ),
                    )
                    .into_element(),
            })
            .maybe_child((shot_count > 1).then(|| {
                rect()
                    .position(Position::new_absolute().top(0.).left(0.))
                    .width(Size::fill())
                    .height(Size::px(158.))
                    .horizontal()
                    .cross_align(Alignment::Center)
                    .main_align(Alignment::SpaceBetween)
                    .padding(Gaps::new_symmetric(0., 8.))
                    .child(carousel_arrow(IconType::ArrowLeft, move |_| {
                        let cur = *shot_idx.peek();
                        shot_idx.set(if cur == 0 { shot_count - 1 } else { cur - 1 });
                    }))
                    .child(carousel_arrow(IconType::ArrowRight, move |_| {
                        let cur = *shot_idx.peek();
                        shot_idx.set((cur + 1) % shot_count);
                    }))
                    .into_element()
            }))
            .child(
                rect()
                    .width(Size::fill())
                    .position(Position::new_absolute().bottom(8.).left(0.))
                    .horizontal()
                    .main_align(Alignment::Center)
                    .child(
                        rect()
                            .horizontal()
                            .spacing(6.)
                            .padding(Gaps::new_symmetric(4., 8.))
                            .corner_radius(rounded(10.))
                            .background(Color::from_argb(190, 12, 15, 20))
                            .border(ui::border_all_color(1., ui::glass_border_color()))
                            .maybe_child(active_shot.as_ref().map(|shot| {
                                let p = shot.path.clone();
                                mini_overlay_icon(IconType::Copy01, move |_| {
                                    copy_screenshot(&copy_dispatch, p.clone());
                                })
                                .into_element()
                            }))
                            .child(mini_overlay_icon(IconType::LinkExternal01, move |_| {
                                if shot_count > 0 {
                                    viewer_open.set(Some(*shot_idx.peek()));
                                } else {
                                    let _ = RouterContext::get()
                                        .push(Route::ClusterScreenshots { cluster_id });
                                }
                            })),
                    ),
            );

        let content_list = if *widget_tab.read() == WidgetTab::Content {
            let mut items = vec![
                widget_content_row(
                    IconType::Cube01,
                    format!("{mods_enabled} Mods enabled"),
                    move |_| {
                        let _ = RouterContext::get().push(Route::ClusterMods { cluster_id });
                    },
                    move |_| {
                        let _ = RouterContext::get().push(Route::Browser {
                            cluster_id,
                            package_type: "mod".to_string(),
                            pick_cluster: false,
                        });
                    },
                ),
                widget_content_row(
                    IconType::Colors,
                    format!("{packs_enabled} Resource packs enabled"),
                    move |_| {
                        let _ = RouterContext::get().push(Route::ClusterTextures { cluster_id });
                    },
                    move |_| {
                        let _ = RouterContext::get().push(Route::Browser {
                            cluster_id,
                            package_type: "resourcepack".to_string(),
                            pick_cluster: false,
                        });
                    },
                ),
            ];
            if !cluster.lacks_mod_loader() {
                items.push(widget_content_row(
                    IconType::Brush01,
                    format!("{shaders_enabled} Shaders enabled"),
                    move |_| {
                        let _ = RouterContext::get().push(Route::ClusterShaders { cluster_id });
                    },
                    move |_| {
                        let _ = RouterContext::get().push(Route::Browser {
                            cluster_id,
                            package_type: "shader".to_string(),
                            pick_cluster: false,
                        });
                    },
                ));
            }
            rect().vertical().spacing(4.).children(items).into_element()
        } else {
            let summary = if updates_count > 0 {
                format!("{updates_count} bundle updates ready")
            } else {
                "All managed content is up to date".to_string()
            };
            rect()
                .vertical()
                .spacing(6.)
                .child(widget_content_row(
                    IconType::RefreshCw01,
                    summary,
                    move |_| {
                        let _ = RouterContext::get().push(Route::ClusterMods { cluster_id });
                    },
                    move |_| {
                        let _ = RouterContext::get().push(Route::ClusterMods { cluster_id });
                    },
                ))
                .into_element()
        };

        let floating_widget = rect()
            .vertical()
            .width(Size::px(344.))
            .padding(Gaps::new_all(12.))
            .spacing(10.)
            .corner_radius(rounded(16.))
            .overflow(Overflow::Clip)
            .background(ui::glass_surface())
            .border(ui::border_all_color(1., ui::glass_border_color()))
            .child(media_header)
            .child(
                rect()
                    .horizontal()
                    .width(Size::fill())
                    .content(Content::Flex)
                    .cross_align(Alignment::Center)
                    .padding(Gaps::new(0., 2., 4., 2.))
                    .spacing(16.)
                    .child(widget_tab_btn(
                        "Content",
                        *widget_tab.read() == WidgetTab::Content,
                        move |_| widget_tab.set(WidgetTab::Content),
                    ))
                    .child(widget_tab_btn(
                        if updates_count > 0 {
                            "Updates *"
                        } else {
                            "Updates"
                        },
                        *widget_tab.read() == WidgetTab::Updates,
                        move |_| widget_tab.set(WidgetTab::Updates),
                    ))
                    .child(rect().width(Size::flex(1.)))
                    .child(
                        rect()
                            .cursor(CursorIcon::Pointer)
                            .on_press(move |_| {
                                let _ =
                                    RouterContext::get().push(Route::ClusterMods { cluster_id });
                            })
                            .child(
                                Icon::new(IconType::LinkExternal01)
                                    .size(13.)
                                    .color(colors::fg_secondary()),
                            ),
                    ),
            )
            .child(content_list);

        let launch_dispatch = dispatch.clone();
        let kill_dispatch = dispatch.clone();

        let main_btn = if running {
            Button::new()
                .danger()
                .height(Size::fill())
                .width(Size::px(172.))
                .padding(Gaps::new_symmetric(0., 22.))
                .enabled(true)
                .on_press(move |_| kill_dispatch.kill_cluster(cluster_id))
                .child(Icon::new(IconType::Square).size(14.))
                .text(t("modula.layout.cluster.stop_game"))
                .into_element()
        } else {
            ButtonColorful::new()
                .label(launch_label)
                .height(Size::fill())
                .width(Size::px(174.))
                .padding(Gaps::new_symmetric(0., 20.))
                .corner_radius(rounded(0.))
                .border_visible(false)
                .glow(false)
                .enabled(launch_enabled)
                .on_press(move |_| {
                    if launch_enabled {
                        launch_dispatch.launch_cluster(cluster_id);
                    }
                })
                .into_element()
        };

        let light = colors::is_light();
        let split_btn = if running {
            Button::new()
                .danger()
                .width(Size::px(40.))
                .height(Size::fill())
                .on_press(move |_| {
                    let next = !*launch_menu_open.peek();
                    launch_menu_open.set(next);
                })
                .child(Icon::new(IconType::ChevronDown).size(14.))
                .into_element()
        } else {
            Button::new()
                .ghost()
                .width(Size::px(40.))
                .height(Size::fill())
                .corner_radius(rounded(0.))
                .foreground(if light {
                    Color::from_rgb(24, 24, 27)
                } else {
                    Color::WHITE
                })
                .on_press(move |_| {
                    let next = !*launch_menu_open.peek();
                    launch_menu_open.set(next);
                })
                .child(Icon::new(IconType::ChevronDown).size(14.))
                .into_element()
        };

        let launch_dock = rect()
            .horizontal()
            .height(Size::px(44.))
            .corner_radius(rounded(10.))
            .overflow(Overflow::Clip)
            .maybe(!running, |el| {
                el.background(if light {
                    Color::from_rgb(244, 244, 245)
                } else {
                    Color::from_rgb(24, 24, 27)
                })
                .shadow(Shadow::from((
                    0.,
                    3.,
                    18.,
                    0.,
                    Color::from_argb(68, 168, 85, 247),
                )))
            })
            .border(ui::border_all_color(
                1.,
                if running {
                    colors::danger().with_a(180)
                } else {
                    Color::from_argb(115, 168, 85, 247)
                },
            ))
            .child(main_btn)
            .child(rect().width(Size::px(1.)).height(Size::fill()).background(
                Color::from_argb(48, 255, 255, 255),
            ))
            .child(split_btn);

        let bottom_bar = rect()
            .horizontal()
            .width(Size::fill())
            .cross_align(Alignment::End)
            .main_align(Alignment::SpaceBetween)
            .padding(Gaps::new(0., 34., 24., 26.))
            .child(floating_widget)
            .child(
                rect()
                    .vertical()
                    .cross_align(Alignment::End)
                    .spacing(10.)
                    .maybe_child((*launch_menu_open.read()).then(|| {
                        launch_popover(cluster_id, launch_menu_open, smart_tune_open, share_modal)
                    }))
                    .child(launch_dock),
            );

        let viewer = (*viewer_open.read()).map(|start| {
            ScreenshotViewer::new(shots.clone(), start, move |_| viewer_open.set(None))
                .into_element()
        });

        let smart_tune_modal = (*smart_tune_open.read()).then(|| {
            OverlayPopup::new()
                .on_close(move |()| smart_tune_open.set(false))
                .child(
                    rect()
                        .width(Size::window_percent(100.))
                        .height(Size::window_percent(100.))
                        .center()
                        .on_press(move |_| smart_tune_open.set(false))
                        .child(
                            rect()
                                .vertical()
                                .width(Size::px(510.))
                                .max_height(Size::px(560.))
                                .padding(Gaps::new_all(18.))
                                .spacing(10.)
                                .background(ui::glass_surface())
                                .corner_radius(rounded(16.))
                                .border(ui::border_all_color(1., ui::glass_border_color()))
                                .layer(Layer::OverlayLevel(OVERLAY_MAX_LEVEL))
                                .on_press(|e: Event<PressEventData>| e.stop_propagation())
                                .child(
                                    rect()
                                        .horizontal()
                                        .width(Size::fill())
                                        .main_align(Alignment::SpaceBetween)
                                        .cross_align(Alignment::Center)
                                        .child(
                                            label()
                                                .text("Modula SmartTune")
                                                .font_size(text_size(17.))
                                                .font_weight(FontWeight::BOLD)
                                                .color(colors::fg_primary()),
                                        )
                                        .child(
                                            Button::new()
                                                .ghost()
                                                .icon()
                                                .on_press(move |_| smart_tune_open.set(false))
                                                .child(Icon::new(IconType::X).size(16.)),
                                        ),
                                )
                                .child(SmartTunePanel { cluster_id }),
                        ),
                )
                .into_element()
        });

        rect()
            .vertical()
            .width(Size::fill())
            .height(Size::fill())
            .content(Content::Flex)
            .child(top_bar)
            .child(rect().height(Size::flex(1.)))
            .child(bottom_bar)
            .maybe_child(viewer)
            .maybe_child(smart_tune_modal)
            .into_element()
    }
}

fn meta_item(icon: IconType, heading: &'static str, value: String, accent: bool) -> Element {
    rect()
        .horizontal()
        .cross_align(Alignment::Center)
        .spacing(8.)
        .child(Icon::new(icon).size(15.).color(if accent {
            colors::brand()
        } else {
            colors::fg_secondary()
        }))
        .child(
            rect()
                .vertical()
                .spacing(1.)
                .child(
                    label()
                        .text(heading)
                        .font_size(text_size(9.5))
                        .font_weight(FontWeight::SEMI_BOLD)
                        .color(colors::fg_secondary()),
                )
                .child(
                    label()
                        .text(value)
                        .font_size(text_size(12.5))
                        .font_weight(FontWeight::MEDIUM)
                        .color(if accent {
                            colors::brand()
                        } else {
                            colors::fg_primary()
                        }),
                ),
        )
        .into_element()
}

fn hero_icon_btn(
    icon: IconType,
    tooltip: &'static str,
    on_press: impl FnMut(Event<PressEventData>) + 'static,
) -> Element {
    Button::new()
        .ghost()
        .icon()
        .width(Size::px(34.))
        .height(Size::px(34.))
        .tooltip(tooltip)
        .on_press(on_press)
        .child(Icon::new(icon).size(17.).color(colors::fg_primary()))
        .into_element()
}

fn carousel_arrow(
    icon: IconType,
    mut on_press: impl FnMut(()) + 'static,
) -> Element {
    rect()
        .width(Size::px(26.))
        .height(Size::px(26.))
        .corner_radius(rounded(13.))
        .background(Color::from_argb(175, 10, 12, 16))
        .border(ui::border_all_color(1., ui::glass_border_color()))
        .center()
        .cursor(CursorIcon::Pointer)
        .on_press(move |_| on_press(()))
        .child(Icon::new(icon).size(13.).color(colors::fg_primary()))
        .into_element()
}

fn mini_overlay_icon(
    icon: IconType,
    mut on_press: impl FnMut(()) + 'static,
) -> impl IntoElement {
    rect()
        .width(Size::px(24.))
        .height(Size::px(24.))
        .corner_radius(rounded(6.))
        .center()
        .cursor(CursorIcon::Pointer)
        .on_press(move |_| on_press(()))
        .child(Icon::new(icon).size(13.).color(colors::fg_primary()))
}

fn widget_tab_btn(
    text: &'static str,
    active: bool,
    mut on_press: impl FnMut(()) + 'static,
) -> Element {
    rect()
        .padding(Gaps::new(2., 0., 5., 0.))
        .border(
            Border::new()
                .fill(if active {
                    colors::brand()
                } else {
                    Color::TRANSPARENT
                })
                .width(BorderWidth {
                    top: 0.,
                    right: 0.,
                    bottom: 2.,
                    left: 0.,
                }),
        )
        .cursor(CursorIcon::Pointer)
        .on_press(move |_| on_press(()))
        .child(
            label()
                .text(text)
                .max_lines(1)
                .font_size(text_size(12.5))
                .font_weight(if active {
                    FontWeight::SEMI_BOLD
                } else {
                    FontWeight::NORMAL
                })
                .color(if active {
                    colors::fg_primary()
                } else {
                    colors::fg_secondary()
                }),
        )
        .into_element()
}

fn widget_content_row(
    icon: IconType,
    label_text: String,
    mut on_open: impl FnMut(()) + 'static,
    mut on_download: impl FnMut(()) + 'static,
) -> Element {
    rect()
        .horizontal()
        .width(Size::fill())
        .content(Content::Flex)
        .cross_align(Alignment::Center)
        .padding(Gaps::new_symmetric(6., 8.))
        .spacing(8.)
        .corner_radius(rounded(8.))
        .background(ui::glass_pill())
        .child(
            rect()
                .horizontal()
                .width(Size::flex(1.))
                .content(Content::Flex)
                .cross_align(Alignment::Center)
                .spacing(8.)
                .cursor(CursorIcon::Pointer)
                .on_press(move |_| on_open(()))
                .child(Icon::new(icon).size(14.).color(colors::fg_secondary()))
                .child(
                    label()
                        .text(label_text)
                        .width(Size::flex(1.))
                        .max_lines(1)
                        .font_size(text_size(12.))
                        .color(colors::fg_primary()),
                ),
        )
        .child(
            rect()
                .width(Size::px(26.))
                .height(Size::px(24.))
                .corner_radius(rounded(6.))
                .center()
                .cursor(CursorIcon::Pointer)
                .on_press(move |_| on_download(()))
                .child(
                    Icon::new(IconType::Download01)
                        .size(13.)
                        .color(colors::fg_secondary()),
                ),
        )
        .into_element()
}

fn launch_popover(
    cluster_id: i64,
    mut menu_open: State<bool>,
    mut smart_tune_open: State<bool>,
    share_modal: Option<State<bool>>,
) -> Element {
    let row = |icon: IconType, text: &'static str, mut action: Box<dyn FnMut()>| {
        rect()
            .horizontal()
            .width(Size::fill())
            .cross_align(Alignment::Center)
            .spacing(8.)
            .padding(Gaps::new_symmetric(8., 10.))
            .corner_radius(rounded(8.))
            .cursor(CursorIcon::Pointer)
            .on_press(move |_| {
                menu_open.set(false);
                action();
            })
            .child(Icon::new(icon).size(14.).color(colors::fg_secondary()))
            .child(
                label()
                    .text(text)
                    .font_size(text_size(12.5))
                    .color(colors::fg_primary()),
            )
            .into_element()
    };

    rect()
        .vertical()
        .width(Size::px(206.))
        .padding(Gaps::new_all(6.))
        .spacing(2.)
        .corner_radius(rounded(12.))
        .background(ui::glass_surface())
        .border(ui::border_all_color(1., ui::glass_border_color()))
        .child(row(
            IconType::DotsGrid,
            "Browse Mods & Packs",
            Box::new(move || {
                let _ = RouterContext::get().push(Route::Browser {
                    cluster_id,
                    package_type: "mod".to_string(),
                    pick_cluster: false,
                });
            }),
        ))
        .child(row(
            IconType::Sliders04,
            "Configure SmartTune",
            Box::new(move || smart_tune_open.set(true)),
        ))
        .child(row(
            IconType::Terminal,
            "Logs & Crash Reports",
            Box::new(move || {
                let _ = RouterContext::get().push(Route::ClusterLogs { cluster_id });
            }),
        ))
        .child(row(
            IconType::Share01,
            "Share / Export (.mrpack)",
            Box::new(move || {
                if let Some(mut modal) = share_modal {
                    modal.set(true);
                }
            }),
        ))
        .child(row(
            IconType::LayersThree01,
            "All Profiles Library",
            Box::new(move || {
                let _ = RouterContext::get().push(Route::Clusters {});
            }),
        ))
        .into_element()
}
