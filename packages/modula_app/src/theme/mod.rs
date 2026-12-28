use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use bytes::Bytes;
use freya::prelude::*;
use serde::{Deserialize, Serialize};

use crate::AppAssets;
use colors::Palette;

pub mod colors;

pub const NAVBAR_HEIGHT_PX: f32 = 80.;
pub const APP_TOPBAR_HEIGHT_PX: f32 = 42.;
pub const APP_DOCK_WIDTH_PX: f32 = 62.;
pub const HOME_PADDING_PX: f32 = 48.;
pub const DEFAULT_FONT: &str = "Poppins";
pub const MALAYALAM_FONT: &str = "Noto Sans Malayalam UI";
pub const MONO_FONT: &str = "JetBrains Mono";
pub const MINECRAFT_FONT: &str = "Minecraft";
const PIXEL_BOOST_MAX: f32 = 2.5;
const PIXEL_BOOST_END: f32 = 17.;
const PIXEL_BOOST_RANGE: f32 = 8.;

const BUILTIN_THEMES: [&str; 8] = [
    "dark",
    "light",
    "minecraft-dark",
    "minecraft-light",
    "noel-dark",
    "noel-light",
    "newyear-dark",
    "newyear-light",
];

thread_local! {
    static THEMES: RefCell<Vec<Rc<Theme>>> =
        RefCell::new(load_themes().into_iter().map(Rc::new).collect());
    static SCALE_FACTOR: Cell<f32> = const { Cell::new(1.) };
}

#[derive(Clone, PartialEq, Deserialize, Serialize)]
pub struct Theme {
    #[serde(skip)]
    pub id: String,
    pub name: String,
    #[serde(default = "default_radius_scale")]
    pub radius_scale: f32,
    #[serde(default = "default_font")]
    pub font: String,
    #[serde(default = "default_mono_font")]
    pub mono_font: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pixel_font_size: Option<f32>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pixel_icons: bool,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub font_files: BTreeMap<String, Vec<PathBuf>>,
    pub colors: Palette,
    #[serde(skip)]
    dir: Option<PathBuf>,
}

fn default_radius_scale() -> f32 {
    1.
}

fn default_font() -> String {
    DEFAULT_FONT.to_string()
}

fn default_mono_font() -> String {
    MONO_FONT.to_string()
}

impl Theme {
    pub fn is_builtin(&self) -> bool {
        self.dir.is_none()
    }
}

pub fn themes() -> Vec<Rc<Theme>> {
    THEMES.with_borrow(Clone::clone)
}

pub const SYSTEM_THEME: &str = "system";

pub fn system_theme_id(dark: &str) -> String {
    format!("{SYSTEM_THEME}:{dark}")
}

