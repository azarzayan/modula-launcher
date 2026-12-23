use freya::prelude::*;
use freya::router::RouterContext;
use modula_common::domain::GameLoader;
use modula_content::packages::types::{ProjectSummary, SearchSort};
use modula_content::packages::{ContentType, ProviderId};

use super::cards::grid_row;
use super::Installed;
use crate::Route;
use crate::components::{Button, DynamicArt, Icon, IconType, ScrollArea, remote_icon};
use crate::hooks::{
    SearchOverride, project_detail, search_items, use_cached_image, use_package_project,
    use_package_search,
};
use crate::theme::{colors, rounded, text_size};
use crate::ui;
use crate::utils::abbreviate_number;

#[derive(PartialEq)]
pub(super) struct DiscoverHub {
    pub cluster_id: i64,
    pub package_type: String,
    pub pick_cluster: bool,
    pub provider: ProviderId,
    pub content_type: ContentType,
    pub packages: Vec<ProjectSummary>,
    pub all_categories: Vec<String>,
    pub game_versions: Vec<String>,
    pub loaders: Vec<GameLoader>,
    pub selected_categories: State<Vec<String>>,
    pub search_override: Option<SearchOverride>,
    pub installed: std::collections::HashMap<(ProviderId, String), Installed>,
    pub on_browse_all: EventHandler<()>,
}

