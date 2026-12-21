pub mod glass_lens;
#[cfg(target_os = "macos")]
pub mod macos;

use gpui::{Hsla, Rgba};

pub fn system_accent_color() -> Option<Hsla> {
    #[cfg(target_os = "macos")]
    {
        macos::appearance::control_accent_color()
    }
    #[cfg(not(target_os = "macos"))]
    {
        None
    }
}

pub fn system_window_background(dark: bool) -> Option<Rgba> {
    #[cfg(target_os = "macos")]
    {
        macos::appearance::window_background_color(dark)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = dark;
        None
    }
}
