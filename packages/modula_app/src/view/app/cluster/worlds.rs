use std::collections::HashMap;

use freya::prelude::*;
use freya::router::RouterContext;
use modula_core::WorldInfo;

use crate::components::{
    Button, CardLayout, ContextMenu, Icon, IconType, OverlayPopup, ScrollArea, icon_box,
    kebab_button, meta_size, meta_text, on_secondary,
};
use crate::hooks::{
    backup_world, delete_world, delete_world_backup, query_is_loading, restore_world_backup,
    spawn_world_task, try_cluster_backups, try_cluster_worlds, try_world_size, use_cluster,
    use_cluster_backups, use_cluster_worlds, use_datapack_world, use_dispatch,
    use_saves_folder_watch, use_view_state, use_world_size,
};
use crate::i18n::{t, tf};
use crate::layout::cluster_content;
use crate::routes::Route;
use crate::theme::{colors, rounded, text_size};
use crate::ui::{border_all_color, fmt_date};
use crate::utils::format_size;

use super::cluster_not_found;
use super::folder_list::{
    CardIcon, RowHeights, card_icon, confirm_dialog, content_box, dialog, folder_button,
    layout_toggle, matches_search, notify_in_use, search_input, supports_datapacks, toolbar_action,
    toolbar_panel, use_game_folder_in_use,
};
use super::package_manager::{empty_hint, empty_shell, empty_title};

const LIST_ICON: f32 = 44.;
const GRID_ICON: f32 = 40.;
const LIST_PAD: f32 = 10.;
const GRID_PAD: f32 = 14.;

const WORLD_ROWS: RowHeights = RowHeights {
    list: LIST_ICON + 2. * LIST_PAD,
    grid: GRID_ICON + 2. * GRID_PAD,
};

#[derive(PartialEq)]
pub struct ClusterWorlds {
    pub cluster_id: i64,
}

fn open_datapacks(cluster_id: i64, world: String, mut remembered: State<HashMap<i64, String>>) {
    remembered.write().insert(cluster_id, world);
    let _ = RouterContext::get().push(Route::ClusterDataPacks { cluster_id });
}