pub fn family_name(name: &str) -> String {
    name.split_whitespace()
        .filter(|word| !matches!(*word, "Dark" | "Light"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// The built-in PolyGlass pair ships under two unrelated names (Obsidian and Daylight), so
/// the family name can't pair it; its ids always mirror each other
fn builtin_sibling(id: &str) -> Option<&'static str> {
    match id {
        "dark" => Some("light"),
        "light" => Some("dark"),
        _ => None,
    }
}

/// Pair identity is by name for every family except the PolyGlass pair, which goes by id
fn paired_with(theme: &Theme, other: &Theme) -> bool {
    if other.colors.light == theme.colors.light {
        return false;
    }
    match builtin_sibling(&theme.id) {
        Some(sibling) => other.id == sibling,
        None => family_name(&other.name) == family_name(&theme.name),
    }
}

pub fn counterpart(id: &str) -> Option<String> {
    THEMES.with_borrow(|themes| {
        let theme = themes.iter().find(|theme| theme.id == id)?;
        themes
            .iter()
            .find(|other| paired_with(theme, other))
            .map(|other| other.id.clone())
    })
}

/// The built-in Christmas pair, which gets the festive ambience painted behind the launcher
pub fn is_noel(id: &str) -> bool {
    matches!(
        id.strip_prefix(SYSTEM_THEME)
            .and_then(|rest| rest.strip_prefix(':'))
            .unwrap_or(id),
        "noel-dark" | "noel-light"
    )
}

/// The built-in New Year pair, which gets the fireworks harbour painted behind the launcher
pub fn is_newyear(id: &str) -> bool {
    matches!(
        id.strip_prefix(SYSTEM_THEME)
            .and_then(|rest| rest.strip_prefix(':'))
            .unwrap_or(id),
        "newyear-dark" | "newyear-light"
    )
}

pub fn light_variant(dark: &str) -> Option<String> {
    counterpart(dark).filter(|_| !resolve_theme(dark).colors.light)
}

pub fn system_pair(id: &str) -> Option<(String, String)> {
    let dark = match id {
        SYSTEM_THEME => modula_core::settings::default_theme(),
        id => id.strip_prefix(SYSTEM_THEME)?.strip_prefix(':')?,
    };
    Some((dark.to_string(), light_variant(dark)?))
}

pub fn system_aware(id: &str, system_dark: bool) -> String {
    match system_pair(id) {
        Some((dark, _)) if system_dark => dark,
        Some((_, light)) => light,
        None => id.to_string(),
    }
}

pub fn theme_display_name(id: &str) -> String {
    match system_pair(id) {
        Some((dark, _)) => format!("{} System", family_name(&resolve_theme(&dark).name)),
        None => resolve_theme(id).name.clone(),
    }
}

/// Whether an ID names an installed theme or a complete system pair.
pub fn is_known(id: &str) -> bool {
    let id = system_pair(id).map_or_else(|| id.to_string(), |(dark, _)| dark);
    THEMES.with_borrow(|themes| themes.iter().any(|theme| theme.id == id))
}

pub fn resolve_theme(id: &str) -> Rc<Theme> {
    let id = match id {
        "amoled" | "grey" => "dark",
        "white" => "light",
        id => id,
    };
    THEMES.with_borrow(|themes| {
        themes
            .iter()
            .find(|theme| theme.id == id)
            // Unknown or empty ids land on the seasonal default, then PolyGlass
            .or_else(|| {
                themes
                    .iter()
                    .find(|theme| theme.id == modula_core::settings::default_theme())
            })
            .unwrap_or(&themes[0])
            .clone()
    })
}

fn unique(base: &str, sep: char, taken: impl Fn(&str) -> bool) -> String {
    (1..)
        .map(|n| match n {
            1 => base.to_string(),
            n => format!("{base}{sep}{n}"),
        })
        .find(|candidate| !taken(candidate))
        .unwrap_or_default()
}

/// Theme names end in Dark or Light; `family_name` strips that back off
pub fn variant_name(family: &str, light: bool) -> String {
    let variant = if light { "Light" } else { "Dark" };
    format!("{family} {variant}").trim().to_string()
}

/// Whether a family name is in use by any theme outside `except`
pub fn family_taken(family: &str, except: &[&str]) -> bool {
    THEMES.with_borrow(|themes| {
        themes
            .iter()
            .any(|theme| !except.contains(&theme.id.as_str()) && family_name(&theme.name) == family)
    })
}

/// The dark and light variants of the family `id` belongs to, dark first
pub fn family_variants(id: &str) -> Vec<Rc<Theme>> {
    let theme = resolve_theme(id);
    let mut family: Vec<_> = counterpart(&theme.id)
        .map(|other| resolve_theme(&other))
        .into_iter()
        .chain([theme])
        .collect();
    family.sort_by_key(|theme| theme.colors.light);
    family
}

/// Writes a theme variant to its own file; a theme without a file gets a fresh id from its name
pub async fn save_theme(mut theme: Theme) -> anyhow::Result<String> {
    let dir = modula_common::paths::themes_dir()?;

    if theme.is_builtin() {
        let slug: String = theme
            .name
            .to_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        let slug = slug.trim_matches('-');
        let base = if slug.is_empty() { "custom" } else { slug };
        theme.id = unique(base, '-', |id| {
            THEMES.with_borrow(|themes| themes.iter().any(|t| t.id == id))
        });
        theme.dir = Some(dir.clone());
    }

    let json = serde_json::to_vec_pretty(&theme)?;
    modula_io::create_dir_all(&dir).await?;
    modula_io::write(dir.join(format!("{}.json", theme.id)), json).await?;

    let id = theme.id.clone();
    THEMES.with_borrow_mut(
        |themes| match themes.iter_mut().find(|existing| existing.id == id) {
            Some(existing) => *existing = Rc::new(theme),
            None => themes.push(Rc::new(theme)),
        },
    );
    colors::refresh_active();
    Ok(id)
}

/// Saves `variants` as a new family under a free name based on `family`; returns the dark id
async fn add_family(variants: Vec<Theme>, family: &str) -> anyhow::Result<String> {
    let family = unique(family.trim(), ' ', |name| family_taken(name, &[]));
    let mut dark = None;
    for mut theme in variants {
        theme.name = variant_name(&family, theme.colors.light);
        theme.dir = None;
        let light = theme.colors.light;
        let id = save_theme(theme).await?;
        if !light {
            dark = Some(id);
        }
    }
    reload();
    dark.ok_or_else(|| anyhow::anyhow!("theme has no dark variant"))
}

/// Copies the family `id` belongs to into a new custom family named after `family`
pub async fn copy_family(id: &str, family: &str) -> anyhow::Result<String> {
    let variants = family_variants(id)
        .iter()
        .map(|theme| (**theme).clone())
        .collect();
    add_family(variants, family).await
}

pub async fn duplicate_theme(id: &str) -> anyhow::Result<String> {
    let family = family_name(&resolve_theme(id).name);
    copy_family(id, &format!("{family} Copy")).await
}

/// Writes the whole family (dark then light) as a JSON array
pub async fn export_theme(id: &str, path: &Path) -> anyhow::Result<()> {
    let family: Vec<Theme> = family_variants(id)
        .iter()
        .map(|theme| (**theme).clone())
        .collect();
    modula_io::write(path, serde_json::to_vec_pretty(&family)?).await?;
    Ok(())
}

/// Accepts what `export_theme` writes, or a single variant from older exports
pub fn parse_theme_file(json: &[u8]) -> anyhow::Result<Vec<Theme>> {
    let variants = match serde_json::from_slice::<serde_json::Value>(json)? {
        serde_json::Value::Array(items) => items
            .into_iter()
            .map(serde_json::from_value)
            .collect::<Result<Vec<Theme>, _>>()?,
        value => vec![serde_json::from_value(value)?],
    };
    anyhow::ensure!(
        matches!(variants.as_slice(), [_] | [_, _])
            && variants
                .windows(2)
                .all(|w| w[0].colors.light != w[1].colors.light),
        "a theme file holds one dark and/or one light variant"
    );
    Ok(variants)
}

/// Imports a theme file as a new family, filling in a missing variant; returns the dark id
pub async fn import_theme(path: &Path) -> anyhow::Result<String> {
    let mut variants = parse_theme_file(&modula_io::read(path).await?)?;
    let family = family_name(&variants[0].name);
    let family = if family.is_empty() {
        crate::i18n::t("modula.settings.appearance.theme.new_name").to_string()
    } else {
        family
    };
    if let [only] = variants.as_slice() {
        let light = !only.colors.light;
        let base = THEMES.with_borrow(|themes| builtin_colors(themes.iter().map(|t| &**t), light));
        variants.push(derived_variant(only, base, |_| false));
    }
    add_family(variants, &family).await
}

/// Removes every custom file of the family `id` belongs to
pub async fn delete_theme(id: &str) -> anyhow::Result<()> {
    let dir = modula_common::paths::themes_dir()?;
    for theme in family_variants(id)
        .iter()
        .filter(|theme| !theme.is_builtin())
    {
        let path = dir.join(format!("{}.json", theme.id));
        // A variant derived from a built-in has no file until it is saved
        if path.exists() {
            modula_io::remove_file(path).await?;
        }
    }
    reload();
    Ok(())
}

fn reload() {
    THEMES.set(load_themes().into_iter().map(Rc::new).collect());
    colors::refresh_active();
}

pub fn pixel_font_size_of(family: &str) -> Option<f32> {
    themes()
        .iter()
        .filter(|theme| theme.font == family)
        .find_map(|theme| theme.pixel_font_size)
}

pub fn font_families() -> Vec<String> {
    let mut families: Vec<String> = [DEFAULT_FONT, MONO_FONT, MINECRAFT_FONT]
        .into_iter()
        .map(str::to_string)
        .chain(
            themes()
                .iter()
                .flat_map(|theme| theme.font_files.keys().cloned().collect::<Vec<_>>()),
        )
        .collect();
    families.sort();
    families.dedup();
    families
}

fn parse_theme(id: &str, json: &[u8], dir: Option<&Path>) -> Option<Theme> {
    let mut theme = serde_json::from_slice::<Theme>(json)
        .inspect_err(|err| tracing::error!("Failed to load theme '{id}': {err}"))
        .ok()?;
    theme.id = id.to_string();
    theme.dir = dir.map(Path::to_path_buf);
    Some(theme)
}

fn load_themes() -> Vec<Theme> {
    let mut themes: Vec<Theme> = BUILTIN_THEMES
        .iter()
        .filter_map(|id| {
            let json = AppAssets::get_bytes(&format!("themes/{id}.json"))?;
            parse_theme(id, &json, None)
        })
        .collect();
    assert!(!themes.is_empty(), "built-in themes failed to load");

    let Ok(dir) = modula_common::paths::themes_dir() else {
        return themes;
    };
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return themes;
    };

    let mut custom: Vec<Theme> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .filter_map(|path| {
            let id = path.file_stem()?.to_str()?;
            let json = std::fs::read(&path)
                .inspect_err(|err| tracing::error!("Failed to read theme '{id}': {err}"))
                .ok()?;
            parse_theme(id, &json, Some(&dir))
        })
        .collect();
    custom.sort_by(|a, b| a.name.cmp(&b.name));

    for theme in custom {
        match themes.iter_mut().find(|existing| existing.id == theme.id) {
            Some(existing) => *existing = theme,
            None => themes.push(theme),
        }
    }

    fill_missing_variants(&mut themes);
    themes
}

/// Every family has a dark and a light variant. Older custom themes are a single file, so
/// the missing side is derived in memory from the matching built-in and only written once
/// it is saved from the editor
fn fill_missing_variants(themes: &mut Vec<Theme>) {
    let mut index = 0;
    while index < themes.len() {
        let theme = &themes[index];
        let family = family_name(&theme.name);
        let paired = themes.iter().any(|other| {
            other.colors.light != theme.colors.light && family_name(&other.name) == family
        });
        if !theme.is_builtin() && !paired {
            let base = builtin_colors(themes.iter(), !theme.colors.light);
            let derived = derived_variant(theme, base, |id| themes.iter().any(|t| t.id == id));
            themes.push(derived);
        }
        index += 1;
    }
}

/// The first built-in palette for the light or dark side (PolyGlass)
fn builtin_colors<'a>(mut themes: impl Iterator<Item = &'a Theme>, light: bool) -> Palette {
    themes
        .find(|theme| theme.is_builtin() && theme.colors.light == light)
        .expect("built-in themes cover both sides")
        .colors
}

