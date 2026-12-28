use std::collections::BTreeMap;
use std::path::PathBuf;

use chrono::{Local, NaiveDate};
use serde::{Deserialize, Serialize};

use modula_cluster::GameSettingsProfile;

#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ViewLayout {
    #[default]
    Grid,
    List,
}

#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum LaunchBehaviour {
    #[default]
    HideWhilePlaying,
    MinimizeWhilePlaying,
    KeepVisible,
    CloseLauncher,
}

impl LaunchBehaviour {
    pub const ALL: [Self; 4] = [
        Self::HideWhilePlaying,
        Self::MinimizeWhilePlaying,
        Self::KeepVisible,
        Self::CloseLauncher,
    ];

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::HideWhilePlaying => "Hide to system tray",
            Self::MinimizeWhilePlaying => "Minimize while playing",
            Self::KeepVisible => "Keep visible",
            Self::CloseLauncher => "Close completely",
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum LauncherBackground {
    #[default]
    GodRays,
    Starfield,
    Starship,
    EarthBlaze,
}

impl LauncherBackground {
    pub const ALL: [Self; 4] = [
        Self::GodRays,
        Self::Starfield,
        Self::Starship,
        Self::EarthBlaze,
    ];

    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Self::GodRays => "god_rays",
            Self::Starfield => "starfield",
            Self::Starship => "starship",
            Self::EarthBlaze => "earth_blaze",
        }
    }

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::GodRays => "God Rays",
            Self::Starfield => "Starfield",
            Self::Starship => "Starship",
            Self::EarthBlaze => "Earth Blaze",
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq, Default)]
#[serde(default)]
pub struct ViewState {
    pub layout: ViewLayout,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sort: Option<String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub filters: BTreeMap<String, String>,
}

pub const CURRENT_SETTINGS_VERSION: u32 = 8;

/// Last local calendar day Modula New Year is the seasonal default. From the next day the
/// launcher returns to Modula Obsidian (PolyGlass dark) as its default theme
pub const NEWYEAR_DEFAULT_LAST_DAY: (i32, u32, u32) = (2027, 1, 3);

/// Whether Modula New Year is still the seasonal default on the given local calendar day
pub fn newyear_season_active_on(day: NaiveDate) -> bool {
    let (year, month, day_of_month) = NEWYEAR_DEFAULT_LAST_DAY;
    let last_day = NaiveDate::from_ymd_opt(year, month, day_of_month)
        .expect("valid New Year last day");
    day <= last_day
}

pub fn newyear_season_active() -> bool {
    newyear_season_active_on(Local::now().date_naive())
}

/// Theme new installs and fallbacks start on for the given local calendar day: Modula New
/// Year through 3 January 2027, Modula Obsidian afterwards
pub fn default_theme_on(day: NaiveDate) -> &'static str {
    if newyear_season_active_on(day) {
        "newyear-dark"
    } else {
        "dark"
    }
}

pub fn default_theme() -> &'static str {
    default_theme_on(Local::now().date_naive())
}

const LEGACY_DEFAULT_MEM_MAX: u32 = 4096;

/// Newest game log lines kept in memory for the live log view, `0` keeps the
/// whole session. The full log is always on disk either way
pub const DEFAULT_LIVE_LOG_LINES: usize = 20_000;

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct LauncherSettings {
    pub settings_version: u32,
    pub log_debug: bool,
    pub auto_update: bool,
    pub crash_reporting: bool,
    pub discord_enabled: bool,
    pub max_concurrent_requests: usize,
    pub global_game_settings: GameSettingsProfile,
    pub allow_parallel_running_clusters: bool,
    pub launch_behaviour: LaunchBehaviour,
    pub open_game_log_on_launch: bool,
    pub live_log_lines: usize,
    pub run_in_background: bool,
    pub show_tray_icon: bool,
    pub dynamic_background_enabled: bool,
    pub launcher_background: LauncherBackground,
    pub launcher_background_moving: bool,
    pub start_maximized: bool,
    /// Windows only: `None` detects whether the GPU needs the frame-style workaround,
    /// `Some(true)`/`Some(false)` forces it on or off
    pub window_frame_fix: Option<bool>,
    pub animations_enabled: bool,
    pub theme: String,
    pub accent_color: Option<String>,
    pub language: Option<String>,
    pub view_states: BTreeMap<String, ViewState>,
    pub seen_onboarding: bool,
    /// Set while a profile follows the seasonal New Year default, so it can return to the
    /// regular PolyGlass default (Modula Obsidian / Modula Daylight) once the season ends
    #[serde(default)]
    pub newyear_default_pending_revert: bool,
    pub skip_microsoft_java: bool,
    pub microsoft_java_migrated: bool,
    pub accepted_tos_version: u32,
    pub accepted_privacy_version: u32,
    pub declined_tos: bool,
    pub seen_versions: Vec<String>,
    pub seen_changelog_version: Option<String>,
    pub dismissed_announcement: Option<String>,
    pub acknowledged_disable_warnings: Vec<String>,
    pub pending_release_migrations: Vec<String>,
    pub modrinth_api_key: Option<String>,
    pub curseforge_api_key: Option<String>,
    pub custom_api_endpoint: Option<String>,
    pub custom_meta_url_base: Option<String>,
    pub custom_plus_endpoint: Option<String>,
    pub nightly_bundles: bool,
    pub data_dir: Option<PathBuf>,
    pub previous_data_dir: Option<PathBuf>,
}

