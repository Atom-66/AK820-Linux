//! `AK820-Linux` library: shared protocol, device and profile logic for the CLI
//! and the optional native GUI (`gui` feature).

pub mod apply;
pub mod autostart;
pub mod config;
pub mod device;
#[cfg(feature = "gui")]
pub mod gui;
pub mod hidlock;
pub mod lighting;
pub mod live_rgb;
pub mod model;
pub mod protocol;
pub mod settings;
pub mod tft;
#[cfg(feature = "gui")]
pub mod update;
