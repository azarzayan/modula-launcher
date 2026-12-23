pub mod logs;
mod overview;
pub(crate) mod package_manager;

mod bisect;
mod cluster_settings;
mod datapacks;
mod folder_list;
mod imported_modpacks;
mod litematica;
mod modpack_settings;
mod mods;
mod screenshots;
mod shaders;
mod smart_tune;
mod textures;
mod worlds;

pub use litematica::{ClusterLitematica, is_litematica};
pub use logs::{ClusterLogs, OpenGameOutput};
pub use overview::ClusterOverview;

pub(crate) use bisect::{BisectBanner, BisectQuestion, FindProblemModRow};
pub use cluster_settings::ClusterSettings;
pub use datapacks::ClusterDataPacks;
pub(crate) use folder_list::{confirm_dialog, dialog, supports_datapacks};
pub use mods::ClusterMods;
pub use screenshots::ClusterScreenshots;
pub use shaders::ClusterShaders;
pub use smart_tune::SmartTunePanel;
pub(crate) use smart_tune::{
    format_ram_gb, friendly_gc_summary, friendly_visual_summary, simple_preset_summary,
};
pub use textures::ClusterTextures;
pub use worlds::ClusterWorlds;

use freya::prelude::*;

use crate::i18n::t;
use crate::theme::{colors, text_size};

pub(crate) fn cluster_not_found() -> Element {
    rect()
        .width(Size::fill())
        .height(Size::fill())
        .center()
        .child(
            label()
                .text(t("modula.cluster.not_found"))
                .font_size(text_size(14.))
                .color(colors::fg_secondary()),
        )
        .into_element()
}