impl LauncherSettings {
    pub fn view_state(&self, key: &str) -> ViewState {
        self.view_states.get(key).cloned().unwrap_or_default()
    }

    pub fn set_view_state(&mut self, key: impl Into<String>, state: ViewState) {
        self.view_states.insert(key.into(), state);
    }
}

impl LauncherSettings {
    /// Brings a file written by an older launcher up to the current defaults
    pub fn migrate(&mut self) {
        self.migrate_on(Local::now().date_naive());
    }

    /// Date-injected migration so the seasonal default can be tested on any calendar day
    pub fn migrate_on(&mut self, today: NaiveDate) {
        if self.settings_version < 2 {
            // Had no toggle so a saved `false` was never the user's choice
            // dedicated clusters plus one shared cluster may now run together
            self.allow_parallel_running_clusters = true;
        }
        if self.settings_version < 3 {
            self.forget_stored_default_memory(modula_common::default_mem_max());
        }
        if self.settings_version < 5 {
            if matches!(
                self.launch_behaviour,
                LaunchBehaviour::KeepVisible | LaunchBehaviour::MinimizeWhilePlaying
            ) {
                self.launch_behaviour = LaunchBehaviour::HideWhilePlaying;
            }
            self.open_game_log_on_launch = false;
        }
        if self.settings_version < 6 {
            // The Christmas build defaulted to Modula Noel, so profiles still on the old
            // default PolyGlass family followed that default. Other themes were untouched
            let theme = match self.theme.as_str() {
                "dark" | "amoled" | "grey" => Some("noel-dark"),
                "light" | "white" => Some("noel-light"),
                "system" | "system:dark" => Some("system:noel-dark"),
                _ => None,
            };
            if let Some(theme) = theme {
                self.theme = theme.to_string();
            }
        }
        if self.settings_version < 7 {
            // The New Year build defaults to Modula New Year, so profiles still on the
            // default PolyGlass family or on the seasonal Noel default follow it. Other
            // built-in styles (Minecraft) and custom themes are untouched
            let theme = match self.theme.as_str() {
                "dark" | "amoled" | "grey" | "noel-dark" => Some("newyear-dark"),
                "light" | "white" | "noel-light" => Some("newyear-light"),
                "system" | "system:dark" | "system:noel-dark" | "system:noel-light" => {
                    Some("system:newyear-dark")
                }
                _ => None,
            };
            if let Some(theme) = theme {
                self.theme = theme.to_string();
            }
        }
        if self.settings_version < 8 {
            // Remember profiles on the New Year family that came with the seasonal default
            let follows_seasonal_default = matches!(
                self.theme.as_str(),
                "newyear-dark" | "newyear-light" | "system:newyear-dark"
            );
            if follows_seasonal_default {
                self.newyear_default_pending_revert = true;
            }
        }
        // New Year is only the seasonal default: once 3 January is over, profiles that came
        // along with it go back to PolyGlass, Modula Obsidian (dark) or Modula Daylight
        if self.newyear_default_pending_revert && !newyear_season_active_on(today) {
            let theme = match self.theme.as_str() {
                "newyear-dark" => Some("dark"),
                "newyear-light" => Some("light"),
                "system:newyear-dark" => Some("system:dark"),
                _ => None,
            };
            if let Some(theme) = theme {
                self.theme = theme.to_string();
            }
            self.newyear_default_pending_revert = false;
        }
        self.settings_version = CURRENT_SETTINGS_VERSION;
    }

    fn forget_stored_default_memory(&mut self, default_mb: u32) {
        let mem_max = &mut self.global_game_settings.mem_max;
        if matches!(*mem_max, Some(mb) if mb == LEGACY_DEFAULT_MEM_MAX || mb == default_mb) {
            *mem_max = None;
        }
    }
}

