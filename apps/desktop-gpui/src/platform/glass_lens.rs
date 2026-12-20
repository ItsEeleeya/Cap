use gpui::{App, Bounds, Global, Pixels, Point, Window};

#[cfg(target_os = "macos")]
mod macos;
#[cfg(not(target_os = "macos"))]
mod stub;

#[cfg(target_os = "macos")]
use macos as imp;
#[cfg(not(target_os = "macos"))]
use stub as imp;

#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(not(feature = "solarium-controls-test"), allow(dead_code))]
pub struct SpringPreset {
    pub id: &'static str,
    pub label: &'static str,
    pub response: f32,
    pub bounce: f32,
}

#[cfg_attr(not(feature = "solarium-controls-test"), allow(dead_code))]
pub const SPRING_PRESETS: &[SpringPreset] = &[
    SpringPreset {
        id: "stiff",
        label: "Stiff",
        response: 0.16,
        bounce: 0.05,
    },
    SpringPreset {
        id: "snappy",
        label: "Snappy",
        response: 0.24,
        bounce: 0.15,
    },
    SpringPreset {
        id: "liquid",
        label: "Liquid",
        response: 0.24,
        bounce: 0.38,
    },
    SpringPreset {
        id: "bouncy",
        label: "Bouncy",
        response: 0.28,
        bounce: 0.48,
    },
    SpringPreset {
        id: "smooth",
        label: "Smooth",
        response: 0.35,
        bounce: 0.0,
    },
    SpringPreset {
        id: "soft",
        label: "Soft",
        response: 0.55,
        bounce: 0.25,
    },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlassEffectPreset {
    MacOS,
    IOS,
}

impl GlassEffectPreset {
    #[cfg_attr(not(feature = "solarium-controls-test"), allow(dead_code))]
    pub const fn label(self) -> &'static str {
        match self {
            Self::MacOS => "macOS",
            Self::IOS => "iOS",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlassEffectSettings {
    pub preset: GlassEffectPreset,
    pub continuous_corners: bool,
    pub use_backdrop_displacement: bool,
    pub backdrop_displacement: f64,
    pub backdrop_curvature: f64,
    pub backdrop_height_scale: f64,
    pub spring_lens_height: bool,
    pub inner_refraction: f64,
    pub inner_refraction_height: f64,
    pub content_displacement: f64,
    pub content_height_scale: f64,
    pub content_curvature: f64,
    pub content_scale: f64,
    pub content_saturation: f64,
    pub aberration: f64,
    pub aberration_offset: f64,
    pub edge_start: f64,
    pub rim_highlight: f64,
    pub shadow: f64,
    pub lens_brightness: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LensRole {
    Control,
    Segmented,
}

impl GlassEffectSettings {
    pub fn for_preset(preset: GlassEffectPreset) -> Self {
        Self::for_preset_role(preset, LensRole::Control)
    }

    pub fn for_segmented_preset(preset: GlassEffectPreset) -> Self {
        Self::for_preset_role(preset, LensRole::Segmented)
    }

    fn for_preset_role(preset: GlassEffectPreset, role: LensRole) -> Self {
        let for_segmented = role == LensRole::Segmented;
        let base = Self {
            preset,
            continuous_corners: true,
            use_backdrop_displacement: true,
            backdrop_displacement: 1.0,
            backdrop_curvature: 1.0,
            backdrop_height_scale: 1.0,
            spring_lens_height: true,
            inner_refraction: 1.0,
            inner_refraction_height: 1.0,
            content_displacement: if for_segmented { 1.25 } else { 1.0 },
            content_height_scale: 1.0,
            content_curvature: 1.0,
            content_scale: 1.0,
            content_saturation: if for_segmented { 1.35 } else { 1.0 },
            aberration: 1.0,
            aberration_offset: 1.0,
            edge_start: 1.0,
            rim_highlight: 1.0,
            shadow: 1.0,
            lens_brightness: 1.0,
        };
        match preset {
            GlassEffectPreset::MacOS => base,
            GlassEffectPreset::IOS if for_segmented => Self {
                backdrop_displacement: 0.85,
                backdrop_curvature: 0.85,
                backdrop_height_scale: 0.85,
                inner_refraction: 1.15,
                content_displacement: 1.45,
                content_curvature: 0.85,
                aberration: 1.25,
                aberration_offset: 0.95,
                shadow: 0.90,
                ..base
            },
            GlassEffectPreset::IOS => Self {
                backdrop_displacement: 0.72,
                inner_refraction: 1.45,
                inner_refraction_height: 1.60,
                aberration: 0.85,
                ..base
            },
        }
    }
}

impl Default for GlassEffectSettings {
    fn default() -> Self {
        Self::for_preset(GlassEffectPreset::MacOS)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlassReflection {
    pub refraction_amount: f32,
    pub refraction_height: f32,
    pub blur_radius: f32,
    pub blur_fill_radius: f32,
    pub face_saturation: f32,
    pub bleed_opacity: f32,
}

impl Default for GlassReflection {
    fn default() -> Self {
        Self {
            refraction_amount: 1.0,
            refraction_height: 1.0,
            blur_radius: 5.0,
            blur_fill_radius: 8.0,
            face_saturation: 1.3,
            bleed_opacity: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlassControlsTuning {
    pub switch_lens: GlassEffectSettings,
    pub slider_lens: GlassEffectSettings,
    pub segmented_lens: GlassEffectSettings,
    pub switch_bloom_speed: f32,
    pub switch_travel_speed: f32,
    pub slider_bloom_speed: f32,
    pub segmented_bloom_speed: f32,
    pub elastic_physics: bool,
    pub haptics: bool,
    pub differentiate_without_color_override: Option<bool>,
    pub reduce_motion_override: Option<bool>,
    pub simulate_no_glass_lens: bool,
    pub fallback_press_scale: f32,
    pub switch_track_width: f32,
    pub switch_track_height: f32,
    pub switch_thumb_width: f32,
    pub switch_thumb_height: f32,
    pub switch_touch_slop: f32,
    pub switch_drag_resistance: f32,
    pub switch_edge_magnet: f32,
    pub switch_jelly_distortion: f32,
    pub switch_jelly_response: f32,
    pub switch_jelly_bounce: f32,
    pub switch_jelly_velocity_scale: f32,
    pub switch_jelly_main_axis: f32,
    pub switch_jelly_cross_axis: f32,
    pub switch_lens_height_response: f32,
    pub switch_lens_height_bounce: f32,
    pub switch_lens_height_min: f32,
    pub switch_material_fade_rate: f32,
    pub switch_rubber_band_max: f32,
    pub switch_rubber_band_resistance: f32,
    pub switch_flex_stretch: f32,
    pub switch_tap_travel_secs: f32,
    pub switch_drag_travel_secs: f32,
    pub switch_total_bloom_secs: f32,
    pub switch_overshoot_settle_secs: f32,
    pub slider_track_width: f32,
    pub slider_track_height: f32,
    pub slider_thumb_width: f32,
    pub slider_thumb_height: f32,
    pub slider_expansion: f32,
    pub slider_scale_secs: f32,
    pub slider_thickness_secs: f32,
    pub slider_jelly_distortion: f32,
    pub slider_jelly_response: f32,
    pub slider_jelly_bounce: f32,
    pub slider_jelly_velocity_scale: f32,
    pub slider_jelly_main_axis: f32,
    pub slider_jelly_cross_axis: f32,
    pub slider_material_fade_rate: f32,
    pub slider_rubber_band_max: f32,
    pub slider_rubber_band_resistance: f32,
    pub slider_overshoot_settle_secs: f32,
    pub slider_overshoot_bounce: f32,
    pub slider_body_stretch_intensity: f32,
    pub slider_body_stretch_squash: f32,
    pub slider_body_stretch_drift: f32,
    pub segmented_travel_secs: f32,
    pub segmented_travel_bounce: f32,
    pub segmented_bloom_secs: f32,
    pub segmented_expansion_main: f32,
    pub segmented_expansion_cross: f32,
    pub segmented_inset: f32,
    pub segmented_spacing: f32,
    pub segmented_thickness: f32,
    pub segmented_total_scale: f32,
    pub segmented_jelly_distortion: f32,
    pub segmented_jelly_response: f32,
    pub segmented_jelly_bounce: f32,
    pub segmented_jelly_velocity_scale: f32,
    pub segmented_jelly_main_axis: f32,
    pub segmented_jelly_cross_axis: f32,
    pub segmented_jelly_launch_secs: f32,
    pub segmented_jelly_hold_secs: f32,
    pub segmented_jelly_travel_pulse: f32,
    pub segmented_jelly_landing_kick: f32,
    pub segmented_rubber_band_max: f32,
    pub segmented_rubber_band_resistance: f32,
    pub segmented_flex_stretch: f32,
    pub segmented_body_stretch_enabled: bool,
    pub segmented_body_stretch_intensity: f32,
    pub segmented_body_stretch_squash: f32,
    pub segmented_body_stretch_drift: f32,
    pub segmented_body_stretch_bounce: f32,
    pub segmented_body_stretch_curve: f32,
    pub segmented_body_stretch_reach: f32,
    pub segmented_floating_press_scale: f32,
    pub segmented_fallback_press_scale: f32,
    pub segmented_glow_opacity: f32,
    pub segmented_glow_radius_scale: f32,
    pub segmented_glow_hdr_boost: f32,
    pub segmented_glow_fade_in_secs: f32,
    pub segmented_glow_fade_out_secs: f32,
    pub segmented_material_fade_rate: f32,
    pub segmented_selection_darken_dark: f32,
    pub segmented_selection_darken_light: f32,
    pub glass_reflection: GlassReflection,
}

impl Default for GlassControlsTuning {
    fn default() -> Self {
        let base_ios = GlassEffectSettings::for_preset(GlassEffectPreset::IOS);
        let switch_lens = GlassEffectSettings {
            backdrop_displacement: 1.35,
            backdrop_curvature: 2.0,
            backdrop_height_scale: 0.7,
            inner_refraction: 2.00,
            inner_refraction_height: 2.50,
            aberration: 0.15,
            aberration_offset: 0.30,
            rim_highlight: 2.5,
            shadow: 2.5,
            ..base_ios
        };
        let slider_lens = GlassEffectSettings {
            use_backdrop_displacement: false,
            backdrop_displacement: 0.0,
            backdrop_height_scale: 0.7,
            spring_lens_height: false,
            inner_refraction: 2.50,
            inner_refraction_height: 2.0,
            aberration: 0.55,
            edge_start: 0.35,
            rim_highlight: 2.5,
            shadow: 2.5,
            lens_brightness: 1.10,
            ..base_ios
        };
        let segmented_lens = GlassEffectSettings {
            backdrop_displacement: 0.44,
            backdrop_curvature: 0.85,
            backdrop_height_scale: 0.85,
            inner_refraction: 0.90,
            inner_refraction_height: 1.10,
            content_displacement: 1.65,
            content_height_scale: 1.65,
            content_curvature: 0.85,
            content_saturation: 1.55,
            aberration: 0.60,
            aberration_offset: 0.30,
            shadow: 0.65,
            ..base_ios
        };
        Self {
            switch_lens,
            slider_lens,
            segmented_lens,
            switch_bloom_speed: 0.70,
            switch_travel_speed: 0.75,
            slider_bloom_speed: 1.0,
            segmented_bloom_speed: 1.0,
            elastic_physics: true,
            haptics: true,
            differentiate_without_color_override: None,
            reduce_motion_override: None,
            simulate_no_glass_lens: false,
            fallback_press_scale: 0.95,
            switch_track_width: 63.0,
            switch_track_height: 28.0,
            switch_thumb_width: 36.0,
            switch_thumb_height: 24.0,
            switch_touch_slop: 1.0,
            switch_drag_resistance: 0.10,
            switch_edge_magnet: 0.45,
            switch_jelly_distortion: 0.50,
            switch_jelly_response: 0.64,
            switch_jelly_bounce: 0.56,
            switch_jelly_velocity_scale: 12.0,
            switch_jelly_main_axis: 0.34,
            switch_jelly_cross_axis: 0.28,
            switch_lens_height_response: 0.26,
            switch_lens_height_bounce: 0.64,
            switch_lens_height_min: 0.30,
            switch_material_fade_rate: 1.4,
            switch_rubber_band_max: 12.0,
            switch_rubber_band_resistance: 0.35,
            switch_flex_stretch: 0.065,
            switch_tap_travel_secs: 0.22,
            switch_drag_travel_secs: 0.20,
            switch_total_bloom_secs: 0.38,
            switch_overshoot_settle_secs: 0.34,
            slider_track_width: 420.0,
            slider_track_height: 5.0,
            slider_thumb_width: 24.0,
            slider_thumb_height: 19.0,
            slider_expansion: 1.55,
            slider_scale_secs: 0.15,
            slider_thickness_secs: 0.30,
            slider_jelly_distortion: 1.00,
            slider_jelly_response: 0.50,
            slider_jelly_bounce: 0.10,
            slider_jelly_velocity_scale: 0.17,
            slider_jelly_main_axis: 0.12,
            slider_jelly_cross_axis: 0.65,
            slider_material_fade_rate: 2.0,
            slider_rubber_band_max: 24.0,
            slider_rubber_band_resistance: 0.40,
            slider_overshoot_settle_secs: 0.36,
            slider_overshoot_bounce: 0.0,
            slider_body_stretch_intensity: 0.04,
            slider_body_stretch_squash: 0.60,
            slider_body_stretch_drift: 0.010,
            segmented_travel_secs: 0.35,
            segmented_travel_bounce: 0.15,
            segmented_bloom_secs: 0.30,
            segmented_expansion_main: 19.0,
            segmented_expansion_cross: 13.5,
            segmented_inset: 3.0,
            segmented_spacing: 0.0,
            segmented_thickness: 36.0,
            segmented_total_scale: 1.00,
            segmented_jelly_distortion: 1.00,
            segmented_jelly_response: 0.66,
            segmented_jelly_bounce: 0.31,
            segmented_jelly_velocity_scale: 0.14,
            segmented_jelly_main_axis: 0.12,
            segmented_jelly_cross_axis: 0.55,
            segmented_jelly_launch_secs: 0.41,
            segmented_jelly_hold_secs: 0.12,
            segmented_jelly_travel_pulse: 0.19,
            segmented_jelly_landing_kick: 1.15,
            segmented_rubber_band_max: 5.0,
            segmented_rubber_band_resistance: 0.45,
            segmented_flex_stretch: 0.070,
            segmented_body_stretch_enabled: true,
            segmented_body_stretch_intensity: 0.050,
            segmented_body_stretch_squash: 0.80,
            segmented_body_stretch_drift: 0.016,
            segmented_body_stretch_bounce: 0.46,
            segmented_body_stretch_curve: 1.95,
            segmented_body_stretch_reach: 1.35,
            segmented_floating_press_scale: 1.04,
            segmented_fallback_press_scale: -0.05,
            segmented_glow_opacity: 0.10,
            segmented_glow_radius_scale: 1.40,
            segmented_glow_hdr_boost: 2.25,
            segmented_glow_fade_in_secs: 0.20,
            segmented_glow_fade_out_secs: 0.32,
            segmented_material_fade_rate: 1.4,
            segmented_selection_darken_dark: 0.25,
            segmented_selection_darken_light: 0.08,
            glass_reflection: GlassReflection::default(),
        }
    }
}

impl GlassControlsTuning {
    #[cfg_attr(not(feature = "solarium-controls-test"), allow(dead_code))]
    pub fn format_summary(&self) -> String {
        format!("{self:#?}")
    }
}

impl Global for GlassControlsTuning {}

pub fn tuning(cx: &App) -> GlassControlsTuning {
    cx.try_global::<GlassControlsTuning>()
        .copied()
        .unwrap_or_default()
}

#[derive(Clone, Copy, Debug)]
pub struct GlassLensParams {
    pub lens_id: u64,
    pub bounds: Bounds<Pixels>,
    pub progress: f32,
    pub displacement_progress: f32,
    pub lens_height_progress: f32,
    pub settings: GlassEffectSettings,
    pub dark: bool,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(not(feature = "solarium-controls-test"), allow(dead_code))]
pub struct FloatingSegmentedItem {
    pub label: Option<gpui::SharedString>,
    pub icon_path: Option<gpui::SharedString>,
    pub cell_rect: Bounds<Pixels>,
    pub disabled: bool,
}

#[derive(Clone, Debug)]
#[cfg_attr(not(feature = "solarium-controls-test"), allow(dead_code))]
pub struct FloatingSegmentedParams {
    pub host_id: u64,
    pub show_native_body: bool,
    pub bounds: Bounds<Pixels>,
    pub indicator_rect: Bounds<Pixels>,
    pub selected_index: usize,
    pub bloom: f32,
    pub floating_scale: f32,
    pub displacement_progress: f32,
    pub lens_height_progress: f32,
    pub material_alpha: f32,
    pub glow_alpha: f32,
    pub glow_radius_scale: f32,
    pub glow_hdr_boost: f32,
    pub glow_point: Point<Pixels>,
    pub body_stretch_x: f32,
    pub body_stretch_y: f32,
    pub body_stretch_intensity: f32,
    pub body_stretch_squash: f32,
    pub body_stretch_drift: f32,
    pub items: Vec<FloatingSegmentedItem>,
    pub icon_size: f32,
    pub font_size: f32,
    pub lens_settings: GlassEffectSettings,
    pub lens_enabled: bool,
    pub dark: bool,
    pub active_rgba: Option<[u8; 4]>,
    pub background_rgba: Option<[u8; 4]>,
    pub selection_rgba: Option<[u8; 4]>,
    pub selection_darken: f32,
    pub glass_reflection: GlassReflection,
}

#[cfg_attr(not(feature = "solarium-controls-test"), allow(dead_code))]
pub struct NativeFloatingSegmentedConfig {
    pub host_id: u64,
    pub bounds: Bounds<Pixels>,
    pub layout: crate::ui::solarium_segmented::SegmentLayout,
    pub orientation: crate::ui::solarium_segmented::SegmentedOrientation,
    pub items: Vec<FloatingSegmentedItem>,
    pub disabled_mask: Vec<bool>,
    pub selected_index: usize,
    pub icon_size: f32,
    pub font_size: f32,
    pub tuning: GlassControlsTuning,
    pub reduce_motion: bool,
    pub keep_active: bool,
    pub dark: bool,
    pub active_rgba: Option<[u8; 4]>,
    pub background_rgba: Option<[u8; 4]>,
    pub selection_rgba: Option<[u8; 4]>,
    pub glass_reflection: GlassReflection,
    pub on_select: Option<std::rc::Rc<dyn Fn(usize) + 'static>>,
}

#[cfg_attr(not(feature = "solarium-controls-test"), allow(dead_code))]
pub fn paint_floating_segmented(
    window: &mut Window,
    params: FloatingSegmentedParams,
    cx: &mut App,
) -> bool {
    imp::paint_floating_segmented(window, params, cx)
}

#[cfg_attr(not(feature = "solarium-controls-test"), allow(dead_code))]
pub fn sync_native_floating_segmented(
    window: &mut Window,
    config: NativeFloatingSegmentedConfig,
    cx: &mut App,
) -> bool {
    imp::sync_native_floating_segmented(window, config, cx)
}

#[cfg_attr(not(feature = "solarium-controls-test"), allow(dead_code))]
pub fn hide_floating_segmented(window: &Window, host_id: u64, cx: &mut App) {
    imp::hide_floating_segmented(window, host_id, cx);
}

pub fn is_solarium_os() -> bool {
    imp::is_solarium_os()
}

#[cfg_attr(not(feature = "solarium-controls-test"), allow(dead_code))]
pub fn is_glass_lens_available() -> bool {
    imp::is_glass_lens_available()
}

#[cfg_attr(not(feature = "solarium-controls-test"), allow(dead_code))]
pub fn is_floating_glass_available() -> bool {
    imp::is_floating_glass_available()
}

pub fn is_glass_lens_enabled(tuning: &GlassControlsTuning) -> bool {
    !tuning.simulate_no_glass_lens && imp::is_glass_lens_available()
}

pub fn paint_glass_lens(window: &mut Window, params: GlassLensParams, cx: &mut App) -> bool {
    imp::paint_glass_lens(window, params, cx)
}

pub fn hide_glass_lens(window: &Window, lens_id: u64, cx: &mut App) {
    imp::hide_glass_lens(window, lens_id, cx);
}

#[cfg_attr(not(feature = "solarium-controls-test"), allow(dead_code))]
pub fn hide_all_lenses(window: &Window, cx: &mut App) {
    imp::hide_all_lenses(window, cx);
}

pub fn reduce_motion_for(tuning: &GlassControlsTuning) -> bool {
    tuning
        .reduce_motion_override
        .unwrap_or_else(imp::reduce_motion)
}

pub fn differentiate_without_color() -> bool {
    imp::differentiate_without_color()
}

pub fn ensure_accessibility_observer(cx: &App) {
    imp::ensure_accessibility_observer(cx);
}

pub fn perform_alignment_haptic() {
    imp::perform_alignment_haptic();
}

pub fn perform_level_change_haptic() {
    imp::perform_level_change_haptic();
}