/// The other variant of `theme`: its fonts and corners with the `base` colors
fn derived_variant(theme: &Theme, base: Palette, taken: impl Fn(&str) -> bool) -> Theme {
    let light = base.light;
    let stem = ["-dark", "-light"]
        .iter()
        .find_map(|suffix| theme.id.strip_suffix(suffix))
        .unwrap_or(&theme.id);
    let suffix = if light { "light" } else { "dark" };
    Theme {
        id: unique(&format!("{stem}-{suffix}"), '-', taken),
        name: variant_name(&family_name(&theme.name), light),
        colors: base,
        ..theme.clone()
    }
}

pub fn font() -> String {
    colors::active_theme().font.clone()
}

pub fn mono_font() -> String {
    colors::active_theme().mono_font.clone()
}

pub fn set_scale_factor(scale: f32) {
    SCALE_FACTOR.set(scale);
}

pub fn text_size(size: f32) -> f32 {
    if !colors::active_theme()
        .pixel_font_size
        .is_some_and(|step| step > 0.)
    {
        return size;
    }
    let t = ((PIXEL_BOOST_END - size) / PIXEL_BOOST_RANGE).clamp(0., 1.);
    size + PIXEL_BOOST_MAX * t * t
}

pub fn pixel_icon(path: &str) -> Option<(String, f32)> {
    if !colors::active_theme().pixel_icons {
        return None;
    }
    let pixel = format!("icons/pixel/{}", path.strip_prefix("icons/")?);
    let svg = AppAssets::get(&pixel)?;
    let view_box = std::str::from_utf8(&svg.data)
        .ok()?
        .split("viewBox=\"")
        .nth(1)?;
    let cells = view_box.split_whitespace().nth(2)?.parse().ok()?;
    Some((pixel, cells))
}