impl Component for ClusterWorlds {
    fn render(&self) -> impl IntoElement {
        let cluster_id = self.cluster_id;
        let cluster = use_cluster(cluster_id);
        let saves = cluster
            .as_ref()
            .and_then(|c| c.game_dir().ok())
            .map(|d| d.join("saves"));

        let query = use_cluster_worlds(cluster_id);
        let backups_query = use_cluster_backups(cluster_id);
        use_saves_folder_watch(saves.clone(), query);
        let dispatch = use_dispatch();
        let in_use = use_game_folder_in_use(cluster.as_ref());
        let remembered = use_datapack_world();
        let search = use_state(String::new);
        let layout = use_view_state("cluster.worlds").layout;
        let mut menu = use_state(|| None::<(f32, f32, WorldInfo)>);
        let mut pending_delete = use_state(|| None::<String>);
        let mut backups_open = use_state(|| false);
        let mut pending_restore = use_state(|| None::<(String, String)>);
        let mut pending_backup_delete = use_state(|| None::<(String, String)>);

        let Some(cluster) = cluster else {
            return cluster_not_found();
        };
        let shared = !cluster.uses_dedicated_dir();
        let datapacks = supports_datapacks(&cluster.mc_version);

        let all = try_cluster_worlds(&query).unwrap_or_default();
        let needle = search.read().trim().to_lowercase();
        let worlds: Vec<WorldInfo> = all
            .iter()
            .filter(|w| matches_search(&needle, &[&w.folder_name]))
            .cloned()
            .collect();
        let card_layout = CardLayout::from(*layout.read());

        let row = {
            let worlds = worlds.clone();
            move |i: usize| {
                let info = worlds[i].clone();
                let press_world = info.folder_name.clone();
                let menu_info = info.clone();
                WorldCard {
                    cluster_id,
                    info,
                    layout: card_layout,
                    on_press: datapacks.then(|| {
                        (move |()| open_datapacks(cluster_id, press_world.clone(), remembered))
                            .into()
                    }),
                    on_context: (move |(x, y)| menu.set(Some((x, y, menu_info.clone())))).into(),
                }
                .into_element()
            }
        };

        let empty = if query_is_loading(&query) {
            None
        } else if all.is_empty() {
            Some(
                empty_shell(IconType::Globe01)
                    .child(empty_title(t("modula.cluster.worlds.empty.title")))
                    .child(empty_hint(t("modula.cluster.worlds.empty.hint")))
                    .into_element(),
            )
        } else {
            Some(
                empty_shell(IconType::SearchMd)
                    .child(empty_title(t(
                        "modula.cluster.worlds.search_empty.title",
                    )))
                    .child(empty_hint(t(
                        "modula.cluster.package_manager.search_empty.hint",
                    )))
                    .into_element(),
            )
        };

        let mut controls = vec![search_input(search)];
        controls.extend(saves.map(folder_button));
        controls.push(
            toolbar_action(
                IconType::ClockRewind,
                t("modula.cluster.worlds.backups.button"),
            )
            .tooltip(t("modula.cluster.worlds.backups.tooltip"))
            .on_press(move |_| backups_open.set(true))
            .into_element(),
        );
        controls.push(layout_toggle(layout));

        let menu_overlay = menu.read().clone().map(|(x, y, info)| {
            let open_world = info.folder_name.clone();
            let target_world = info.folder_name.clone();
            let path = info.path.clone();
            let mut context = ContextMenu::new(x, y).title(info.folder_name.clone());
            if datapacks {
                context = context.action(
                    IconType::Database01,
                    t("modula.cluster.worlds.menu.datapacks"),
                    move |()| open_datapacks(cluster_id, open_world.clone(), remembered),
                );
            }
            let backup_world_name = info.folder_name.clone();
            let backup_dispatch = dispatch.clone();
            context = context.action(
                IconType::ClockRewind,
                t("modula.cluster.worlds.backups.menu.backup"),
                move |()| {
                    if in_use {
                        notify_in_use(&backup_dispatch, t("modula.cluster.worlds.backups.in_use"));
                        return;
                    }
                    let dispatch = backup_dispatch.clone();
                    let world = backup_world_name.clone();
                    // The context menu closes on select, so this must outlive it.
                    spawn_in_window(async move {
                        match backup_world(cluster_id, world.clone()).await {
                            Ok(_) => dispatch
                                .notify(tf(
                                    "modula.cluster.worlds.backups.created.title",
                                    &[&world],
                                ))
                                .body(t("modula.cluster.worlds.backups.created.body"))
                                .info()
                                .toast_only()
                                .send(),
                            Err(err) => dispatch
                                .notify(t("modula.cluster.worlds.backups.failed.title"))
                                .body(err.to_string())
                                .error()
                                .send(),
                        }
                    });
                },
            );
            context
                .action(
                    IconType::Folder,
                    t("modula.cluster.datapacks.menu.open_folder"),
                    move |()| crate::platform::open_path(&path.to_string_lossy()),
                )
                .separator()
                .danger_action(IconType::Trash01, t("modula.common.delete"), {
                    let dispatch = dispatch.clone();
                    move |()| {
                        if in_use {
                            notify_in_use(&dispatch, t("modula.cluster.worlds.in_use"));
                        } else {
                            pending_delete.set(Some(target_world.clone()));
                        }
                    }
                })
                .on_close(move |_| menu.set(None))
                .into_element()
        });

        let confirm_overlay = pending_delete.read().clone().map(|world| {
            let target_world = world.clone();
            let body = if shared {
                t("modula.cluster.worlds.delete.body.shared")
            } else {
                t("modula.cluster.worlds.delete.body")
            };
            confirm_dialog(
                tf("modula.cluster.datapacks.delete.title", &[&world]),
                body.to_string(),
                move || pending_delete.set(None),
                {
                    let dispatch = dispatch.clone();
                    move || {
                        pending_delete.set(None);
                        if in_use {
                            notify_in_use(&dispatch, t("modula.cluster.worlds.in_use"));
                            return;
                        }
                        spawn_world_task(
                            dispatch.clone(),
                            t("modula.cluster.worlds.delete_failed"),
                            delete_world(cluster_id, target_world.clone()),
                        );
                    }
                },
            )
        });

        let restore_overlay = pending_restore.read().clone().map(|(world, file_name)| {
            let target_world = world.clone();
            let target_file = file_name.clone();
            let cancel = {
                let mut pending_restore = pending_restore;
                move |_| pending_restore.set(None)
            };
            dialog(
                tf("modula.cluster.worlds.backups.restore.title", &[&world]),
                t("modula.cluster.worlds.backups.restore.body").to_string(),
                None,
                move || pending_restore.set(None),
                [
                    Button::new()
                        .secondary()
                        .on_press(cancel)
                        .text(t("modula.common.cancel"))
                        .into_element(),
                    Button::new()
                        .primary()
                        .on_press({
                            let dispatch = dispatch.clone();
                            move |_| {
                                pending_restore.set(None);
                                if in_use {
                                    notify_in_use(
                                        &dispatch,
                                        t("modula.cluster.worlds.backups.in_use"),
                                    );
                                    return;
                                }
                                let dispatch = dispatch.clone();
                                let world = target_world.clone();
                                let file_name = target_file.clone();
                                // The confirm dialog closes right away; keep the restore alive.
                                spawn_in_window(async move {
                                    match restore_world_backup(cluster_id, world.clone(), file_name)
                                        .await
                                    {
                                        Ok(()) => dispatch
                                            .notify(tf(
                                                "modula.cluster.worlds.backups.restored.title",
                                                &[&world],
                                            ))
                                            .body(t("modula.cluster.worlds.backups.restored.body"))
                                            .info()
                                            .toast_only()
                                            .send(),
                                        Err(err) => dispatch
                                            .notify(t(
                                                "modula.cluster.worlds.backups.restore_failed",
                                            ))
                                            .body(err.to_string())
                                            .error()
                                            .send(),
                                    }
                                });
                            }
                        })
                        .child(Icon::new(IconType::ClockRewind).size(14.))
                        .text(t("modula.cluster.worlds.backups.restore.confirm"))
                        .into_element(),
                ],
            )
        });

        let backup_delete_overlay = pending_backup_delete
            .read()
            .clone()
            .map(|(world, file_name)| {
                let target_world = world;
                let target_file = file_name.clone();
                confirm_dialog(
                    tf("modula.cluster.worlds.backups.delete.title", &[&file_name]),
                    t("modula.cluster.worlds.backups.delete.body").to_string(),
                    move || pending_backup_delete.set(None),
                    {
                        let dispatch = dispatch.clone();
                        move || {
                            pending_backup_delete.set(None);
                            spawn_world_task(
                                dispatch.clone(),
                                t("modula.cluster.worlds.backups.delete_failed"),
                                delete_world_backup(
                                    cluster_id,
                                    target_world.clone(),
                                    target_file.clone(),
                                ),
                            );
                        }
                    },
                )
            });

        let backups_overlay = (*backups_open.read()).then(|| {
            let loaded = try_cluster_backups(&backups_query);
            let loading = query_is_loading(&backups_query);
            let backups = loaded.unwrap_or_default();
            let body: Element = if backups.is_empty() {
                rect()
                    .vertical()
                    .width(Size::fill())
                    .cross_align(Alignment::Center)
                    .spacing(8.)
                    .padding(Gaps::new_symmetric(30., 12.))
                    .child(
                        Icon::new(IconType::ClockRewind)
                            .size(24.)
                            .color(colors::fg_secondary()),
                    )
                    .child(
                        label()
                            .text(t(if loading {
                                "modula.cluster.worlds.backups.loading"
                            } else {
                                "modula.cluster.worlds.backups.empty"
                            }))
                            .font_size(text_size(12.))
                            .color(colors::fg_secondary()),
                    )
                    .into_element()
            } else {
                let rows = backups
                    .iter()
                    .map(|backup| {
                        let restore_world = backup.world.clone();
                        let restore_file = backup.file_name.clone();
                        let open_path = backup.path.clone();
                        let delete_world_name = backup.world.clone();
                        let delete_file = backup.file_name.clone();
                        let restore_dispatch = dispatch.clone();
                        rect()
                            .horizontal()
                            .width(Size::fill())
                            .cross_align(Alignment::Center)
                            .spacing(12.)
                            .padding(Gaps::new(10., 12., 10., 12.))
                            .corner_radius(rounded(8.))
                            .background(colors::component_bg())
                            .border(border_all_color(1., colors::component_border()))
                            .child(icon_box(IconType::ClockRewind, 34.))
                            .child(
                                rect()
                                    .vertical()
                                    .width(Size::flex(1.0))
                                    .spacing(3.)
                                    .child(
                                        label()
                                            .text(backup.world.clone())
                                            .font_size(text_size(14.))
                                            .font_weight(FontWeight::SEMI_BOLD)
                                            .max_lines(1)
                                            .text_overflow(TextOverflow::Ellipsis)
                                            .width(Size::fill())
                                            .color(colors::fg_primary()),
                                    )
                                    .child(
                                        label()
                                            .text(format!(
                                                "{} \u{b7} {}",
                                                fmt_date(backup.created),
                                                format_size(backup.size_bytes)
                                            ))
                                            .font_size(text_size(11.))
                                            .max_lines(1)
                                            .text_overflow(TextOverflow::Ellipsis)
                                            .width(Size::fill())
                                            .color(colors::fg_secondary()),
                                    ),
                            )
                            .child(
                                Button::new()
                                    .secondary()
                                    .small()
                                    .on_press(move |_| {
                                        if in_use {
                                            notify_in_use(
                                                &restore_dispatch,
                                                t("modula.cluster.worlds.backups.in_use"),
                                            );
                                        } else {
                                            pending_restore.set(Some((
                                                restore_world.clone(),
                                                restore_file.clone(),
                                            )));
                                        }
                                    })
                                    .child(Icon::new(IconType::ClockRewind).size(14.))
                                    .text(t("modula.cluster.worlds.backups.restore"))
                                    .into_element(),
                            )
                            .child(
                                Button::new()
                                    .ghost()
                                    .icon()
                                    .tooltip(t("modula.cluster.worlds.backups.open"))
                                    .on_press(move |_| {
                                        crate::platform::open_path(&open_path.to_string_lossy())
                                    })
                                    .child(Icon::new(IconType::Folder).size(16.))
                                    .into_element(),
                            )
                            .child(
                                Button::new()
                                    .ghost()
                                    .icon()
                                    .tooltip(t("modula.common.delete"))
                                    .on_press(move |_| {
                                        pending_backup_delete.set(Some((
                                            delete_world_name.clone(),
                                            delete_file.clone(),
                                        )));
                                    })
                                    .child(Icon::new(IconType::Trash01).size(16.))
                                    .into_element(),
                            )
                            .into_element()
                    })
                    .collect::<Vec<_>>();
                ScrollArea::new()
                    .width(Size::fill())
                    .max_height(Size::px(360.))
                    .spacing(8.)
                    .scrollbar_gutter(true)
                    .children(rows)
                    .into_element()
            };

            OverlayPopup::new()
                .on_close(move |()| backups_open.set(false))
                .child(
                    rect()
                        .width(Size::window_percent(100.))
                        .height(Size::window_percent(100.))
                        .center()
                        .on_pointer_press(move |_| backups_open.set(false))
                        .child(
                            rect()
                                .vertical()
                                .width(Size::px(640.))
                                .max_width(Size::window_percent(90.))
                                .spacing(12.)
                                .padding(Gaps::new_all(20.))
                                .corner_radius(rounded(14.))
                                .background(colors::page_elevated())
                                .border(border_all_color(1., colors::component_border()))
                                .on_pointer_press(|e: Event<PointerEventData>| e.stop_propagation())
                                .child(
                                    rect()
                                        .horizontal()
                                        .width(Size::fill())
                                        .content(Content::Flex)
                                        .cross_align(Alignment::Center)
                                        .spacing(10.)
                                        .child(
                                            label()
                                                .text(t("modula.cluster.worlds.backups.title"))
                                                .width(Size::flex(1.0))
                                                .font_size(text_size(16.))
                                                .font_weight(FontWeight::SEMI_BOLD)
                                                .color(colors::fg_strong()),
                                        )
                                        .child(
                                            Button::new()
                                                .ghost()
                                                .icon()
                                                .tooltip(t("modula.common.close"))
                                                .on_press(move |_| backups_open.set(false))
                                                .child(Icon::new(IconType::X).size(18.)),
                                        ),
                                )
                                .child(
                                    label()
                                        .text(t("modula.cluster.worlds.backups.subtitle"))
                                        .font_size(text_size(12.))
                                        .color(colors::fg_secondary()),
                                )
                                .child(body),
                        ),
                )
                .into_element()
        });

        cluster_content()
            .child(toolbar_panel(None, controls))
            .child(content_box(
                worlds.len(),
                card_layout,
                WORLD_ROWS,
                row,
                empty,
                shared
                    .then(|| t("modula.cluster.worlds.shared_notice").to_string())
                    .into_iter()
                    .collect(),
            ))
            .maybe_child(menu_overlay)
            .maybe_child(confirm_overlay)
            .maybe_child(restore_overlay)
            .maybe_child(backup_delete_overlay)
            .maybe_child(backups_overlay)
            .into_element()
    }
}

