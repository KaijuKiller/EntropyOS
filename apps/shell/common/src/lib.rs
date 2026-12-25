//! Shared pieces of the Entropy_OS shell (step menu, dock, Settings).

pub mod config;
pub mod controller;
pub mod desktop;
pub mod icons;
pub mod palette;
pub mod render;
pub mod screen_edges;
pub mod status;
pub mod wifi;
pub mod workspace;

pub use config::ShellConfig;
pub use palette::{Palette, Rgb};