impl Component for DiscoverHub {
    fn render(&self) -> impl IntoElement {
        let cluster_id = self.cluster_id;
        let package_type = self.package_type.clone();
        let pick_cluster = self.pick_cluster;
        let provider = self.provider;
        let on_browse_all = self.on_browse_all.clone();

        let mut trending_idx = use_state(|| 0usize);
        let mut shot_idx = use_state(|| 0usize);
        let mut refresh_nonce = use_state(|| 0u32);

        let top_four: Vec<ProjectSummary> = self.packages.iter().take(4).cloned().collect();
        if !top_four.is_empty() && *trending_idx.peek() >= top_four.len() {
            trending_idx.set(0);
        }

        let active_item = top_four.get(*trending_idx.read()).cloned();
        let project_id = active_item.as_ref().map(|p| p.id.clone()).unwrap_or_default();
        let detail_query = use_package_project(provider, project_id);
        let detail = project_detail(&detail_query);

        let gallery: Vec<String> = detail
            .as_ref()
            .map(|d| d.gallery.iter().map(|g| g.url.clone()).collect())
            .unwrap_or_default();
        if !gallery.is_empty() && *shot_idx.peek() >= gallery.len() {
            shot_idx.set(0);
        }

        let recent_query = use_package_search(
            provider,
            self.content_type,
            String::new(),
            self.game_versions.clone(),
            self.loaders.clone(),
            Vec::new(),
            SearchSort::Updated,
            None,
            0,
        );
        let _ = *refresh_nonce.read();
        let recent: Vec<ProjectSummary> = search_items(&recent_query).into_iter().take(6).collect();

        let featured_card = match active_item.clone() {
            Some(item) => FeaturedCard {
                item,
                cluster_id,
                package_type: package_type.clone(),
                add_to_cluster: self.content_type == ContentType::Modpack && !pick_cluster,
                on_browse_all: on_browse_all.clone(),
            }
            .into_element(),
            None => rect()
                .width(Size::px(248.))
                .height(Size::fill())
                .corner_radius(rounded(16.))
                .background(ui::glass_surface())
                .border(ui::border_all_color(1., ui::glass_border_color()))
                .center()
                .child(
                    label()
                        .text("Loading featured...")
                        .font_size(text_size(12.5))
                        .color(colors::fg_secondary()),
                )
                .into_element(),
        };

        let gallery_count = gallery.len().max(1);
        let active_hero_url = gallery
            .get(*shot_idx.read())
            .cloned()
            .or_else(|| active_item.as_ref().and_then(|p| p.banner_url.clone()))
            .or_else(|| active_item.as_ref().and_then(|p| p.icon_url.clone()));

        let mut selected_categories = self.selected_categories;

        let categories_strip = category_tiles(&self.all_categories, self.content_type)
            .into_iter()
            .map(|(cat_slug, cat_label, icon)| {
                let slug = cat_slug.to_string();
                CategoryTile {
                    icon,
                    title: cat_label,
                    on_press: EventHandler::new(move |_| {
                        selected_categories.set(vec![slug.clone()]);
                    }),
                }
                .into_element()
            })
            .collect::<Vec<_>>();

        let recent_section = if recent.is_empty() {
            rect().into_element()
        } else {
            let chunk: Vec<ProjectSummary> = recent.into_iter().take(3).collect();
            grid_row(
                chunk,
                cluster_id,
                &package_type,
                &self.installed,
                3,
                self.content_type == ContentType::Modpack && !pick_cluster,
                self.search_override.clone(),
            )
            .into_element()
        };

        rect()
            .horizontal()
            .width(Size::fill())
            .height(Size::flex(1.))
            .content(Content::Flex)
            .spacing(20.)
            .child(featured_card)
            .child(
                ScrollArea::new()
                    .width(Size::flex(1.))
                    .height(Size::fill())
                    .scrollbar_gutter(true)
                    .padding(Gaps::new(0., 8., 16., 0.))
                    .spacing(18.)
                    .child(section_heading(
                        IconType::Rocket02,
                        colors::brand(),
                        "Trending Now",
                        None,
                    ))
                    .child(
                        rect()
                            .horizontal()
                            .width(Size::fill())
                            .height(Size::px(224.))
                            .content(Content::Flex)
                            .padding(Gaps::new_all(10.))
                            .spacing(12.)
                            .corner_radius(rounded(16.))
                            .background(ui::glass_surface())
                            .border(ui::border_all_color(1., ui::glass_border_color()))
                            .child(
                                rect()
                                    .width(Size::percent(60.))
                                    .height(Size::fill())
                                    .corner_radius(rounded(12.))
                                    .overflow(Overflow::Clip)
                                    .background(ui::glass_card())
                                    .child(match active_hero_url {
                                        Some(url) => DynamicArt::for_url(url)
                                            .max_edge(720)
                                            .skeleton(true)
                                            .into_element(),
                                        None => DynamicArt::fallback().into_element(),
                                    })
                                    .child(
                                        rect()
                                            .width(Size::fill())
                                            .height(Size::fill())
                                            .position(Position::new_absolute().top(0.).left(0.))
                                            .background(
                                                LinearGradient::new()
                                                    .stop((Color::from_argb(15, 0, 0, 0), 30.))
                                                    .stop((Color::from_argb(215, 8, 10, 14), 100.)),
                                            ),
                                    )
                                    .child(
                                        rect()
                                            .position(Position::new_absolute().top(10.).right(10.))
                                            .padding(Gaps::new_symmetric(3., 8.))
                                            .corner_radius(rounded(8.))
                                            .background(Color::from_argb(180, 10, 12, 16))
                                            .child(
                                                label()
                                                    .text(format!(
                                                        "{}/{}",
                                                        (*shot_idx.read() + 1).min(gallery_count),
                                                        gallery_count
                                                    ))
                                                    .font_size(text_size(10.5))
                                                    .color(colors::fg_primary()),
                                            ),
                                    )
                                    .maybe_child((gallery.len() > 1).then(|| {
                                        rect()
                                            .width(Size::fill())
                                            .height(Size::fill())
                                            .position(Position::new_absolute().top(0.).left(0.))
                                            .horizontal()
                                            .main_align(Alignment::SpaceBetween)
                                            .cross_align(Alignment::Center)
                                            .padding(Gaps::new_symmetric(0., 8.))
                                            .child(hero_arrow(IconType::ArrowLeft, move |_| {
                                                let cur = *shot_idx.peek();
                                                shot_idx.set(if cur == 0 {
                                                    gallery_count - 1
                                                } else {
                                                    cur - 1
                                                });
                                            }))
                                            .child(hero_arrow(IconType::ArrowRight, move |_| {
                                                let cur = *shot_idx.peek();
                                                shot_idx.set((cur + 1) % gallery_count);
                                            }))
                                            .into_element()
                                    }))
                                    .maybe_child(active_item.as_ref().map(|item| {
                                        let id = item.id.clone();
                                        let prov = item.provider;
                                        let pkg_type = package_type.clone();
                                        let add_to =
                                            self.content_type == ContentType::Modpack && !pick_cluster;
                                        rect()
                                            .position(
                                                Position::new_absolute().bottom(12.).left(14.).right(14.),
                                            )
                                            .vertical()
                                            .spacing(3.)
                                            .cursor(CursorIcon::Pointer)
                                            .on_press(move |_| {
                                                let _ = RouterContext::get().push(Route::BrowserPackage {
                                                    cluster_id,
                                                    package_type: pkg_type.clone(),
                                                    package_id: super::encode_package_id(prov, &id),
                                                    add_to_cluster: add_to,
                                                });
                                            })
                                            .child(
                                                rect()
                                                    .horizontal()
                                                    .cross_align(Alignment::Center)
                                                    .spacing(5.)
                                                    .child(Icon::new(IconType::from(prov)).size(12.))
                                                    .child(
                                                        label()
                                                            .text(match prov {
                                                                ProviderId::Modrinth => "MODRINTH",
                                                                ProviderId::CurseForge => "CURSEFORGE",
                                                                ProviderId::Local => "LOCAL",
                                                            })
                                                            .font_size(text_size(9.5))
                                                            .font_weight(FontWeight::SEMI_BOLD)
                                                            .color(colors::fg_secondary()),
                                                    ),
                                            )
                                            .child(
                                                label()
                                                    .text(item.name.clone())
                                                    .font_size(text_size(17.))
                                                    .font_weight(FontWeight::BOLD)
                                                    .max_lines(1)
                                                    .color(Color::WHITE),
                                            )
                                            .into_element()
                                    })),
                            )
                            .child(
                                rect()
                                    .vertical()
                                    .width(Size::flex(1.))
                                    .height(Size::fill())
                                    .content(Content::Flex)
                                    .spacing(8.)
                                    .child(thumb_grid(top_four, trending_idx, shot_idx))
                                    .child(tag_pills(
                                        active_item
                                            .as_ref()
                                            .map(|i| &i.loaders)
                                            .into_iter()
                                            .flatten()
                                            .map(|l| l.to_string())
                                            .collect(),
                                    )),
                            ),
                    )
                    .child(section_heading(
                        IconType::DotsGrid,
                        colors::brand(),
                        "Browse by Category",
                        None,
                    ))
                    .child(
                        rect()
                            .horizontal()
                            .width(Size::fill())
                            .content(Content::Flex)
                            .spacing(10.)
                            .children(categories_strip),
                    )
                    .child(section_heading(
                        IconType::Cube01,
                        colors::fg_secondary(),
                        "Recently Updated",
                        Some(EventHandler::new(move |_| {
                            let cur = *refresh_nonce.peek();
                            refresh_nonce.set(cur.wrapping_add(1));
                        })),
                    ))
                    .child(recent_section),
            )
    }
}

