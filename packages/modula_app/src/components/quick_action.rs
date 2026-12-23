use freya::prelude::*;
use freya::router::RouterContext;
use modula_common::search::{MatchScore, SearchQuery};
use modula_core::clusters::Cluster;
use modula_db::models::ClusterId;

use crate::Route;
use crate::components::{
    Icon, IconType, OVERLAY_MAX_LEVEL, OverlayPopup, ScrollArea, TextInput,
    use_create_instance_modal,
};
use crate::hooks::{ActiveClusterState, settled_or_loading, use_clusters};
use crate::layout::SearchItem;
use crate::theme::{colors, rounded, text_size};
use crate::ui;
use crate::utils::default_cluster;

const PALETTE_WIDTH_PX: f32 = 560.;
const MAX_ITEMS: usize = 10;

#[derive(Clone, Copy)]
pub struct QuickActionState(pub State<bool>);

pub fn use_provide_quick_action(open: State<bool>) {
    use_provide_root_context(move || QuickActionState(open));
}

pub fn use_quick_action() -> Option<State<bool>> {
    try_consume_root_context::<QuickActionState>().map(|s| s.0)
}

#[derive(Clone)]
enum QuickEntryKind {
    Cluster(i64),
    Route(Route),
    CreateProfile,
    Setting(Route, &'static str),
}

#[derive(Clone)]
struct QuickEntry {
    icon: IconType,
    title: String,
    subtitle: String,
    badge: &'static str,
    kind: QuickEntryKind,
    score: MatchScore,
}

#[derive(PartialEq)]
pub struct QuickActionModal;

impl Component for QuickActionModal {
    fn render(&self) -> impl IntoElement {
        let Some(open) = use_quick_action() else {
            return rect().into_element();
        };
        if !*open.read() {
            return rect().into_element();
        }

        // Render the stateful body in a dedicated child component so hooks never
        // execute conditionally after an early return when `open` toggles true.
        QuickActionContent { open }.into_element()
    }
}

#[derive(PartialEq)]
struct QuickActionContent {
    open: State<bool>,
}

impl Component for QuickActionContent {
    fn render(&self) -> impl IntoElement {
        let open = self.open;
        let query = use_state(String::new);
        let active_id = try_consume_root_context::<ActiveClusterState>().map(|s| s.0);
        let clusters = settled_or_loading(&use_clusters()).unwrap_or_default();
        let create_modal = use_create_instance_modal();

        QuickActionPopupView {
            open,
            query,
            active_id,
            clusters,
            create_modal,
        }
        .into_element()
    }
}

#[derive(PartialEq)]
struct QuickActionPopupView {
    open: State<bool>,
    query: State<String>,
    active_id: Option<State<Option<ClusterId>>>,
    clusters: Vec<Cluster>,
    create_modal: Option<State<bool>>,
}

impl Component for QuickActionPopupView {
    fn render(&self) -> impl IntoElement {
        let mut open = self.open;
        let query = self.query;
        let active_id = self.active_id;
        let create_modal = self.create_modal;
        let q = SearchQuery::new(&query.read());

        let active = active_id.and_then(|s| *s.read());
        let entries = collect_entries(&q, &self.clusters, active);

        let close = move |_| {
            open.set(false);
        };

        OverlayPopup::new()
            .on_close(move |()| {
                open.set(false);
            })
            .child(
                rect()
                    .width(Size::window_percent(100.))
                    .height(Size::window_percent(100.))
                    .main_align(Alignment::Start)
                    .cross_align(Alignment::Center)
                    .padding(Gaps::new(82., 16., 24., 16.))
                    .on_press(close)
                    .child(
                        rect()
                            .vertical()
                            .width(Size::px(PALETTE_WIDTH_PX))
                            .background(ui::glass_surface())
                            .corner_radius(rounded(14.))
                            .border(ui::border_all_color(1., ui::glass_border_color()))
                            .layer(Layer::OverlayLevel(OVERLAY_MAX_LEVEL))
                            .overflow(Overflow::Clip)
                            .on_press(|e: Event<PressEventData>| e.stop_propagation())
                            .child(
                                rect()
                                    .horizontal()
                                    .width(Size::fill())
                                    .content(Content::Flex)
                                    .cross_align(Alignment::Center)
                                    .padding(Gaps::new_symmetric(10., 14.))
                                    .spacing(10.)
                                    .child(
                                        Icon::new(IconType::SearchMd)
                                            .size(16.)
                                            .color(colors::brand()),
                                    )
                                    .child(
                                        TextInput::new(query)
                                            .width(Size::flex(1.))
                                            .auto_focus(true)
                                            .placeholder("Jump to profile, tool, or setting..."),
                                    )
                                    .child(keycap("Esc")),
                            )
                            .child(
                                rect()
                                    .width(Size::fill())
                                    .height(Size::px(1.))
                                    .background(ui::hairline_color()),
                            )
                            .child(results_list(entries, open, active_id, create_modal)),
                    ),
            )
            .into_element()
    }
}

fn results_list(
    entries: Vec<QuickEntry>,
    mut open: State<bool>,
    active_id: Option<State<Option<ClusterId>>>,
    create_modal: Option<State<bool>>,
) -> impl IntoElement {
    if entries.is_empty() {
        return rect()
            .width(Size::fill())
            .padding(Gaps::new_all(24.))
            .center()
            .child(
                label()
                    .text("No matching profiles, tools, or settings")
                    .font_size(text_size(13.))
                    .color(colors::fg_secondary()),
            )
            .into_element();
    }

    let rows = entries.into_iter().enumerate().map(|(idx, entry)| {
        rect()
            .key(idx as u64)
            .width(Size::fill())
            .child(QuickActionRow {
                entry,
                on_activate: EventHandler::new(move |kind: QuickEntryKind| {
                    open.set(false);
                    match kind {
                        QuickEntryKind::Cluster(cluster_id) => {
                            if let Some(mut active) = active_id {
                                active.set(Some(cluster_id));
                            }
                            let _ = RouterContext::get()
                                .push(Route::ClusterOverview { cluster_id });
                        }
                        QuickEntryKind::Route(route) => {
                            let _ = RouterContext::get().push(route);
                        }
                        QuickEntryKind::CreateProfile => {
                            if let Some(mut modal) = create_modal {
                                modal.set(true);
                            }
                        }
                        QuickEntryKind::Setting(route, id) => {
                            crate::layout::set_pending_setting_focus(id);
                            let _ = RouterContext::get().push(route);
                        }
                    }
                }),
            })
            .into_element()
    });

    ScrollArea::new()
        .width(Size::fill())
        .height(Size::px(340.))
        .padding(Gaps::new_all(8.))
        .spacing(4.)
        .children(rows)
        .into_element()
}

#[derive(PartialEq)]
struct QuickActionRow {
    entry: QuickEntry,
    on_activate: EventHandler<QuickEntryKind>,
}

impl PartialEq for QuickEntry {
    fn eq(&self, other: &Self) -> bool {
        self.title == other.title
            && self.subtitle == other.subtitle
            && self.badge == other.badge
    }
}

impl Component for QuickActionRow {
    fn render(&self) -> impl IntoElement {
        let mut hovering = use_state(|| false);
        let kind = self.entry.kind.clone();
        let on_activate = self.on_activate.clone();

        rect()
            .horizontal()
            .width(Size::fill())
            .content(Content::Flex)
            .cross_align(Alignment::Center)
            .padding(Gaps::new_symmetric(9., 12.))
            .spacing(10.)
            .corner_radius(rounded(10.))
            .background(if *hovering.read() {
                colors::brand().with_a(32)
            } else {
                Color::TRANSPARENT
            })
            .maybe(*hovering.read(), |el| {
                el.border(ui::border_all_color(1., colors::brand().with_a(110)))
            })
            .cursor(CursorIcon::Pointer)
            .on_pointer_over(move |_| hovering.set(true))
            .on_pointer_out(move |_| hovering.set(false))
            .on_press(move |_| on_activate.call(kind.clone()))
            .child(
                rect()
                    .width(Size::px(30.))
                    .height(Size::px(30.))
                    .corner_radius(rounded(8.))
                    .background(colors::brand().with_a(28))
                    .center()
                    .child(
                        Icon::new(self.entry.icon)
                            .size(16.)
                            .color(colors::brand()),
                    ),
            )
            .child(
                rect()
                    .vertical()
                    .width(Size::flex(1.))
                    .spacing(1.)
                    .child(
                        label()
                            .text(self.entry.title.clone())
                            .font_size(text_size(13.))
                            .font_weight(FontWeight::MEDIUM)
                            .max_lines(1)
                            .color(colors::fg_primary()),
                    )
                    .child(
                        label()
                            .text(self.entry.subtitle.clone())
                            .font_size(text_size(11.))
                            .max_lines(1)
                            .color(colors::fg_secondary()),
                    ),
            )
            .child(keycap(self.entry.badge))
    }
}

fn collect_entries(
    query: &SearchQuery,
    clusters: &[Cluster],
    active: Option<i64>,
) -> Vec<QuickEntry> {
    let mut out = Vec::new();

    for c in clusters {
        let subtitle = format!("Minecraft {} · {}", c.mc_version, c.mc_loader);
        let score = if query.is_empty() {
            MatchScore::NEUTRAL
        } else {
            let Some(score) = query.best_score([
                c.name.as_str(),
                c.mc_version.as_str(),
                "profile",
                "instance",
            ]) else {
                continue;
            };
            score
        };
        out.push(QuickEntry {
            icon: IconType::Cube01,
            title: c.name.clone(),
            subtitle,
            badge: "Profile",
            kind: QuickEntryKind::Cluster(c.id),
            score,
        });
    }

    let browse_route = match default_cluster(clusters.to_vec(), active) {
        Some(c) => Route::Browser {
            cluster_id: c.id,
            package_type: "modpack".to_string(),
            pick_cluster: true,
        },
        None => Route::Clusters {},
    };

    let nav_items = [
        (
            IconType::DotsGrid,
            "Discover Mods & Modpacks",
            "Browse trending Modrinth and CurseForge projects",
            "Discover",
            QuickEntryKind::Route(browse_route),
        ),
        (
            IconType::Sliders04,
            "SmartTune Engine",
            "Hardware-tuned JVM GC & Minecraft options presets",
            "Tool",
            QuickEntryKind::Route(Route::SmartTune {}),
        ),
        (
            IconType::Terminal,
            "Crash & Telemetry Diagnostics",
            "Inspect crash signatures, Java runtime & fixes",
            "Tool",
            QuickEntryKind::Route(Route::Diagnostics {}),
        ),
        (
            IconType::LayersThree01,
            "All Profiles",
            "Manage every Minecraft instance in your library",
            "Library",
            QuickEntryKind::Route(Route::Clusters {}),
        ),
        (
            IconType::Plus,
            "Create New Profile",
            "Set up a new vanilla, Fabric, Forge, or NeoForge instance",
            "Action",
            QuickEntryKind::CreateProfile,
        ),
        (
            IconType::Settings02,
            "Global Settings",
            "Launcher, Java, Storage, Appearance, and Accounts",
            "Settings",
            QuickEntryKind::Route(Route::SettingsLauncher {}),
        ),
    ];

    for (icon, title, subtitle, badge, kind) in nav_items {
        let score = if query.is_empty() {
            MatchScore::NEUTRAL
        } else {
            let Some(score) = query.best_score([title, subtitle, badge]) else {
                continue;
            };
            score
        };
        out.push(QuickEntry {
            icon,
            title: title.to_string(),
            subtitle: subtitle.to_string(),
            badge,
            kind,
            score,
        });
    }

    if !query.is_empty() {
        for item in inventory::iter::<SearchItem> {
            let title = crate::i18n::t(item.title);
            let description = crate::i18n::t(item.description);
            if let Some(score) = query.best_score([title, description, "setting"]) {
                out.push(QuickEntry {
                    icon: item.icon,
                    title: title.to_string(),
                    subtitle: description.to_string(),
                    badge: "Setting",
                    kind: QuickEntryKind::Setting(item.route.clone(), item.id),
                    score,
                });
            }
        }
        out.sort_by_key(|entry| std::cmp::Reverse(entry.score));
    }

    out.truncate(MAX_ITEMS);
    out
}

pub(crate) fn keycap(text: &str) -> Element {
    rect()
        .padding(Gaps::new_symmetric(3., 7.))
        .corner_radius(rounded(6.))
        .background(ui::glass_pill())
        .border(ui::border_all_color(1., ui::glass_border_color()))
        .child(
            label()
                .text(text.to_string())
                .font_size(text_size(10.))
                .font_weight(FontWeight::MEDIUM)
                .color(colors::fg_secondary()),
        )
        .into_element()
}

#[cfg(test)]
mod tests {
    use freya_testing::prelude::*;

