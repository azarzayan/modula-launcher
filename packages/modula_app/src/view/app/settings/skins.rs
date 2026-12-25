//! Settings → Skins: read-only view of the linked Modula account's active skin and gallery.
//! Usernames and skins are managed on the Modula website; the launcher only mirrors them.

use bytes::Bytes;
use freya::prelude::*;
use freya::radio::{RadioStation, use_radio_station};
use modula_services::website_skin::{
    self, SkinEntry, SkinGallery, WebsiteSession, WebsiteSkinError,
};

use super::{section_header, settings_page};
use crate::Route;
use crate::components::{
    Button, Icon, IconType, LinkCardVariant, ModulaAccountLinkCard, PlayerModel,
};
use crate::hooks::{loaded_image, use_cached_image};
use crate::i18n::{t, tf};
use crate::layout::SearchItem;
use crate::platform;
use crate::state::{AppChannel, AppState};
use crate::theme::{colors, rounded, text_size};
use crate::ui::border_all_color;

/// Same framing as the accounts hero so the two pages read as one family
const MODEL_WIDTH_PX: f32 = 160.;
const MODEL_HEIGHT_PX: f32 = 264.;
const TILE_WIDTH_PX: f32 = 156.;
const TILE_PREVIEW_HEIGHT_PX: f32 = 164.;
const SKIN_EDGE: u32 = 256;

/// Every piece of page state in one `Copy` bundle so async tasks can own a snapshot of the handles.
#[derive(Clone, Copy)]
struct SkinStates {
    /// Where the active skin is republished for the launcher's player previews
    station: RadioStation<AppState, AppChannel>,
    session: State<Option<WebsiteSession>>,
    session_loaded: State<bool>,
    gallery: State<Option<SkinGallery>>,
    gallery_loading: State<bool>,
    gallery_error: State<Option<String>>,
    /// One-off line above the link card (unlinked, or the reason the session was dropped)
    notice: State<Option<String>>,
    /// Scope of the Skins page, so its tasks outlive the pressed button but not the page
    scope: ScopeId,
}

fn use_skin_states() -> SkinStates {
    SkinStates {
        scope: current_scope_id(),
        station: use_radio_station::<AppState, AppChannel>(),
        session: use_state(|| None),
        session_loaded: use_state(|| false),
        gallery: use_state(|| None),
        gallery_loading: use_state(|| false),
        gallery_error: use_state(|| None),
        notice: use_state(|| None),
    }
}

#[derive(PartialEq)]
pub struct SettingsSkins;

impl Component for SettingsSkins {
    fn render(&self) -> impl IntoElement {
        let st = use_skin_states();

        use_hook(move || {
            reload_session(st);
        });

        let loaded = *st.session_loaded.read();
        let session = (*st.session.read()).clone();
        let notice = (*st.notice.read()).clone();

        let Some(session) = session.filter(|_| loaded) else {
            let on_linked: EventHandler<()> = EventHandler::new(move |()| {
                let mut st = st;
                st.notice.set(None);
                reload_session(st);
            });
            return settings_page()
                .child(section_header(t("modula.settings.skins.section.account")))
                .maybe_child(
                    notice.map(|text| message_line(IconType::InfoCircle, text, colors::brand())),
                )
                .child(if loaded {
                    ModulaAccountLinkCard::new(LinkCardVariant::Settings)
                        .on_linked(on_linked)
                        .into_element()
                } else {
                    loading_card()
                })
                .into_element();
        };

        let gallery = (*st.gallery.read()).clone();

        settings_page()
            .child(section_header(t("modula.settings.skins.section.account")))
            .child(account_card(&session, st))
            .child(section_header(t("modula.settings.skins.section.skin")))
            .child(hero(gallery.as_ref()))
            .child(section_header(t("modula.settings.skins.section.gallery")))
            .child(gallery_section(st, gallery.as_ref()))
            .into_element()
    }
}

// ---------------------------------------------------------------------------
// Actions
// ---------------------------------------------------------------------------

fn session_lost(err: &WebsiteSkinError) -> bool {
    matches!(
        err,
        WebsiteSkinError::NotLinked | WebsiteSkinError::SessionExpired
    )
}