#[derive(PartialEq)]
struct FeaturedCard {
    item: ProjectSummary,
    cluster_id: i64,
    package_type: String,
    add_to_cluster: bool,
    on_browse_all: EventHandler<()>,
}

impl Component for FeaturedCard {
    fn render(&self) -> impl IntoElement {
        let item = &self.item;
        let icon_query = use_cached_image(item.icon_url.clone(), 256);
        let latest_mc = item
            .game_versions
            .iter()
            .rev()
            .find(|v| !v.is_empty())
            .cloned()
            .unwrap_or_else(|| "Any".to_string());
        let provider_label = match item.provider {
            ProviderId::Modrinth => "MODRINTH",
            ProviderId::CurseForge => "CURSEFORGE",
            ProviderId::Local => "LOCAL",
        };
        let on_browse_all = self.on_browse_all.clone();

        let cid = self.cluster_id;
        let pkg_type = self.package_type.clone();
        let pkg_id = super::encode_package_id(item.provider, &item.id);
        let add_to = self.add_to_cluster;

        rect()
            .vertical()
            .width(Size::px(248.))
            .height(Size::fill())
            .content(Content::Flex)
            .padding(Gaps::new_all(14.))
            .spacing(12.)
            .corner_radius(rounded(16.))
            .background(ui::glass_surface())
            .border(ui::border_all_color(1., ui::glass_border_color()))
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::px(188.))
                    .corner_radius(rounded(12.))
                    .overflow(Overflow::Clip)
                    .background(ui::glass_card())
                    .center()
                    .cursor(CursorIcon::Pointer)
                    .on_press(move |_| {
                        let _ = RouterContext::get().push(Route::BrowserPackage {
                            cluster_id: cid,
                            package_type: pkg_type.clone(),
                            package_id: pkg_id.clone(),
                            add_to_cluster: add_to,
                        });
                    })
                    .child(remote_icon(item.icon_url.as_deref(), &icon_query, 188.))
                    .child(
                        rect()
                            .position(Position::new_absolute().bottom(10.).left(10.))
                            .horizontal()
                            .cross_align(Alignment::Center)
                            .spacing(5.)
                            .padding(Gaps::new_symmetric(4., 8.))
                            .corner_radius(rounded(8.))
                            .background(Color::from_argb(200, 12, 15, 19))
                            .border(ui::border_all_color(1., ui::glass_border_color()))
                            .child(Icon::new(IconType::from(item.provider)).size(12.))
                            .child(
                                label()
                                    .text(provider_label)
                                    .font_size(text_size(9.5))
                                    .font_weight(FontWeight::BOLD)
                                    .color(colors::fg_primary()),
                            ),
                    ),
            )
            .child(
                label()
                    .text(item.name.clone())
                    .font_size(text_size(18.))
                    .font_weight(FontWeight::BOLD)
                    .max_lines(2)
                    .color(colors::fg_primary()),
            )
            .child(
                label()
                    .text(format!("by {}", item.author))
                    .font_size(text_size(12.))
                    .max_lines(1)
                    .color(colors::fg_secondary()),
            )
            .child(
                label()
                    .text(item.summary.clone())
                    .font_size(text_size(12.))
                    .max_lines(4)
                    .color(colors::fg_secondary()),
            )
            .child(
                rect()
                    .horizontal()
                    .width(Size::fill())
                    .content(Content::Flex)
                    .spacing(8.)
                    .child(stat_tile(
                        "DOWNLOADS",
                        abbreviate_number(item.downloads),
                        IconType::Download01,
                    ))
                    .child(stat_tile("MINECRAFT", latest_mc, IconType::Cube01)),
            )
            .child(rect().height(Size::flex(1.)))
            .child(
                Button::new()
                    .primary()
                    .width(Size::fill())
                    .height(Size::px(38.))
                    .text("Browse all")
                    .child(Icon::new(IconType::ArrowRight).size(14.))
                    .on_press(move |_| on_browse_all.call(())),
            )
    }
}

