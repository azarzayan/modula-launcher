use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, RwLock};

use freya::prelude::State;
use modula_net::RequestClient;
use tokio::sync::watch;

use crate::i18n;
use crate::launcher;

const NAMES: &[(&str, &str, &str)] = &[
    ("ar_SA", "العربية", "Arabic"),
    ("bg_BG", "Български", "Bulgarian"),
    ("cs_CZ", "Čeština", "Czech"),
    ("da_DK", "Dansk", "Danish"),
    ("de_DE", "Deutsch", "German"),
    ("el_GR", "Ελληνικά", "Greek"),
    ("es_ES", "Español (España)", "Spanish (Spain)"),
    ("es_MX", "Español (México)", "Spanish (Mexico)"),
    ("et_EE", "Eesti", "Estonian"),
    ("fi_FI", "Suomi", "Finnish"),
    ("fil_PH", "Filipino", "Filipino"),
    ("fr_FR", "Français", "French"),
    ("he_IL", "עברית", "Hebrew"),
    ("hr_HR", "Hrvatski", "Croatian"),
    ("hu_HU", "Magyar", "Hungarian"),
    ("id_ID", "Bahasa Indonesia", "Indonesian"),
    ("it_IT", "Italiano", "Italian"),
    ("ja_JP", "日本語", "Japanese"),
    ("ko_KR", "한국어", "Korean"),
    ("lt_LT", "Lietuvių", "Lithuanian"),
    ("lv_LV", "Latviešu", "Latvian"),
    ("ml_IN", "മലയാളം", "Malayalam"),
    ("nl_NL", "Nederlands", "Dutch"),
    ("no_NO", "Norsk", "Norwegian"),
    ("pl_PL", "Polski", "Polish"),
    ("pt_BR", "Português (Brasil)", "Portuguese (Brazil)"),
    ("pt_PT", "Português (Portugal)", "Portuguese (Portugal)"),
    ("ro_RO", "Română", "Romanian"),
    ("ru_RU", "Русский", "Russian"),
    ("sk_SK", "Slovenčina", "Slovak"),
    ("sl_SI", "Slovenščina", "Slovenian"),
    ("sr_SP", "Српски", "Serbian"),
    ("sv_SE", "Svenska", "Swedish"),
    ("th_TH", "ไทย", "Thai"),
    ("tr_TR", "Türkçe", "Turkish"),
    ("uk_UA", "Українська", "Ukrainian"),
    ("vi_VN", "Tiếng Việt", "Vietnamese"),
    ("zh_CN", "简体中文", "Chinese (Simplified)"),
    ("zh_TW", "繁體中文", "Chinese (Traditional)"),
];

const BUNDLED: &[(&str, &str)] = &[("ml_IN", include_str!("../lang/ml_in.json"))];

static WANTED: RwLock<Option<String>> = RwLock::new(None);
static AVAILABLE: LazyLock<RwLock<Vec<String>>> =
    LazyLock::new(|| RwLock::new(merged_available(std::iter::empty::<String>())));
static BUNDLED_COVERAGE: LazyLock<Vec<(&'static str, u32)>> = LazyLock::new(|| {
    let total = i18n::source().len().max(1);
    BUNDLED
        .iter()
        .filter_map(|(code, json)| {
            let table = parse_translations(json.as_bytes())?;
            Some((*code, (table.len() * 100 / total) as u32))
        })
        .collect()
});
static CHANGED: LazyLock<watch::Sender<u64>> = LazyLock::new(|| watch::channel(0).0);

fn bundled_json(code: &str) -> Option<&'static str> {
    BUNDLED
        .iter()
        .find(|(known, _)| known.eq_ignore_ascii_case(code))
        .map(|(_, json)| *json)
}

fn bundled_coverage(code: &str) -> Option<u32> {
    BUNDLED_COVERAGE
        .iter()
        .find(|(known, _)| known.eq_ignore_ascii_case(code))
        .map(|(_, pct)| *pct)
}

fn merged_available(remote: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut languages: Vec<String> = BUNDLED
        .iter()
        .map(|(code, _)| (*code).to_string())
        .collect();
    for code in remote {
        if !languages
            .iter()
            .any(|existing| existing.eq_ignore_ascii_case(&code))
        {
            languages.push(code);
        }
    }
    languages
}

pub fn bind_revision(revision: State<u32>) {
    i18n::bind_revision(revision);
}

pub fn subscribe() -> watch::Receiver<u64> {
    CHANGED.subscribe()
}

pub fn available() -> Vec<String> {
    AVAILABLE.read().unwrap_or_else(|e| e.into_inner()).clone()
}

pub fn names(code: Option<&str>) -> (String, String) {
    let Some(code) = code else {
        return ("English".to_string(), "English (US)".to_string());
    };
    NAMES
        .iter()
        .find(|(known, _, _)| known.eq_ignore_ascii_case(code))
        .map_or((code.to_string(), String::new()), |(_, native, english)| {
            (native.to_string(), english.to_string())
        })
}

pub fn choices() -> Vec<Option<String>> {
    std::iter::once(None)
        .chain(available().into_iter().map(Some))
        .collect()
}