#[derive(PartialEq)]
struct WorldCard {
    cluster_id: i64,
    info: WorldInfo,
    layout: CardLayout,
    on_press: Option<EventHandler<()>>,
    on_context: EventHandler<(f32, f32)>,
}

impl Component for WorldCard {
    fn render(&self) -> impl IntoElement {
        let mut hovered = use_state(|| false);
        let info = &self.info;
        let grid = self.layout == CardLayout::Grid;
        let size = try_world_size(&use_world_size(self.cluster_id, info.folder_name.clone()));

        let icon = card_icon(
            &info
                .icon
                .clone()
                .map_or(CardIcon::Symbol(IconType::Globe01), CardIcon::Image),
            if grid { GRID_ICON } else { LIST_ICON },
        );
        let last_played = tf(
            "modula.cluster.worlds.last_played",
            &[&fmt_date(info.last_played)],
        );
        let on_press = self.on_press.clone();
        let pressable = on_press.is_some();

        let text = if grid {
            rect()
                .vertical()
                .width(Size::flex(1.0))
                .spacing(3.)
                .child(
                    label()
                        .text(info.folder_name.clone())
                        .font_size(text_size(14.))
                        .font_weight(FontWeight::SEMI_BOLD)
                        .max_lines(1)
                        .text_overflow(TextOverflow::Ellipsis)
                        .width(Size::fill())
                        .color(colors::fg_strong()),
                )
                .child(meta_text(
                    match size {
                        Some(size) => format!("{last_played} \u{b7} {}", format_size(size)),
                        None => last_played.clone(),
                    },
                    colors::fg_primary().with_a(127),
                ))
        } else {
            rect()
                .vertical()
                .width(Size::flex(1.0))
                .spacing(3.)
                .child(
                    label()
                        .text(info.folder_name.clone())
                        .font_size(text_size(15.))
                        .font_weight(FontWeight::MEDIUM)
                        .max_lines(1)
                        .text_overflow(TextOverflow::Ellipsis)
                        .width(Size::fill())
                        .color(colors::fg_primary()),
                )
                .child(
                    label()
                        .text(last_played)
                        .font_size(text_size(11.))
                        .max_lines(1)
                        .text_overflow(TextOverflow::Ellipsis)
                        .width(Size::fill())
                        .color(colors::fg_secondary()),
                )
        };

        let hovering = *hovered.read();
        let card = rect()
            .horizontal()
            .width(Size::fill())
            .cross_align(Alignment::Center)
            .content(Content::Flex)
            .maybe(pressable, |el| el.cursor(CursorIcon::Pointer))
            .on_press(move |_| {
                if let Some(handler) = &on_press {
                    handler.call(());
                }
            })
            .on_secondary_down(on_secondary(Some(self.on_context.clone())));

        if grid {
            card.height(Size::px(WORLD_ROWS.grid))
                .spacing(11.)
                .padding(Gaps::new_all(GRID_PAD))
                .corner_radius(rounded(6.))
                .background(if hovering {
                    colors::component_bg_hover()
                } else {
                    colors::component_bg()
                })
                .border(border_all_color(
                    1.,
                    if hovering {
                        colors::component_border_hover()
                    } else {
                        colors::component_border()
                    },
                ))
                .overflow(Overflow::Clip)
                .on_pointer_enter(move |_| hovered.set(true))
                .on_pointer_leave(move |_| hovered.set(false))
                .child(icon)
                .child(text)
                .child(kebab_button(self.on_context.clone()))
        } else {
            card.height(Size::px(WORLD_ROWS.list))
                .spacing(12.)
                .padding(Gaps::new_all(LIST_PAD))
                .corner_radius(rounded(8.))
                .background(colors::card())
                .child(icon)
                .child(text)
                .child(meta_size(size.unwrap_or_default()))
                .child(kebab_button(self.on_context.clone()))
        }
    }
}