fn stat_tile(caption: &'static str, value: String, icon: IconType) -> Element {
    rect()
        .vertical()
        .width(Size::flex(1.))
        .padding(Gaps::new_symmetric(8., 10.))
        .spacing(4.)
        .corner_radius(rounded(10.))
        .background(ui::glass_card())
        .border(ui::border_all_color(1., ui::glass_border_color()))
        .child(
            label()
                .text(caption)
                .font_size(text_size(9.5))
                .font_weight(FontWeight::SEMI_BOLD)
                .color(colors::fg_secondary()),
        )
        .child(
            rect()
                .horizontal()
                .cross_align(Alignment::Center)
                .spacing(5.)
                .child(Icon::new(icon).size(12.).color(colors::brand()))
                .child(
                    label()
                        .text(value)
                        .font_size(text_size(12.5))
                        .font_weight(FontWeight::BOLD)
                        .max_lines(1)
                        .color(colors::fg_primary()),
                ),
        )
        .into_element()
}

fn thumb_grid(
    items: Vec<ProjectSummary>,
    mut trending_idx: State<usize>,
    mut shot_idx: State<usize>,
) -> Element {
    let thumb = |idx: usize, item: Option<&ProjectSummary>| {
        let active = *trending_idx.read() == idx;
        let url = item.and_then(|p| p.banner_url.clone().or_else(|| p.icon_url.clone()));
        let title = item.map(|p| p.name.clone()).unwrap_or_default();

        rect()
            .width(Size::flex(1.))
            .height(Size::fill())
            .corner_radius(rounded(10.))
            .overflow(Overflow::Clip)
            .background(ui::glass_card())
            .border(ui::border_all_color(
                if active { 2. } else { 1. },
                if active {
                    colors::brand()
                } else {
                    ui::glass_border_color()
                },
            ))
            .cursor(CursorIcon::Pointer)
            .on_press(move |_| {
                trending_idx.set(idx);
                shot_idx.set(0);
            })
            .child(match url {
                Some(u) => DynamicArt::for_url(u).max_edge(320).into_element(),
                None => rect().into_element(),
            })
            .child(
                rect()
                    .position(Position::new_absolute().bottom(4.).left(6.).right(6.))
                    .padding(Gaps::new_symmetric(2., 6.))
                    .corner_radius(rounded(6.))
                    .background(Color::from_argb(175, 8, 10, 14))
                    .child(
                        label()
                            .text(title)
                            .font_size(text_size(10.))
                            .max_lines(1)
                            .color(colors::fg_primary()),
                    ),
            )
            .into_element()
    };

    rect()
        .vertical()
        .width(Size::fill())
        .height(Size::flex(1.))
        .content(Content::Flex)
        .spacing(8.)
        .child(
            rect()
                .horizontal()
                .width(Size::fill())
                .height(Size::flex(1.))
                .content(Content::Flex)
                .spacing(8.)
                .child(thumb(0, items.first()))
                .child(thumb(1, items.get(1))),
        )
        .child(
            rect()
                .horizontal()
                .width(Size::fill())
                .height(Size::flex(1.))
                .content(Content::Flex)
                .spacing(8.)
                .child(thumb(2, items.get(2)))
                .child(thumb(3, items.get(3))),
        )
        .into_element()
}

