// TODO Remove this once freya has some workaround for this
#![allow(float_literal_f32_fallback)]
// Instrumented modula_core async call chains exceed the default limit
#![recursion_limit = "256"]

mod account_prompt;
mod assets;
mod components;
mod disable;
mod essential;
pub mod events;
mod hooks;
pub(crate) mod i18n;
mod install;
mod keyboard_shortcuts;
mod launcher;
mod layout;
pub mod loader_update;
pub mod microsoft_java;
pub mod modula_link;
pub mod modula_skin;
mod motion;
mod notifications;
pub mod platform;
pub mod recovery;
mod routes;
pub mod state;
pub mod theme;
mod transfer;
pub mod translations;
mod ui;
pub mod updater;
pub(crate) mod utils;
mod view;

pub mod constants;

pub use assets::AppAssets;
pub use components::{ConfirmLinkOverlay, DisableDependentsOverlay, EssentialConfirmOverlay};
pub use events::EventPump;
pub use hooks::*;
pub use routes::{Route, router};
pub use state::{AppChannel, AppState};
