//! Shared pieces of the Entropy_OS shell (step menu, dock, Settings).

pub mod config;
pub mod desktop;
pub mod icons;
pub mod palette;
pub mod render;
pub mod status;
pub mod workspace;

pub use config::ShellConfig;
pub use palette::{Palette, Rgb};
