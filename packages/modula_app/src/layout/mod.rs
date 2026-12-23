mod animated_outlet;
mod app_shell;
pub(crate) mod backgrounds;
mod cluster_shell;
mod ipc_commands;
mod onboarding_shell;
mod pending_launch;
mod root_layout;
mod settings_shell;

pub use animated_outlet::AnimatedAppOutlet;
pub(crate) use app_shell::{GOD_RAYS_SHADER, make_god_rays_shader};
pub(crate) use backgrounds::{
    EARTH_BLAZE_SHADER, STARSHIP_SHADER, cached_shader_fill, make_time_res_shader,
};
pub use app_shell::{AppShell, HOME_BACKGROUND_ASSET, HomeArtPrefetch};
pub use cluster_shell::{ClusterShell, cluster_content};
pub(crate) use cluster_shell::use_cluster_share_modal;
pub use ipc_commands::{use_ipc_commands, window_router};
pub use onboarding_shell::OnboardingShell;
pub use pending_launch::PendingLaunchDriver;
pub use root_layout::RootLayout;
pub(crate) use settings_shell::{SearchItem, set_pending_setting_focus};
pub use settings_shell::SettingsShell;