fn tag_pills(tags: Vec<String>) -> Element {
    rect()
        .horizontal()
        .width(Size::fill())
        .spacing(6.)
        .children(tags.into_iter().take(4).map(|tag| {
            rect()
                .padding(Gaps::new_symmetric(3., 9.))
                .corner_radius(rounded(7.))
                .background(ui::glass_pill())
                .border(ui::border_all_color(1., ui::glass_border_color()))
                .child(
                    label()
                        .text(tag)
                        .font_size(text_size(10.5))
                        .color(colors::fg_secondary()),
                )
                .into_element()
        }))
        .into_element()
}

#[derive(PartialEq)]
struct CategoryTile {
    icon: IconType,
    title: String,
    on_press: EventHandler<()>,
}

impl Component for CategoryTile {
    fn render(&self) -> impl IntoElement {
        let mut hovering = use_state(|| false);
        let on_press = self.on_press.clone();

        rect()
            .vertical()
            .width(Size::flex(1.))
            .height(Size::px(76.))
            .center()
            .spacing(6.)
            .corner_radius(rounded(12.))
            .background(if *hovering.read() {
                colors::brand().with_a(32)
            } else {
                ui::glass_surface()
            })
            .border(ui::border_all_color(
                1.,
                if *hovering.read() {
                    colors::brand().with_a(140)
                } else {
                    ui::glass_border_color()
                },
            ))
            .cursor(CursorIcon::Pointer)
            .on_pointer_over(move |_| hovering.set(true))
            .on_pointer_out(move |_| hovering.set(false))
            .on_press(move |_| on_press.call(()))
            .child(Icon::new(self.icon).size(18.).color(colors::brand()))
            .child(
                label()
                    .text(self.title.clone())
                    .font_size(text_size(11.5))
                    .font_weight(FontWeight::MEDIUM)
                    .max_lines(1)
                    .color(colors::fg_primary()),
            )
    }
}