pub fn pixel_icon_size(size: f32, cells: f32) -> f32 {
    let scale = SCALE_FACTOR.get().max(1.);
    (size * scale / cells).round().max(1.) * cells / scale
}

pub fn wordmark(_width: f32, height: f32, color: Color) -> Element {
    label()
        .text("MODULA")
        .font_family(font())
        .font_weight(FontWeight::BOLD)
        .font_size(text_size(height * 0.72))
        .color(color)
        .into_element()
}

pub fn rounded_px(radius: f32) -> f32 {
    radius * colors::active_theme().radius_scale
}

pub fn rounded(radius: f32) -> CornerRadius {
    CornerRadius::new_all(rounded_px(radius))
}

pub fn load_fonts() -> Vec<(Cow<'static, str>, Bytes)> {
    const FONTS: [(&str, &str); 18] = [
        (DEFAULT_FONT, "fonts/Poppins/Poppins-Bold.ttf"),
        (DEFAULT_FONT, "fonts/Poppins/Poppins-BoldItalic.ttf"),
        (DEFAULT_FONT, "fonts/Poppins/Poppins-SemiBold.ttf"),
        (DEFAULT_FONT, "fonts/Poppins/Poppins-SemiBoldItalic.ttf"),
        (DEFAULT_FONT, "fonts/Poppins/Poppins-Medium.ttf"),
        (DEFAULT_FONT, "fonts/Poppins/Poppins-MediumItalic.ttf"),
        (DEFAULT_FONT, "fonts/Poppins/Poppins-Regular.ttf"),
        (DEFAULT_FONT, "fonts/Poppins/Poppins-Italic.ttf"),
        (DEFAULT_FONT, "fonts/Poppins/Poppins-Light.ttf"),
        (DEFAULT_FONT, "fonts/Poppins/Poppins-LightItalic.ttf"),
        (
            MALAYALAM_FONT,
            "fonts/NotoSansMalayalamUI/NotoSansMalayalamUI-Bold.ttf",
        ),
        (
            MALAYALAM_FONT,
            "fonts/NotoSansMalayalamUI/NotoSansMalayalamUI-SemiBold.ttf",
        ),
        (
            MALAYALAM_FONT,
            "fonts/NotoSansMalayalamUI/NotoSansMalayalamUI-Medium.ttf",
        ),
        (
            MALAYALAM_FONT,
            "fonts/NotoSansMalayalamUI/NotoSansMalayalamUI-Regular.ttf",
        ),
        (
            MALAYALAM_FONT,
            "fonts/NotoSansMalayalamUI/NotoSansMalayalamUI-Light.ttf",
        ),
        (MONO_FONT, "fonts/JetBrainsMono/JetBrainsMonoVariable.ttf"),
        (MINECRAFT_FONT, "fonts/Minecraft/Minecraft-Regular.otf"),
        (MINECRAFT_FONT, "fonts/Minecraft/Minecraft-Bold.otf"),
    ];

    let mut fonts: Vec<(Cow<'static, str>, Bytes)> = FONTS
        .iter()
        .filter_map(|&(family, file)| {
            let bytes = AppAssets::get_bytes(file).or_else(|| {
                tracing::error!("Failed to load embedded font '{file}'");
                None
            })?;

            Some((Cow::Borrowed(family), bytes))
        })
        .collect();

    for theme in themes() {
        for (family, files) in &theme.font_files {
            for file in files {
                let Some(path) = theme.dir.as_deref().map(|dir| dir.join(file)) else {
                    continue;
                };
                match std::fs::read(&path) {
                    Ok(bytes) => fonts.push((Cow::Owned(family.clone()), Bytes::from(bytes))),
                    Err(err) => {
                        tracing::error!("Failed to load theme font '{}': {err}", path.display())
                    }
                }
            }
        }
    }

    fonts
}

#[cfg(test)]
mod tests {
    use super::*;

    fn builtin(id: &str) -> Theme {
        let json = AppAssets::get_bytes(&format!("themes/{id}.json")).unwrap();
        parse_theme(id, &json, None).unwrap()
    }

    fn custom(id: &str, name: &str, base: &str) -> Theme {
        Theme {
            id: id.into(),
            name: name.into(),
            radius_scale: 0.5,
            dir: Some(PathBuf::from("themes")),
            ..builtin(base)
        }
    }

    #[test]
    fn single_variant_custom_theme_loads_as_a_family() {
        let mut themes = vec![
            builtin("dark"),
            builtin("light"),
            custom("ocean", "Ocean", "dark"),
            custom("sand-light", "Sand Light", "light"),
        ];
        fill_missing_variants(&mut themes);

        let derived: Vec<_> = themes[4..]
            .iter()
            .map(|t| (t.id.as_str(), t.name.as_str()))
            .collect();
        assert_eq!(
            derived,
            [("ocean-light", "Ocean Light"), ("sand-dark", "Sand Dark")]
        );
        // Colors come from the built-in side, everything else from the original file
        assert!(themes[4].colors == builtin("light").colors && themes[4].radius_scale == 0.5);
        assert!(themes[5].colors == builtin("dark").colors && !themes[5].is_builtin());

        // A complete family gets nothing new
        fill_missing_variants(&mut themes);
        assert_eq!(themes.len(), 6);
    }

    #[test]
    fn modes_resolve_for_a_custom_family() {
        THEMES.with_borrow_mut(|themes| {
            themes.push(Rc::new(custom("test-reef-dark", "Test Reef Dark", "dark")));
            themes.push(Rc::new(custom(
                "test-reef-light",
                "Test Reef Light",
                "light",
            )));
        });
        let system = system_theme_id("test-reef-dark");
        assert_eq!(system_aware(&system, true), "test-reef-dark");
        assert_eq!(system_aware(&system, false), "test-reef-light");
        assert_eq!(
            counterpart("test-reef-light").as_deref(),
            Some("test-reef-dark")
        );
        let family: Vec<_> = family_variants("test-reef-light")
            .iter()
            .map(|t| t.id.clone())
            .collect();
        assert_eq!(family, ["test-reef-dark", "test-reef-light"]);
        assert!(
            family_taken("Test Reef", &[])
                && !family_taken("Test Reef", &["test-reef-dark", "test-reef-light"])
        );
    }

    #[test]
    fn theme_files_must_hold_one_dark_and_or_one_light_variant() {
        let dark = serde_json::to_value(builtin("dark")).unwrap();
        let light = serde_json::to_value(builtin("light")).unwrap();
        let file = |value: serde_json::Value| serde_json::to_vec(&value).unwrap();

        assert_eq!(parse_theme_file(&file(dark.clone())).unwrap().len(), 1);
        assert_eq!(
            parse_theme_file(&file(serde_json::json!([dark, light])))
                .unwrap()
                .len(),
            2
        );
        assert!(parse_theme_file(b"not json").is_err());
        assert!(parse_theme_file(b"{\"name\": \"Broken\"}").is_err());
        assert!(parse_theme_file(b"[]").is_err());
        assert!(parse_theme_file(&file(serde_json::json!([dark, dark]))).is_err());
    }

    #[test]
    fn builtin_polyglass_pair_is_paired_despite_its_two_names() {
        let dark = resolve_theme("dark");
        let light = resolve_theme("light");
        assert_eq!(dark.name, "Modula Obsidian");
        assert_eq!(light.name, "Modula Daylight");
        assert_eq!(counterpart("dark").as_deref(), Some("light"));
        assert_eq!(counterpart("light").as_deref(), Some("dark"));
        assert_eq!(light_variant("light"), None);
        assert_eq!(
            system_pair(&system_theme_id("dark")),
            Some(("dark".to_string(), "light".to_string()))
        );
        let family: Vec<_> = family_variants("light").iter().map(|t| t.id.clone()).collect();
        assert_eq!(family, ["dark", "light"]);
    }

    #[test]
    fn noel_ships_as_a_builtin_dark_light_pair() {
        let dark = resolve_theme("noel-dark");
        let light = resolve_theme("noel-light");
        assert!(dark.is_builtin() && light.is_builtin());
        assert_eq!(dark.name, "Modula Noel Dark");
        assert_eq!(light.name, "Modula Noel Light");
        assert!(!dark.colors.light && light.colors.light);
        assert_eq!(family_name(&dark.name), "Modula Noel");
        assert_eq!(counterpart("noel-dark").as_deref(), Some("noel-light"));
        assert_eq!(counterpart("noel-light").as_deref(), Some("noel-dark"));
        assert_eq!(
            system_pair(&system_theme_id("noel-dark")),
            Some(("noel-dark".to_string(), "noel-light".to_string()))
        );
        let family: Vec<_> = family_variants("noel-light").iter().map(|t| t.id.clone()).collect();
        assert_eq!(family, ["noel-dark", "noel-light"]);
        assert!(is_noel("noel-dark") && is_noel("noel-light") && is_noel("system:noel-dark"));
        assert!(!is_noel("dark") && !is_noel("light") && !is_noel("minecraft-dark"));
        // The Christmas pair keeps the default fonts and rounds its corners a step further
        assert_eq!(dark.font, DEFAULT_FONT);
        assert_eq!(light.mono_font, MONO_FONT);
        assert!(dark.pixel_font_size.is_none() && light.pixel_font_size.is_none());
        assert_eq!(dark.radius_scale, 1.2);
        assert_eq!(light.radius_scale, 1.2);
    }

    #[test]
    fn newyear_ships_as_a_builtin_dark_light_pair() {
        let dark = resolve_theme("newyear-dark");
        let light = resolve_theme("newyear-light");
        assert!(dark.is_builtin() && light.is_builtin());
        assert_eq!(dark.name, "Modula New Year Dark");
        assert_eq!(light.name, "Modula New Year Light");
        assert!(!dark.colors.light && light.colors.light);
        assert_eq!(family_name(&dark.name), "Modula New Year");
        assert_eq!(counterpart("newyear-dark").as_deref(), Some("newyear-light"));
        assert_eq!(counterpart("newyear-light").as_deref(), Some("newyear-dark"));
        assert_eq!(
            system_pair(&system_theme_id("newyear-dark")),
            Some(("newyear-dark".to_string(), "newyear-light".to_string()))
        );
        let family: Vec<_> = family_variants("newyear-light")
            .iter()
            .map(|t| t.id.clone())
            .collect();
        assert_eq!(family, ["newyear-dark", "newyear-light"]);
        assert!(
            is_newyear("newyear-dark")
                && is_newyear("newyear-light")
                && is_newyear("system:newyear-dark")
        );
        assert!(!is_newyear("dark") && !is_newyear("noel-dark") && !is_noel("newyear-dark"));
        // The New Year pair keeps the default fonts and rounds its corners a step further
        assert_eq!(dark.font, DEFAULT_FONT);
        assert_eq!(light.mono_font, MONO_FONT);
        assert!(dark.pixel_font_size.is_none() && light.pixel_font_size.is_none());
        assert_eq!(dark.radius_scale, 1.2);
        assert_eq!(light.radius_scale, 1.2);
    }

    #[test]
    fn builtin_style_families_all_have_a_light_counterpart() {
        let mut families: Vec<_> = themes()
            .into_iter()
            .filter(|theme| theme.is_builtin() && !theme.colors.light)
            .map(|theme| (theme.id.clone(), light_variant(&theme.id)))
            .collect();
        families.sort();
        assert_eq!(
            families,
            [
                ("dark".to_string(), Some("light".to_string())),
                (
                    "minecraft-dark".to_string(),
                    Some("minecraft-light".to_string())
                ),
                ("newyear-dark".to_string(), Some("newyear-light".to_string())),
                ("noel-dark".to_string(), Some("noel-light".to_string())),
            ]
        );
    }

    #[test]
    fn embedded_fonts_including_malayalam_ui_load_validly_in_skia() {
        let fonts = load_fonts();
        let malayalam_count = fonts
            .iter()
            .filter(|(family, _)| family == MALAYALAM_FONT)
            .count();
        assert_eq!(malayalam_count, 5);

        let mgr = freya::engine::prelude::FontMgr::new();
        for (family, bytes) in &fonts {
            assert!(
                mgr.new_from_bytes(bytes, None).is_some(),
                "embedded font for family '{family}' failed to decode in Skia"
            );
        }
    }
}
