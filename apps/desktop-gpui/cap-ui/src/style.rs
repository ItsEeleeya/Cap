use gpui::{App, Global, Pixels, Styled, px};

use crate::visual_platform::{VisualPlatform, solarium_glass, visual_platform};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Density {
    Compact,
    #[default]
    Normal,
    Spacious,
}

impl Density {
    pub const ALL: &'static [Self] = &[Self::Compact, Self::Normal, Self::Spacious];

    pub const fn scale(self) -> f32 {
        match self {
            Self::Compact => 0.85,
            Self::Normal => 1.0,
            Self::Spacious => 1.15,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Compact => "Compact",
            Self::Normal => "Normal",
            Self::Spacious => "Spacious",
        }
    }

    pub const fn variant_name(self) -> &'static str {
        match self {
            Self::Compact => "Density::Compact",
            Self::Normal => "Density::Normal",
            Self::Spacious => "Density::Spacious",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CaptionStyle {
    TrafficLights,
    Windows,
    Circular,
}

impl CaptionStyle {
    pub const fn variant_name(self) -> &'static str {
        match self {
            Self::TrafficLights => "CaptionStyle::TrafficLights",
            Self::Windows => "CaptionStyle::Windows",
            Self::Circular => "CaptionStyle::Circular",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FocusRingStyle {
    Halo,
    DoubleContrast,
    Outline,
}

impl FocusRingStyle {
    pub const fn variant_name(self) -> &'static str {
        match self {
            Self::Halo => "FocusRingStyle::Halo",
            Self::DoubleContrast => "FocusRingStyle::DoubleContrast",
            Self::Outline => "FocusRingStyle::Outline",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StyleConfig {
    pub radius_selector: f32,
    pub radius_field: f32,
    pub radius_box: f32,
    pub radius_sm: f32,
    pub radius_lg: f32,
    pub size_selector: f32,
    pub size_field: f32,
    pub border_width: f32,
    pub depth: f32,
    pub density: Density,
    pub continuous_corners: bool,
    pub glass: bool,
    pub caption_style: CaptionStyle,
    pub focus_ring: FocusRingStyle,
}

impl StyleConfig {
    pub const fn macos(glass: bool) -> Self {
        Self {
            radius_selector: 999.0,
            radius_field: 8.0,
            radius_box: 14.0,
            radius_sm: 6.0,
            radius_lg: 18.0,
            size_selector: 30.0,
            size_field: 28.0,
            border_width: 1.0,
            depth: 0.55,
            density: Density::Normal,
            continuous_corners: true,
            glass,
            caption_style: CaptionStyle::TrafficLights,
            focus_ring: FocusRingStyle::Halo,
        }
    }

    pub const fn winui() -> Self {
        Self {
            radius_selector: 8.0,
            radius_field: 4.0,
            radius_box: 12.0,
            radius_sm: 6.0,
            radius_lg: 16.0,
            size_selector: 32.0,
            size_field: 30.0,
            border_width: 1.0,
            depth: 0.35,
            density: Density::Normal,
            continuous_corners: false,
            glass: false,
            caption_style: CaptionStyle::Windows,
            focus_ring: FocusRingStyle::DoubleContrast,
        }
    }

    pub const fn cosmic() -> Self {
        Self {
            radius_selector: 999.0,
            radius_field: 12.0,
            radius_box: 16.0,
            radius_sm: 8.0,
            radius_lg: 20.0,
            size_selector: 32.0,
            size_field: 30.0,
            border_width: 1.0,
            depth: 0.15,
            density: Density::Normal,
            continuous_corners: false,
            glass: false,
            caption_style: CaptionStyle::Circular,
            focus_ring: FocusRingStyle::Outline,
        }
    }

    pub const fn for_platform(platform: VisualPlatform, glass: bool) -> Self {
        match platform {
            VisualPlatform::MacOs => Self::macos(glass),
            VisualPlatform::Windows => Self::winui(),
            VisualPlatform::Linux => Self::cosmic(),
        }
    }

    pub fn scaled(&self, base: f32) -> Pixels {
        px(base * self.density.scale())
    }

    pub fn selector_height(&self) -> Pixels {
        self.scaled(self.size_selector)
    }

    pub fn field_height(&self) -> Pixels {
        self.scaled(self.size_field)
    }

    pub fn effective_selector_radius(&self) -> f32 {
        if self.caption_style == CaptionStyle::TrafficLights
            && !self.glass
            && self.radius_selector >= 900.0
        {
            6.0
        } else {
            self.radius_selector
        }
    }

    pub fn effective_box_radius(&self) -> f32 {
        if self.caption_style == CaptionStyle::TrafficLights
            && !self.glass
            && (self.radius_box - 14.0).abs() < 0.01
        {
            10.0
        } else {
            self.radius_box
        }
    }

    pub fn to_rust_literal(&self) -> String {
        format!(
            "StyleConfig {{\n\
             \x20   radius_selector: {:.1},\n\
             \x20   radius_field: {:.1},\n\
             \x20   radius_box: {:.1},\n\
             \x20   radius_sm: {:.1},\n\
             \x20   radius_lg: {:.1},\n\
             \x20   size_selector: {:.1},\n\
             \x20   size_field: {:.1},\n\
             \x20   border_width: {:.2},\n\
             \x20   depth: {:.2},\n\
             \x20   density: {},\n\
             \x20   continuous_corners: {},\n\
             \x20   glass: {},\n\
             \x20   caption_style: {},\n\
             \x20   focus_ring: {},\n\
             }}",
            self.radius_selector,
            self.radius_field,
            self.radius_box,
            self.radius_sm,
            self.radius_lg,
            self.size_selector,
            self.size_field,
            self.border_width,
            self.depth,
            self.density.variant_name(),
            self.continuous_corners,
            self.glass,
            self.caption_style.variant_name(),
            self.focus_ring.variant_name(),
        )
    }
}

impl Default for StyleConfig {
    fn default() -> Self {
        Self::for_platform(
            VisualPlatform::host(),
            crate::visual_platform::default_solarium_glass(),
        )
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq)]
struct StyleState {
    override_config: Option<StyleConfig>,
}

impl Global for StyleState {}

pub fn current_style(cx: &App) -> StyleConfig {
    let platform = visual_platform(cx);
    let glass = platform.is_macos() && solarium_glass(cx);
    cx.try_global::<StyleState>()
        .and_then(|s| s.override_config)
        .unwrap_or_else(|| StyleConfig::for_platform(platform, glass))
}

pub fn set_style_override(config: Option<StyleConfig>, cx: &mut App) {
    cx.default_global::<StyleState>().override_config = config;
    cx.refresh_windows();
}

pub fn update_style(cx: &mut App, f: impl FnOnce(&mut StyleConfig)) {
    let mut next = current_style(cx);
    f(&mut next);
    cx.default_global::<StyleState>().override_config = Some(next);
    cx.refresh_windows();
}

pub fn reset_style(cx: &mut App) {
    cx.default_global::<StyleState>().override_config = None;
    cx.refresh_windows();
}

pub trait StyleScale: Copy {
    fn density_scale(self) -> f32;
}

impl StyleScale for Density {
    fn density_scale(self) -> f32 {
        self.scale()
    }
}

impl StyleScale for &StyleConfig {
    fn density_scale(self) -> f32 {
        self.density.scale()
    }
}

#[inline]
fn apply_corner_curve<T: Styled>(el: T, continuous: bool) -> T {
    #[cfg(feature = "gpui-continuous-corners")]
    {
        if continuous {
            el.corner_curve(gpui::CornerCurve::Continuous)
        } else {
            el
        }
    }
    #[cfg(not(feature = "gpui-continuous-corners"))]
    {
        let _ = continuous;
        el
    }
}

pub trait StyleStyled: Styled + Sized {
    fn p_xs(self, s: impl StyleScale) -> Self {
        self.p(px(4.0 * s.density_scale()))
    }

    fn p_sm(self, s: impl StyleScale) -> Self {
        self.p(px(8.0 * s.density_scale()))
    }

    fn p_md(self, s: impl StyleScale) -> Self {
        self.p(px(12.0 * s.density_scale()))
    }

    fn p_lg(self, s: impl StyleScale) -> Self {
        self.p(px(16.0 * s.density_scale()))
    }

    fn px_sm(self, s: impl StyleScale) -> Self {
        self.px(px(8.0 * s.density_scale()))
    }

    fn px_md(self, s: impl StyleScale) -> Self {
        self.px(px(14.0 * s.density_scale()))
    }

    fn py_sm(self, s: impl StyleScale) -> Self {
        self.py(px(4.0 * s.density_scale()))
    }

    fn py_md(self, s: impl StyleScale) -> Self {
        self.py(px(8.0 * s.density_scale()))
    }

    fn m_sm(self, s: impl StyleScale) -> Self {
        self.m(px(8.0 * s.density_scale()))
    }

    fn m_md(self, s: impl StyleScale) -> Self {
        self.m(px(12.0 * s.density_scale()))
    }

    fn gap_xs(self, s: impl StyleScale) -> Self {
        self.gap(px(4.0 * s.density_scale()))
    }

    fn gap_sm(self, s: impl StyleScale) -> Self {
        self.gap(px(8.0 * s.density_scale()))
    }

    fn gap_md(self, s: impl StyleScale) -> Self {
        self.gap(px(12.0 * s.density_scale()))
    }

    fn space_y_sm(self, s: impl StyleScale) -> Self {
        self.flex().flex_col().gap(px(8.0 * s.density_scale()))
    }

    fn space_y_md(self, s: impl StyleScale) -> Self {
        self.flex().flex_col().gap(px(12.0 * s.density_scale()))
    }

    fn rounded_selector(self, s: &StyleConfig) -> Self {
        apply_corner_curve(
            self.rounded(px(s.effective_selector_radius())),
            s.continuous_corners,
        )
    }

    fn rounded_field(self, s: &StyleConfig) -> Self {
        apply_corner_curve(self.rounded(px(s.radius_field)), s.continuous_corners)
    }

    fn rounded_box(self, s: &StyleConfig) -> Self {
        apply_corner_curve(
            self.rounded(px(s.effective_box_radius())),
            s.continuous_corners,
        )
    }

    fn rounded_sm_style(self, s: &StyleConfig) -> Self {
        apply_corner_curve(self.rounded(px(s.radius_sm)), s.continuous_corners)
    }

    fn rounded_lg_style(self, s: &StyleConfig) -> Self {
        apply_corner_curve(self.rounded(px(s.radius_lg)), s.continuous_corners)
    }
}

impl<T: Styled> StyleStyled for T {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn macos_glass_and_pre26_share_exact_style_config_except_glass() {
        let glass = StyleConfig::macos(true);
        let pre26 = StyleConfig::macos(false);
        assert!(glass.glass);
        assert!(!pre26.glass);
        assert_eq!(
            StyleConfig {
                glass: false,
                ..glass
            },
            pre26
        );
    }

    #[test]
    fn density_scales_linearly() {
        assert!((Density::Compact.scale() - 0.85).abs() < 1e-6);
        assert!((Density::Normal.scale() - 1.0).abs() < 1e-6);
        assert!((Density::Spacious.scale() - 1.15).abs() < 1e-6);
    }

    #[test]
    fn style_config_rust_literal_contains_all_fields() {
        let lit = StyleConfig::macos(true).to_rust_literal();
        assert!(lit.starts_with("StyleConfig {"));
        assert!(lit.contains("radius_selector:"));
        assert!(lit.contains("density: Density::Normal"));
        assert!(lit.contains("glass: true"));
        assert!(lit.contains("caption_style: CaptionStyle::TrafficLights"));
        assert!(lit.contains("focus_ring: FocusRingStyle::Halo"));
    }
}
