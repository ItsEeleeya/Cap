use gpui::{App, Window};

use super::{FloatingSegmentedParams, GlassLensParams, NativeFloatingSegmentedConfig};

pub fn is_solarium_os() -> bool {
    false
}

pub fn is_glass_lens_available() -> bool {
    false
}

#[cfg_attr(not(feature = "solarium-controls-test"), allow(dead_code))]
pub fn is_floating_glass_available() -> bool {
    false
}

pub fn paint_glass_lens(_window: &mut Window, _params: GlassLensParams, _cx: &mut App) -> bool {
    false
}

pub fn hide_glass_lens(_window: &Window, _lens_id: u64, _cx: &mut App) {}

#[cfg_attr(not(feature = "solarium-controls-test"), allow(dead_code))]
pub fn paint_floating_segmented(
    _window: &mut Window,
    _params: FloatingSegmentedParams,
    _cx: &mut App,
) -> bool {
    false
}

#[cfg_attr(not(feature = "solarium-controls-test"), allow(dead_code))]
pub fn sync_native_floating_segmented(
    _window: &mut Window,
    _config: NativeFloatingSegmentedConfig,
    _cx: &mut App,
) -> bool {
    false
}

#[cfg_attr(not(feature = "solarium-controls-test"), allow(dead_code))]
pub fn hide_floating_segmented(_window: &Window, _host_id: u64, _cx: &mut App) {}

#[cfg_attr(not(feature = "solarium-controls-test"), allow(dead_code))]
pub fn hide_all_lenses(_window: &Window, _cx: &mut App) {}

pub fn reduce_motion() -> bool {
    false
}

pub fn differentiate_without_color() -> bool {
    false
}

pub fn ensure_accessibility_observer(_cx: &App) {}

pub fn perform_alignment_haptic() {}

pub fn perform_level_change_haptic() {}