    use super::*;
    use crate::hooks::{OverlayClaims, use_provide_overlay_claims};

    #[test]
    fn quick_action_modal_opens_searches_and_closes_without_panic() {
        fn app() -> Element {
            use_provide_overlay_claims();
            rect()
                .width(Size::fill())
                .height(Size::fill())
                .child(QuickActionModal)
                .into_element()
        }

        let (mut test, mut open) = TestingRunner::new(
            app,
            (960., 700.).into(),
            |runner| {
                let open = runner.provide_root_context(|| QuickActionState(State::create(false))).0;
                runner.provide_root_context(|| ActiveClusterState(State::create(None)));
                runner.provide_root_context(OverlayClaims::default);
                open
            },
            1.,
        );

        for _ in 0..3 {
            test.sync_and_update();
        }

        // Open Quick Action (previously panicked here due to hooks after early return).
        open.set(true);
        for _ in 0..4 {
            test.sync_and_update();
        }
        assert!(
            test.find(|_, el| {
                Label::try_downcast(el)
                    .is_some_and(|l| l.text.contains("SmartTune Engine"))
                    .then_some(())
            })
            .is_some(),
            "expected Quick Action entries to render when opened"
        );

        // Typing filters across static items and inventory SearchItem settings without panicking.
        test.write_text("launcher");
        for _ in 0..4 {
            test.sync_and_update();
        }
        assert!(
            test.find(|_, el| {
                Label::try_downcast(el)
                    .is_some_and(|l| l.text.contains("Global Settings"))
                    .then_some(())
            })
            .is_some(),
            "expected filtered Global Settings entry when typing"
        );

        // Close and re-open cleanly without hook-order issues or stale text.
        open.set(false);
        for _ in 0..3 {
            test.sync_and_update();
        }
        open.set(true);
        for _ in 0..4 {
            test.sync_and_update();
        }
        assert!(
            test.find(|_, el| {
                Label::try_downcast(el)
                    .is_some_and(|l| l.text.contains("All Profiles"))
                    .then_some(())
            })
            .is_some(),
            "expected Quick Action entries to render cleanly on reopen"
        );
    }
}