fn section_heading(
    icon: IconType,
    icon_color: Color,
    title: &'static str,
    on_refresh: Option<EventHandler<()>>,
) -> Element {
    rect()
        .horizontal()
        .width(Size::fill())
        .cross_align(Alignment::Center)
        .main_align(Alignment::SpaceBetween)
        .child(
            rect()
                .horizontal()
                .cross_align(Alignment::Center)
                .spacing(8.)
                .child(Icon::new(icon).size(16.).color(icon_color))
                .child(
                    label()
                        .text(title)
                        .font_size(text_size(15.))
                        .font_weight(FontWeight::BOLD)
                        .color(colors::fg_primary()),
                ),
        )
        .maybe_child(on_refresh.map(|handler| {
            rect()
                .width(Size::px(28.))
                .height(Size::px(28.))
                .corner_radius(rounded(8.))
                .center()
                .cursor(CursorIcon::Pointer)
                .on_press(move |_| handler.call(()))
                .child(
                    Icon::new(IconType::RefreshCw01)
                        .size(14.)
                        .color(colors::fg_secondary()),
                )
                .into_element()
        }))
        .into_element()
}

fn hero_arrow(
    icon: IconType,
    mut on_press: impl FnMut(()) + 'static,
) -> Element {
    rect()
        .width(Size::px(28.))
        .height(Size::px(28.))
        .corner_radius(rounded(14.))
        .background(Color::from_argb(175, 10, 12, 16))
        .border(ui::border_all_color(1., ui::glass_border_color()))
        .center()
        .cursor(CursorIcon::Pointer)
        .on_press(move |_| on_press(()))
        .child(Icon::new(icon).size(13.).color(Color::WHITE))
        .into_element()
}

fn category_tiles(
    available: &[String],
    content_type: ContentType,
) -> Vec<(String, String, IconType)> {
    let presets: &[(&str, &str, IconType)] = match content_type {
        ContentType::Modpack => &[
            ("magic", "Magic", IconType::Announcement01),
            ("adventure", "Adventure", IconType::Rocket02),
            ("vanilla-plus", "Vanilla+", IconType::Brush01),
            ("quests", "Questing", IconType::ClipboardCheck),
            ("technology", "Tech", IconType::Sliders04),
            ("multiplayer", "Multiplayer", IconType::Users01),
        ],
        _ => &[
            ("optimization", "Performance", IconType::Rocket02),
            ("utility", "Utility", IconType::Sliders04),
            ("magic", "Magic", IconType::Announcement01),
            ("adventure", "Worldgen", IconType::Globe01),
            ("decoration", "Decoration", IconType::Colors),
            ("library", "Library", IconType::Cube01),
        ],
    };

    if available.is_empty() {
        return presets
            .iter()
            .map(|(s, l, i)| ((*s).to_string(), (*l).to_string(), *i))
            .collect();
    }

    let mut chosen: Vec<(String, String, IconType)> = presets
        .iter()
        .filter(|(slug, _, _)| available.iter().any(|c| c.eq_ignore_ascii_case(slug)))
        .map(|(s, l, i)| ((*s).to_string(), (*l).to_string(), *i))
        .collect();

    for cat in available {
        if chosen.len() >= 6 {
            break;
        }
        if !chosen.iter().any(|(s, _, _)| s.eq_ignore_ascii_case(cat)) {
            chosen.push((
                cat.clone(),
                crate::utils::capitalize(cat),
                IconType::DotsGrid,
            ));
        }
    }

    chosen.truncate(6);
    chosen
}
