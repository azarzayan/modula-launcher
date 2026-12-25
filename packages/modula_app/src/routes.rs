use freya::prelude::*;
use freya::router::*;

use crate::i18n::t;
use crate::layout::AppShell;
use crate::layout::ClusterShell;
use crate::layout::OnboardingShell;
use crate::layout::RootLayout;
use crate::layout::SettingsShell;

use crate::view::{
    NotFound, Relocating, Startup,
    app::{
        Clusters, Debug, Diagnostics, Home, SmartTune, Stats,
        browser::{Browser, BrowserPackage},
        cluster::{
            ClusterDataPacks, ClusterLitematica, ClusterLogs, ClusterMods, ClusterOverview,
            ClusterScreenshots,
            ClusterSettings, ClusterShaders, ClusterTextures, ClusterWorlds,
        },
        settings::{
            SettingsAccounts, SettingsApis, SettingsAppearance, SettingsChangelog,
            SettingsDeveloper, SettingsJava, SettingsLanguage, SettingsLauncher, SettingsMinecraft,
            SettingsSkins, SettingsStorage, SettingsThemeEditor,
        },
    },
    onboarding::{
        OnboardingAccount, OnboardingBackground, OnboardingBundlePicker, OnboardingBundles,
        OnboardingLanguage, OnboardingLocation, OnboardingMigration, OnboardingPreferences,
        OnboardingSmartTune, OnboardingSummary, OnboardingTerms, OnboardingWelcome,
    },
};

#[derive(Routable, Debug, Clone, PartialEq)]
#[rustfmt::skip]
pub enum Route {
    #[layout(RootLayout)]
        #[route("/")]
        Startup {},
        #[route("/moving")]
        Relocating {},

        #[layout(OnboardingShell)]
            #[route("/onboarding")]
            OnboardingWelcome {},
            #[route("/onboarding/location")]
            OnboardingLocation {},
            #[route("/onboarding/terms")]
            OnboardingTerms {},
            #[route("/onboarding/migration")]
            OnboardingMigration {},
            #[route("/onboarding/language")]
            OnboardingLanguage {},
            #[route("/onboarding/account")]
            OnboardingAccount {},
            #[route("/onboarding/smart-tune")]
            OnboardingSmartTune {},
            #[route("/onboarding/preferences")]
            OnboardingPreferences {},
            #[route("/onboarding/background")]
            OnboardingBackground {},
            #[route("/onboarding/bundle-picker")]
            OnboardingBundlePicker {},
            #[route("/onboarding/bundles")]
            OnboardingBundles {},
            #[route("/onboarding/summary")]
            OnboardingSummary {},
        #[end_layout]
        
        #[layout(AppShell)]
            #[route("/app")]
            Home {},
            #[route("/app/clusters")]
            Clusters {},

            #[layout(ClusterShell)]
                #[route("/app/clusters/:cluster_id")]
                ClusterOverview { cluster_id: i64 },
                #[route("/app/clusters/:cluster_id/logs")]
                ClusterLogs { cluster_id: i64 },
                #[route("/app/clusters/:cluster_id/screenshots")]
                ClusterScreenshots { cluster_id: i64 },
                #[route("/app/clusters/:cluster_id/mods")]
                ClusterMods { cluster_id: i64 },
                #[route("/app/clusters/:cluster_id/shaders")]
                ClusterShaders { cluster_id: i64 },
                #[route("/app/clusters/:cluster_id/textures")]
                ClusterTextures { cluster_id: i64 },
                #[route("/app/clusters/:cluster_id/worlds")]
                ClusterWorlds { cluster_id: i64 },
                #[route("/app/clusters/:cluster_id/datapacks")]
                ClusterDataPacks { cluster_id: i64 },
                #[route("/app/clusters/:cluster_id/litematica")]
                ClusterLitematica { cluster_id: i64 },
                #[route("/app/clusters/:cluster_id/settings")]
                ClusterSettings { cluster_id: i64 },
            #[end_layout]

            #[route("/app/browser/:cluster_id/:package_type?:pick_cluster")]
            Browser { cluster_id: i64, package_type: String, pick_cluster: bool },
            #[route("/app/browser/:cluster_id/:package_type/package/:package_id?:add_to_cluster")]
            BrowserPackage {
                cluster_id: i64,
                package_type: String,
                package_id: String,
                add_to_cluster: bool,
            },
            #[route("/app/smart-tune")]
            SmartTune {},
            #[route("/app/diagnostics")]
            Diagnostics {},
            #[route("/app/stats")]
            Stats {},
            #[route("/app/debug")]
            Debug {},

