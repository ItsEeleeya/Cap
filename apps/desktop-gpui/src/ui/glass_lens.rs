use gpui::{App, Window};

use crate::platform::glass_lens::{self, GlassLensParams};

pub(crate) fn sync_glass_lens(
    window: &mut Window,
    cx: &mut App,
    enabled: bool,
    params: GlassLensParams,
) {
    if enabled && params.progress > 0.02 {
        let _ = glass_lens::paint_glass_lens(window, params, cx);
    } else {
        glass_lens::hide_glass_lens(window, params.lens_id, cx);
    }
}