impl Default for LauncherSettings {
    fn default() -> Self {
        let today = Local::now().date_naive();
        Self {
            settings_version: CURRENT_SETTINGS_VERSION,
            log_debug: false,
            auto_update: true,
            crash_reporting: true,
            discord_enabled: true,
            max_concurrent_requests: 25,
            global_game_settings: GameSettingsProfile::default_global_profile(),
            allow_parallel_running_clusters: true,
            launch_behaviour: LaunchBehaviour::default(),
            open_game_log_on_launch: false,
            live_log_lines: DEFAULT_LIVE_LOG_LINES,
            // Mac apps stay in the Dock when their window closes
            run_in_background: cfg!(target_os = "macos"),
            show_tray_icon: true,
            dynamic_background_enabled: true,
            launcher_background: LauncherBackground::default(),
            launcher_background_moving: false,
            start_maximized: false,
            window_frame_fix: None,
            animations_enabled: true,
            theme: default_theme_on(today).to_string(),
            accent_color: None,
            language: None,
            view_states: BTreeMap::new(),
            seen_onboarding: false,
            newyear_default_pending_revert: newyear_season_active_on(today),
            skip_microsoft_java: false,
            microsoft_java_migrated: false,
            accepted_tos_version: 0,
            accepted_privacy_version: 0,
            declined_tos: false,
            seen_versions: Vec::new(),
            seen_changelog_version: None,
            dismissed_announcement: None,
            acknowledged_disable_warnings: Vec::new(),
            pending_release_migrations: Vec::new(),
            modrinth_api_key: None,
            curseforge_api_key: None,
            custom_api_endpoint: None,
            custom_meta_url_base: None,
            custom_plus_endpoint: None,
            nightly_bundles: false,
            data_dir: None,
            previous_data_dir: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn migrated(mem_max: Option<u32>, default_mb: u32) -> Option<u32> {
        let mut settings = LauncherSettings::default();
        settings.global_game_settings.mem_max = mem_max;
        settings.forget_stored_default_memory(default_mb);
        settings.global_game_settings.mem_max
    }

    #[test]
    fn only_a_stored_default_heap_is_cleared() {
        assert_eq!(migrated(Some(4096), 3072), None);
        assert_eq!(migrated(Some(3072), 3072), None);
        assert_eq!(migrated(Some(6144), 3072), Some(6144));
    }

    #[test]
    fn launcher_background_defaults_to_god_rays_and_roundtrips() {
        let missing: LauncherSettings = serde_json::from_str("{}").expect("default settings");
        assert_eq!(missing.launcher_background, LauncherBackground::GodRays);
        assert!(!missing.launcher_background_moving);

        let starfield: LauncherSettings =
            serde_json::from_str(r#"{"launcher_background":"starfield","launcher_background_moving":true}"#)
                .expect("starfield deserialize");
        assert_eq!(starfield.launcher_background, LauncherBackground::Starfield);
        assert!(starfield.launcher_background_moving);

        let starship: LauncherSettings =
            serde_json::from_str(r#"{"launcher_background":"starship"}"#)
                .expect("starship deserialize");
        assert_eq!(starship.launcher_background, LauncherBackground::Starship);

        let earth: LauncherSettings =
            serde_json::from_str(r#"{"launcher_background":"earth_blaze"}"#)
                .expect("earth_blaze deserialize");
        assert_eq!(earth.launcher_background, LauncherBackground::EarthBlaze);

        let encoded = serde_json::to_value(&starfield).expect("serialize");
        assert_eq!(encoded["launcher_background"], "starfield");
        assert_eq!(encoded["launcher_background_moving"], true);
    }

    #[test]
    fn hide_to_tray_is_default_and_migrates_older_defaults() {
        assert_eq!(LaunchBehaviour::default(), LaunchBehaviour::HideWhilePlaying);

        let mut legacy = LauncherSettings {
            settings_version: 3,
            launch_behaviour: LaunchBehaviour::KeepVisible,
            open_game_log_on_launch: true,
            ..LauncherSettings::default()
        };
        legacy.migrate();
        assert_eq!(legacy.settings_version, CURRENT_SETTINGS_VERSION);
        assert_eq!(legacy.launch_behaviour, LaunchBehaviour::HideWhilePlaying);
        assert!(!legacy.open_game_log_on_launch);
    }

    fn day(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).expect("valid test date")
    }

    fn legacy(version: u32, theme: &str) -> LauncherSettings {
        LauncherSettings {
            settings_version: version,
            theme: theme.into(),
            newyear_default_pending_revert: false,
            ..LauncherSettings::default()
        }
    }

    #[test]
    fn newyear_is_the_default_only_through_three_january_2027() {
        assert_eq!(default_theme_on(day(2026, 12, 28)), "newyear-dark");
        assert_eq!(default_theme_on(day(2027, 1, 3)), "newyear-dark");
        assert_eq!(default_theme_on(day(2027, 1, 4)), "dark");
        assert_eq!(default_theme_on(day(2027, 6, 1)), "dark");
        assert!(newyear_season_active_on(day(2027, 1, 3)));
        assert!(!newyear_season_active_on(day(2027, 1, 4)));

        // A fresh profile created during the season follows the seasonal default and is
        // marked to come back to PolyGlass once the season ends
        let in_season: LauncherSettings =
            serde_json::from_str("{}").expect("fresh settings during the season");
        assert_eq!(
            in_season.theme,
            default_theme_on(Local::now().date_naive())
        );
        let old_file: LauncherSettings = serde_json::from_str(r#"{"theme":"minecraft-dark"}"#)
            .expect("old settings file");
        assert!(
            !old_file.newyear_default_pending_revert,
            "a file written before the flag existed must not be marked as pending"
        );
    }

    #[test]
    fn new_year_update_moves_the_old_default_and_noel_families_to_newyear() {
        let season_day = day(2026, 12, 28);

        // Profiles written by the Christmas build (v6) or earlier follow the New Year default
        // when they were on the default PolyGlass or Noel families.
        for (version, old, expected, pending) in [
            (5, "dark", "newyear-dark", true),
            (5, "amoled", "newyear-dark", true),
            (5, "light", "newyear-light", true),
            (5, "system", "system:newyear-dark", true),
            (5, "system:dark", "system:newyear-dark", true),
            (6, "noel-dark", "newyear-dark", true),
            (6, "noel-light", "newyear-light", true),
            (6, "system:noel-dark", "system:newyear-dark", true),
            (6, "dark", "newyear-dark", true),
            (6, "light", "newyear-light", true),
            (6, "minecraft-dark", "minecraft-dark", false),
            (6, "system:minecraft-dark", "system:minecraft-dark", false),
            (6, "ocean", "ocean", false),
            (6, "system:ocean", "system:ocean", false),
            // Profiles already on the New Year build stay on it while the season runs
            (7, "newyear-dark", "newyear-dark", true),
            (7, "newyear-light", "newyear-light", true),
            (7, "system:newyear-dark", "system:newyear-dark", true),
            (7, "dark", "dark", false),
            (7, "ocean", "ocean", false),
        ] {
            let mut profile = legacy(version, old);
            profile.migrate_on(season_day);
            assert_eq!(profile.theme, expected, "migrating v{version} theme {old}");
            assert_eq!(
                profile.newyear_default_pending_revert, pending,
                "pending revert for v{version} theme {old}"
            );
            assert_eq!(profile.settings_version, CURRENT_SETTINGS_VERSION);
        }
    }

    #[test]
    fn after_new_year_season_the_seasonal_default_returns_to_modula_obsidian() {
        let after = day(2027, 1, 4);

        // Profiles that came along with the New Year default return to PolyGlass: Modula
        // Obsidian for dark, Modula Daylight for light, system dark for the system pair
        for (from, expected) in [
            ("newyear-dark", "dark"),
            ("newyear-light", "light"),
            ("system:newyear-dark", "system:dark"),
        ] {
            let mut profile = LauncherSettings {
                settings_version: CURRENT_SETTINGS_VERSION,
                theme: from.into(),
                newyear_default_pending_revert: true,
                ..LauncherSettings::default()
            };
            profile.migrate_on(after);
            assert_eq!(profile.theme, expected, "reverting {from}");
            assert!(!profile.newyear_default_pending_revert);
            // Later launches keep the returned theme
            profile.migrate_on(day(2027, 2, 1));
            assert_eq!(profile.theme, expected, "after reverting {from}");
        }

        // A New Year theme picked by hand is not touched by the seasonal revert
        let mut chosen = legacy(CURRENT_SETTINGS_VERSION, "newyear-dark");
        chosen.migrate_on(after);
        assert_eq!(chosen.theme, "newyear-dark");

        // Profiles from older builds first opened after the season land directly on the
        // regular PolyGlass default instead of being parked on New Year
        for (version, old, expected) in [
            (5, "dark", "dark"),
            (5, "light", "light"),
            (5, "system", "system:dark"),
            (6, "noel-dark", "dark"),
            (6, "noel-light", "light"),
            (6, "system:noel-dark", "system:dark"),
            (6, "dark", "dark"),
            (6, "minecraft-dark", "minecraft-dark"),
            (6, "ocean", "ocean"),
        ] {
            let mut profile = legacy(version, old);
            profile.migrate_on(after);
            assert_eq!(profile.theme, expected, "late migration of v{version} {old}");
            assert!(!profile.newyear_default_pending_revert);
        }
    }
}