            #[layout(SettingsShell)]
                #[route("/app/settings/appearance")]
                SettingsAppearance {},
                #[route("/app/settings/appearance/theme/:id")]
                SettingsThemeEditor { id: String },
                #[route("/app/settings/minecraft")]
                SettingsMinecraft {},
                #[route("/app/settings/accounts")]
                SettingsAccounts {},
                #[route("/app/settings/skins")]
                SettingsSkins {},
                #[route("/app/settings/launcher")]
                SettingsLauncher {},
                #[route("/app/settings/java")]
                SettingsJava {},
                #[route("/app/settings/storage")]
                SettingsStorage {},
                #[route("/app/settings/apis")]
                SettingsApis {},
                #[route("/app/settings/language")]
                SettingsLanguage {},
                #[route("/app/settings/developer")]
                SettingsDeveloper {},
                #[route("/app/settings/changelog")]
                SettingsChangelog {},
            #[end_layout]
        #[end_layout]

        #[route("/:..path")]
        NotFound { path: Vec<String> },
}

impl Route {
    pub fn title(&self) -> String {
        let title = match self {
            Route::Startup { .. } => t("modula.routes.startup"),
            Route::Relocating { .. } => t("modula.routes.relocating"),
            Route::OnboardingWelcome { .. } => t("modula.routes.onboarding_welcome"),
            Route::OnboardingLocation { .. } => t("modula.routes.onboarding_location"),
            Route::OnboardingTerms { .. } => t("modula.routes.onboarding_terms"),
            Route::OnboardingMigration { .. } => t("modula.routes.onboarding_migration"),
            Route::OnboardingLanguage { .. } => t("modula.routes.onboarding_language"),
            Route::OnboardingAccount { .. } => t("modula.routes.onboarding_account"),
            Route::OnboardingSmartTune { .. } => t("modula.routes.onboarding_smart_tune"),
            Route::OnboardingPreferences { .. } => t("modula.routes.onboarding_preferences"),
            Route::OnboardingBackground { .. } => t("modula.routes.onboarding_background"),
            Route::OnboardingBundlePicker { .. } => {
                t("modula.routes.onboarding_bundle_picker")
            }
            Route::OnboardingBundles { .. } => t("modula.routes.onboarding_bundles"),
            Route::OnboardingSummary { .. } => t("modula.routes.onboarding_summary"),
            Route::Home { .. } => t("modula.routes.home"),
            Route::Clusters { .. } => t("modula.routes.clusters"),
            Route::ClusterOverview { .. } => t("modula.routes.cluster_overview"),
            Route::ClusterLogs { .. } => t("modula.routes.cluster_logs"),
            Route::ClusterScreenshots { .. } => t("modula.routes.cluster_screenshots"),
            Route::ClusterMods { .. } => t("modula.routes.cluster_mods"),
            Route::ClusterShaders { .. } => t("modula.routes.cluster_shaders"),
            Route::ClusterTextures { .. } => t("modula.routes.cluster_textures"),
            Route::ClusterWorlds { .. } => t("modula.routes.cluster_worlds"),
            Route::ClusterDataPacks { .. } => t("modula.routes.cluster_data_packs"),
            Route::ClusterLitematica { .. } => t("modula.routes.cluster_litematica"),
            Route::ClusterSettings { .. } => t("modula.routes.cluster_settings"),
            Route::Browser { .. } => t("modula.routes.browser"),
            Route::BrowserPackage { .. } => t("modula.routes.browser_package"),
            Route::SmartTune { .. } => t("modula.routes.smart_tune"),
            Route::Diagnostics { .. } => t("modula.routes.diagnostics"),
            Route::Stats { .. } => t("modula.routes.stats"),
            Route::Debug { .. } => t("modula.routes.debug"),
            Route::SettingsAppearance { .. } => t("modula.routes.settings_appearance"),
            Route::SettingsThemeEditor { .. } => t("modula.routes.settings_theme_editor"),
            Route::SettingsMinecraft { .. } => t("modula.routes.settings_minecraft"),
            Route::SettingsAccounts { .. } => t("modula.routes.settings_accounts"),
            Route::SettingsSkins { .. } => t("modula.routes.settings_skins"),
            Route::SettingsLauncher { .. } => t("modula.routes.settings_launcher"),
            Route::SettingsJava { .. } => t("modula.routes.settings_java"),
            Route::SettingsStorage { .. } => t("modula.routes.settings_storage"),
            Route::SettingsApis { .. } => t("modula.routes.settings_apis"),
            Route::SettingsLanguage { .. } => t("modula.routes.settings_language"),
            Route::SettingsDeveloper { .. } => t("modula.routes.settings_developer"),
            Route::SettingsChangelog { .. } => t("modula.routes.settings_changelog"),
            Route::NotFound { .. } => t("modula.routes.not_found"),
        };
        title.to_string()
    }
}

pub fn router() -> impl IntoElement {
    Router::<Route>::new(|| RouterConfig::default().with_initial_path(Route::Startup {}))
}

/// `RouterContext::current` and pushing a `Route` both read a component context, which global
/// tasks don't have, so this only passes route strings
pub fn push_from_global_task(router: &freya::router::RouterContext, route: &Route) {
    let target = route.to_string();
    if router.full_route_string() != target {
        let _ = router.push(freya::router::NavigationTarget::<String>::Internal(target));
    }
}