pub fn coverage(code: Option<&str>) -> Option<u32> {
    match code {
        None => Some(100),
        Some(code) if WANTED.read().unwrap_or_else(|e| e.into_inner()).as_deref() == Some(code) => {
            i18n::coverage().or_else(|| bundled_coverage(code))
        }
        Some(code) => bundled_coverage(code),
    }
}

pub fn init(language: Option<String>) {
    *AVAILABLE.write().unwrap_or_else(|e| e.into_inner()) = merged_available(std::iter::empty());
    select(language);
}

pub fn select(language: Option<String>) {
    let language = language.filter(|code| valid_code(code));
    {
        let mut wanted = WANTED.write().unwrap_or_else(|e| e.into_inner());
        if *wanted == language {
            return;
        }
        wanted.clone_from(&language);
    }
    install_cached(language.as_deref());
}

pub fn start(_client: RequestClient) {
    // Modula ships bundled translations locally without polling upstream OneClient R2 endpoints.
}

fn notify_changed() {
    CHANGED.send_modify(|revision| *revision = revision.wrapping_add(1));
}

fn install_cached(code: Option<&str>) {
    let table = code.and_then(load_language_table);
    i18n::install(table);
    notify_changed();
    sync_discord_strings();
}

fn load_language_table(code: &str) -> Option<HashMap<String, String>> {
    if let Some(raw) = bundled_json(code)
        && let Some(table) = parse_translations(raw.as_bytes())
    {
        return Some(table);
    }
    newest_cached(code)
        .and_then(|path| std::fs::read(path).ok())
        .and_then(|bytes| parse_translations(&bytes))
}

pub fn sync_discord_strings() {
    let Ok(state) = launcher::state() else {
        return;
    };
    state.discord.set_strings(modula_core::RpcStrings {
        idle_details: i18n::t("modula.discord.presence.idle_details").to_owned(),
        playing_details: i18n::t("modula.discord.presence.playing_details").to_owned(),
        idle_state: i18n::t("modula.discord.presence.idle_state").to_owned(),
        website_button: i18n::t("modula.discord.presence.website_button").to_owned(),
    });
}

fn valid_code(code: &str) -> bool {
    !code.is_empty()
        && code.len() <= 16
        && code
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn cache_dir() -> Option<PathBuf> {
    modula_common::paths::caches_dir()
        .ok()
        .map(|dir| dir.join("translations"))
}

fn parse_translations(bytes: &[u8]) -> Option<HashMap<String, String>> {
    let parsed: serde_json::Map<String, serde_json::Value> = serde_json::from_slice(bytes).ok()?;
    let source = i18n::source();
    let table: HashMap<String, String> = parsed
        .into_iter()
        .filter_map(|(key, value)| {
            let value = value.as_str()?.to_string();
            let english = source.get(&key)?;
            (i18n::arity(english) == i18n::arity(&value)).then_some((key, value))
        })
        .collect();
    (!table.is_empty()).then_some(table)
}

fn release_of(path: &Path) -> Option<u64> {
    path.file_name()?
        .to_str()?
        .strip_suffix(".json")?
        .parse()
        .ok()
}

fn newest_cached(code: &str) -> Option<PathBuf> {
    std::fs::read_dir(cache_dir()?.join(code))
        .ok()?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter_map(|path| release_of(&path).map(|release| (release, path)))
        .max_by_key(|(release, _)| *release)
        .map(|(_, path)| path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translations_drop_unknown_keys_and_wrong_placeholders() {
        let table = parse_translations(
            br#"{
                "modula.common.cancel":"Anuluj",
                "modula.components.package_row.copies":"kopie",
                "modula.not.a.key":"x",
                "modula.actions.migration_import.body":"Skopiowano z %s."
            }"#,
        )
        .unwrap();
        assert_eq!(table.get("modula.common.cancel").unwrap(), "Anuluj");
        assert_eq!(
            table
                .get("modula.actions.migration_import.body")
                .unwrap(),
            "Skopiowano z %s."
        );
        assert!(!table.contains_key("modula.components.package_row.copies"));
        assert!(!table.contains_key("modula.not.a.key"));
    }

    #[test]
    fn bundled_malayalam_parses_all_source_keys_with_valid_placeholders() {
        let raw = bundled_json("ml_IN").expect("ml_IN bundled translation");
        let raw_map: serde_json::Map<String, serde_json::Value> =
            serde_json::from_str(raw).expect("ml_in.json must be valid JSON");
        let source = i18n::source();
        let parsed = parse_translations(raw.as_bytes()).expect("ml_IN translation table");

        assert_eq!(raw_map.len(), source.len());
        assert_eq!(parsed.len(), source.len());

        for (key, english) in source {
            let translated = parsed
                .get(key)
                .unwrap_or_else(|| panic!("missing or arity-mismatched key: {key}"));
            assert!(
                !translated.trim().is_empty(),
                "empty translation for {key}"
            );
            assert_eq!(
                i18n::arity(english),
                i18n::arity(translated),
                "placeholder arity mismatch for {key}"
            );
        }
    }

    #[test]
    fn bundled_malayalam_is_available_and_reported_as_100_percent() {
        assert!(choices().contains(&Some("ml_IN".to_string())));
        assert_eq!(
            names(Some("ml_IN")),
            ("മലയാളം".to_string(), "Malayalam".to_string())
        );
        assert_eq!(coverage(Some("ml_IN")), Some(100));
    }
}