fn error_text(err: &WebsiteSkinError) -> String {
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

/// Spawns a task owned by the Skins page. Press handlers run in the pressed button's scope,
/// and that button unmounts as soon as the state change re-renders the panel, so plain
/// `spawn` would cancel the task right away. The page scope keeps it alive across those
/// re-renders and cancels it (before its states are dropped) when the user leaves the page.
fn spawn_page(scope: ScopeId, future: impl std::future::Future<Output = ()> + 'static) {
    spawn_in_scope(future, scope);
}

/// Reads the stored website session again and loads the gallery when linked.
fn reload_session(st: SkinStates) {
    let mut st = st;
    spawn_page(st.scope, async move {
        let session = website_skin::load_session().await;
        let linked = session.is_some();
        st.session.set(session);
        st.session_loaded.set(true);
        if linked {
            load_gallery(st);
        } else {
            st.gallery.set(None);
            st.gallery_loading.set(false);
            st.gallery_error.set(None);
        }
    });
}

/// The stored session is gone (rejected by the website): forget it and the mirrored Modula
/// account so every page falls back to the connect card.
fn drop_session(mut st: SkinStates, err: &WebsiteSkinError) {
    crate::modula_skin::clear(st.station);
    st.session.set(None);
    st.gallery.set(None);
    st.gallery_loading.set(false);
    st.gallery_error.set(None);
    st.notice.set(Some(error_text(err)));
    spawn_page(st.scope, async move {
        crate::modula_link::discard_session().await;
    });
}

fn load_gallery(st: SkinStates) {
    let mut st = st;
    if *st.gallery_loading.peek() {
        return;
    }
    st.gallery_loading.set(true);
    st.gallery_error.set(None);
    spawn_page(st.scope, async move {
        let result = website_skin::fetch_gallery().await;
        st.gallery_loading.set(false);
        match result {
            Ok(gallery) => {
                crate::modula_skin::publish(st.station, Some(&gallery));
                st.gallery.set(Some(gallery));
            }
            Err(err) if session_lost(&err) => drop_session(st, &err),
            Err(err) => st.gallery_error.set(Some(error_text(&err))),
        }
    });
}

fn unlink_account(st: SkinStates) {
    let mut st = st;
    crate::modula_skin::clear(st.station);
    st.session.set(None);
    st.gallery.set(None);
    st.gallery_loading.set(false);
    st.gallery_error.set(None);
    st.notice.set(Some(
        t("modula.settings.skins.account.unlinked_notice").to_string(),
    ));
    // Keeps running after the linked view (and its buttons) unmount: page scope, not the button's.
    spawn_page(st.scope, async move {
        crate::modula_link::unlink(st.station).await;
    });
}

// ---------------------------------------------------------------------------
// Small helpers
// ---------------------------------------------------------------------------

fn non_empty(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
}

fn model_label(entry: &SkinEntry) -> String {
    if entry.is_slim() {
        t("modula.settings.skins.gallery.model_slim").to_string()
    } else {
        t("modula.settings.skins.gallery.model_classic").to_string()
    }
}

fn added_text(created_at: &str) -> String {
    let date = chrono::DateTime::parse_from_rfc3339(created_at)
        .map(|parsed| parsed.format("%b %d, %Y").to_string())
        .unwrap_or_else(|_| created_at.chars().take(10).collect());
    tf("modula.settings.skins.gallery.added_on", &[&date])
}

fn loading_card() -> Element {
    rect()
        .horizontal()
        .width(Size::fill())
        .center()
        .spacing(8.)
        .padding(Gaps::new_all(28.))
        .corner_radius(rounded(12.))
        .background(colors::page_elevated())
        .child(
            Icon::new(IconType::Loading02)
                .size(15.)
                .color(colors::fg_secondary()),
        )
        .child(
            label()
                .text(t("modula.settings.skins.session.loading"))
                .font_size(text_size(12.5))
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

// ---------------------------------------------------------------------------
// Account card
// ---------------------------------------------------------------------------

fn account_card(session: &WebsiteSession, st: SkinStates) -> Element {
    let username = non_empty(session.username.as_deref());
    let display = non_empty(session.display_name.as_deref());
    let email = non_empty(session.email.as_deref());
    let title = display
        .clone()
        .or_else(|| username.clone())
        .or_else(|| email.clone())
        .unwrap_or_else(|| t("modula.settings.skins.account.unknown").to_string());
    let subtitle = match (&username, &email) {
        (Some(username), Some(email)) => format!("@{username} · {email}"),
        (Some(username), None) => format!("@{username}"),
        (None, Some(email)) => email.clone(),
        (None, None) => t("modula.settings.skins.account.linked").to_string(),
    };

    rect()
        .horizontal()
        .width(Size::fill())
        .content(Content::Flex)
        .cross_align(Alignment::Center)
        .spacing(14.)
        .padding(Gaps::new_all(14.))
        .corner_radius(rounded(12.))
        .background(colors::page_elevated())
        .child(
            rect()
                .width(Size::px(36.))
                .height(Size::px(36.))
                .center()
                .corner_radius(rounded(10.))
                .background(colors::component_bg())
                .border(border_all_color(1., colors::component_border()))
                .child(Icon::new(IconType::FaceSmile).size(18.).color(colors::brand())),
        )
        .child(
            rect()
                .vertical()
                .width(Size::flex(1.0))
                .spacing(2.)
                .child(
                    label()
                        .text(title)
                        .font_size(text_size(15.))
                        .font_weight(FontWeight::MEDIUM)
                        .max_lines(1)
                        .text_overflow(TextOverflow::Ellipsis)
                        .color(colors::fg_primary()),
                )
                .child(
                    label()
                        .text(subtitle)
                        .font_size(text_size(11.5))
                        .max_lines(1)
                        .text_overflow(TextOverflow::Ellipsis)
                        .color(colors::fg_secondary()),
                )
                .child(
                    label()
                        .text(t("modula.settings.skins.account.unlink_hint"))
                        .font_size(text_size(11.))
                        .color(colors::fg_secondary()),
                ),
        )
        .child(
            rect()
                .horizontal()
                .content(Content::wrap_spacing(8.))
                .spacing(8.)
                .child(
                    Button::new()
                        .primary()
                        .small()
                        .on_press(move |_| platform::open_url(&crate::modula_link::manage_url()))
                        .child(Icon::new(IconType::LinkExternal01).size(14.))
                        .text(t("modula.settings.skins.account.manage")),
                )
                .child(
                    Button::new()
                        .secondary()
                        .small()
                        .on_press(move |_| unlink_account(st))
                        .child(Icon::new(IconType::LogOut01).size(14.))
                        .text(t("modula.settings.skins.account.unlink")),
                ),
        )
        .into_element()
}

// ---------------------------------------------------------------------------
// Skin preview
// ---------------------------------------------------------------------------

#[derive(Clone, PartialEq)]
enum PreviewSource {
    Remote(String),
    Data(String),
}

/// The 3D player preview fed either by the cached image host or a base64 data URL.
#[derive(PartialEq)]
struct SkinPreview {
    source: PreviewSource,
    slim: bool,
    draggable: bool,
}

impl SkinPreview {
    fn entry(entry: &SkinEntry) -> Self {
        let source = if entry.skin_url.starts_with("data:") {
            PreviewSource::Data(entry.skin_url.clone())
        } else {
            PreviewSource::Remote(entry.skin_url.clone())
        };
        Self {
            source,
            slim: entry.is_slim(),
            draggable: false,
        }
    }

    fn draggable(mut self, draggable: bool) -> Self {
        self.draggable = draggable;
        self
    }
}

impl Component for SkinPreview {
    fn render(&self) -> impl IntoElement {
        let http_url = match &self.source {
            PreviewSource::Remote(url)
                if url.starts_with("https://") || url.starts_with("http://") =>
            {
                Some(url.clone())
            }
            _ => None,
        };
        let query = use_cached_image(http_url.clone(), SKIN_EDGE);
        let fetched = loaded_image(http_url.as_deref(), &query).map(|(_, bytes)| bytes);
        let bytes: Option<Bytes> = match &self.source {
            PreviewSource::Remote(_) => fetched,
            PreviewSource::Data(url) => website_skin::decode_data_url(url),
        };
        let draggable = self.draggable;
        let missing = bytes.is_none();

        rect()
            .width(Size::fill())
            .height(Size::fill())
            .center()
            .maybe_child(bytes.map(|bytes| {
                PlayerModel::new("")
                    .skin(Some((bytes, self.slim)))
                    .draggable(draggable)
                    .width(Size::fill())
                    .height(Size::fill())
                    .into_element()
            }))
            .maybe_child(missing.then(|| {
                Icon::new(IconType::FaceSmile)
                    .size(28.)
                    .color(colors::fg_secondary())
            }))
            .into_element()
    }
}

// ---------------------------------------------------------------------------
// Hero: active skin (read-only)
// ---------------------------------------------------------------------------

fn hero(gallery: Option<&SkinGallery>) -> Element {
    let active = gallery.and_then(SkinGallery::active).cloned();

    let preview: Element = match &active {
        Some(entry) => SkinPreview::entry(entry).draggable(true).into_element(),
        None => Icon::new(IconType::FaceSmile)
            .size(28.)
            .color(colors::fg_secondary())
            .into_element(),
    };

    rect()
        .horizontal()
        .width(Size::fill())
        .content(Content::Flex)
        .cross_align(Alignment::Start)
        .spacing(16.)
        .padding(Gaps::new_all(16.))
        .corner_radius(rounded(12.))
        .background(colors::page_elevated())
        .child(
            rect()
                .vertical()
                .cross_align(Alignment::Center)
                .spacing(6.)
                .child(
                    rect()
                        .width(Size::px(MODEL_WIDTH_PX))
                        .height(Size::px(MODEL_HEIGHT_PX))
                        .center()
                        .overflow(Overflow::Clip)
                        .corner_radius(rounded(12.))
                        .background(colors::component_bg())
                        .border(border_all_color(1., colors::component_border()))
                        .child(preview),
                )
                .maybe_child(active.is_some().then(|| {
                    label()
                        .text(t("modula.settings.skins.hero.drag_to_rotate"))
                        .font_size(text_size(10.))
                        .color(colors::fg_secondary())
                })),
        )
        .child(
            rect()
                .vertical()
                .width(Size::flex(1.0))
                .spacing(14.)
                .child(hero_info(active.as_ref())),
        )
        .into_element()
}

fn hero_info(active: Option<&SkinEntry>) -> Element {
    let (title, subtitle) = match active {
        Some(entry) => (model_label(entry), added_text(&entry.created_at)),
        None => (
            t("modula.settings.skins.hero.no_skin").to_string(),
            t("modula.settings.skins.hero.no_skin_hint").to_string(),
        ),
    };

    rect()
        .vertical()
        .width(Size::fill())
        .spacing(3.)
        .child(
            label()
                .text(t("modula.settings.skins.hero.active_skin"))
                .font_size(text_size(11.))
                .font_weight(FontWeight::MEDIUM)
                .color(colors::fg_secondary()),
        )
        .child(
            label()
                .text(title)
                .font_size(text_size(22.))
                .font_weight(FontWeight::SEMI_BOLD)
                .max_lines(1)
                .text_overflow(TextOverflow::Ellipsis)
                .color(colors::fg_primary()),
        )
        .child(
            label()
                .text(subtitle)
                .font_size(text_size(12.))
                .color(colors::fg_secondary()),
        )
        .into_element()
}

// ---------------------------------------------------------------------------
// Gallery (read-only)
// ---------------------------------------------------------------------------

fn gallery_section(st: SkinStates, gallery: Option<&SkinGallery>) -> Element {
    let error = (*st.gallery_error.read()).clone();
    let loading = *st.gallery_loading.read();

    let mut children: Vec<Element> = Vec::new();
    if let Some(error) = error {
        children.push(retry_line(error, st, loading));
    }
    match gallery {
        Some(gallery) if !gallery.skins.is_empty() => {
            let active_id = gallery.active().map(|entry| entry.skin_id.clone());
            let tiles: Vec<Element> = gallery
                .skins
                .iter()
                .map(|entry| {
                    gallery_tile(
                        entry.clone(),
                        active_id.as_deref() == Some(entry.skin_id.as_str()),
                    )
                })
                .collect();
            children.push(
                rect()
                    .horizontal()
                    .width(Size::fill())
                    .content(Content::wrap_spacing(12.))
                    .spacing(12.)
                    .children(tiles)
                    .into_element(),
            );
        }
        Some(_) => children.push(gallery_empty()),
        None => children.push(small_status()),
    }

    rect()
        .vertical()
        .width(Size::fill())
        .spacing(10.)
        .children(children)
        .into_element()
}

fn retry_line(error: String, st: SkinStates, loading: bool) -> Element {
    rect()
        .horizontal()
        .width(Size::fill())
        .content(Content::Flex)
        .cross_align(Alignment::Center)
        .spacing(10.)
        .padding(Gaps::new_symmetric(10., 12.))
        .corner_radius(rounded(10.))
        .background(colors::danger().with_a(24))
        .border(border_all_color(1., colors::danger().with_a(80)))
        .child(
            Icon::new(IconType::AlertTriangle)
                .size(14.)
                .color(colors::danger()),
        )
        .child(
            label()
                .text(error)
                .font_size(text_size(12.))
                .width(Size::flex(1.0))
                .color(colors::fg_primary()),
        )
        .child(
            Button::new()
                .secondary()
                .small()
                .enabled(!loading)
                .on_press(move |_| load_gallery(st))
                .child(Icon::new(IconType::RefreshCw01).size(13.))
                .text(t("modula.settings.skins.gallery.retry")),
        )
        .into_element()
}

fn small_status() -> Element {
    rect()
        .horizontal()
        .width(Size::fill())
        .center()
        .spacing(8.)
        .padding(Gaps::new_symmetric(20., 14.))
        .corner_radius(rounded(12.))
        .background(colors::page_elevated())
        .child(
            Icon::new(IconType::Loading02)
                .size(15.)
                .color(colors::fg_secondary()),
        )
        .child(
            label()
                .text(t("modula.settings.skins.gallery.loading"))
                .font_size(text_size(12.5))
                .color(colors::fg_secondary()),
        )
        .into_element()
}

fn gallery_empty() -> Element {
    rect()
        .vertical()
        .width(Size::fill())
        .center()
        .padding(Gaps::new_all(26.))
        .spacing(6.)
        .corner_radius(rounded(12.))
        .background(colors::page_elevated())
        .border(border_all_color(1., colors::component_border()))
        .child(
            Icon::new(IconType::FaceSmile)
                .size(28.)
                .color(colors::fg_secondary()),
        )
        .child(
            label()
                .text(t("modula.settings.skins.gallery.empty_title"))
                .font_size(text_size(14.))
                .font_weight(FontWeight::MEDIUM)
                .color(colors::fg_primary()),
        )
        .child(
            label()
                .text(t("modula.settings.skins.gallery.empty_body"))
                .font_size(text_size(11.5))
                .color(colors::fg_secondary()),
        )
        .into_element()
}

fn gallery_tile(entry: SkinEntry, is_active: bool) -> Element {
    rect()
        .vertical()
        .width(Size::px(TILE_WIDTH_PX))
        .corner_radius(rounded(12.))
        .overflow(Overflow::Clip)
        .background(colors::page_elevated())
        .border(border_all_color(
            1.,
            if is_active {
                colors::brand()
            } else {
                colors::component_border()
            },
        ))
        .child(
            rect()
                .width(Size::fill())
                .height(Size::px(TILE_PREVIEW_HEIGHT_PX))
                .center()
                .overflow(Overflow::Clip)
                .background(colors::component_bg())
                .child(SkinPreview::entry(&entry)),
        )
        .child(
            rect()
                .vertical()
                .width(Size::fill())
                .padding(Gaps::new_all(10.))
                .spacing(6.)
                .child(
                    rect()
                        .horizontal()
                        .width(Size::fill())
                        .cross_align(Alignment::Center)
                        .spacing(6.)
                        .child(
                            label()
                                .text(model_label(&entry))
                                .font_size(text_size(13.))
                                .font_weight(FontWeight::MEDIUM)
                                .color(colors::fg_primary()),
                        )
                        .maybe_child(is_active.then(active_badge)),
                )
                .child(
                    label()
                        .text(added_text(&entry.created_at))
                        .font_size(text_size(10.5))
                        .max_lines(1)
                        .color(colors::fg_secondary()),
                ),
        )
        .into_element()
}

fn active_badge() -> impl IntoElement {
    rect()
        .horizontal()
        .cross_align(Alignment::Center)
        .spacing(3.)
        .padding(Gaps::new_symmetric(2., 6.))
        .corner_radius(rounded(999.))
        .border(border_all_color(1., colors::brand()))
        .background(colors::component_bg())
        .child(
            Icon::new(IconType::CheckCircle)
                .size(10.)
                .color(colors::brand()),
        )
        .child(
            label()
                .text(t("modula.settings.skins.gallery.active"))
                .font_size(text_size(9.5))
                .font_weight(FontWeight::MEDIUM)
                .color(colors::brand()),
        )
}

inventory::submit! {
    SearchItem {
        id: "nav.skins",
        icon: IconType::FaceSmile,
        title: "modula.layout.settings.tab.skins",
        description: "modula.layout.search.nav.skins.description",
        keywords: &["skin", "skins", "skin studio", "gallery", "modula account", "link"],
        route: Route::SettingsSkins {},
    }
}
