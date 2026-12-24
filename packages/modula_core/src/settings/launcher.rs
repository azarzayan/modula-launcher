use std::collections::BTreeMap;
use std::path::PathBuf;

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

pub const CURRENT_SETTINGS_VERSION: u32 = 6;

/// Theme new installs and fallbacks start on. Modula Noel is the seasonal default for
/// this build; flip this back to "dark" in the first update after Christmas.
pub const DEFAULT_THEME: &str = "noel-dark";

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
            // The Christmas build defaults to Modula Noel, so profiles still on the old
            // default PolyGlass family follow the new default. Other themes are untouched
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
            theme: DEFAULT_THEME.to_string(),
            accent_color: None,
            language: None,
            view_states: BTreeMap::new(),
            seen_onboarding: false,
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

    #[test]
    fn christmas_update_moves_the_old_default_family_to_noel() {
        assert_eq!(LauncherSettings::default().theme, DEFAULT_THEME);

        for (old, expected) in [
            ("dark", "noel-dark"),
            ("amoled", "noel-dark"),
            ("light", "noel-light"),
            ("system", "system:noel-dark"),
            ("system:dark", "system:noel-dark"),
            ("minecraft-dark", "minecraft-dark"),
            ("system:minecraft-dark", "system:minecraft-dark"),
            ("ocean", "ocean"),
        ] {
            let mut legacy = LauncherSettings {
                settings_version: 5,
                theme: old.into(),
                ..LauncherSettings::default()
            };
            legacy.migrate();
            assert_eq!(legacy.theme, expected, "migrating theme {old}");
        }

        // Profiles already on the current version keep whatever they chose
        let mut current = LauncherSettings {
            theme: "dark".into(),
            ..LauncherSettings::default()
        };
        current.migrate();
        assert_eq!(current.theme, "dark");
    }
}
