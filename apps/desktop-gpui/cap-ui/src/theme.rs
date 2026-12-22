use gpui::{App, BoxShadow, Global, Hsla, Rgba, Window, WindowAppearance, point, px, rgb, rgba};

use crate::platform;
use crate::style::{self, StyleConfig};
use crate::visual_platform::{self, VisualPlatform};

const CAP_LIGHT_ACCENT: u32 = 0x3B82F6;
const CAP_DARK_ACCENT: u32 = 0x0A84FF;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Appearance {
    Light,
    Dark,
}

impl Appearance {
    pub fn from_window(appearance: WindowAppearance) -> Self {
        match appearance {
            WindowAppearance::Light | WindowAppearance::VibrantLight => Self::Light,
            WindowAppearance::Dark | WindowAppearance::VibrantDark => Self::Dark,
        }
    }

    pub const fn is_dark(self) -> bool {
        matches!(self, Self::Dark)
    }

    pub const fn variant_name(self) -> &'static str {
        match self {
            Self::Light => "Appearance::Light",
            Self::Dark => "Appearance::Dark",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ThemePreference {
    #[default]
    System,
    Light,
    Dark,
}

impl ThemePreference {
    pub const ALL: &'static [Self] = &[Self::System, Self::Light, Self::Dark];

    pub const fn label(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Light => "Light",
            Self::Dark => "Dark",
        }
    }

    pub const fn resolve(self, system: Appearance) -> Appearance {
        match self {
            Self::System => system,
            Self::Light => Appearance::Light,
            Self::Dark => Appearance::Dark,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RgbaHex(pub u32);

impl From<RgbaHex> for Rgba {
    fn from(hex: RgbaHex) -> Self {
        rgb(hex.0)
    }
}

impl From<RgbaHex> for Hsla {
    fn from(hex: RgbaHex) -> Self {
        rgb(hex.0).into()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum AccentSource {
    #[default]
    System,
    Cap,
    Custom(RgbaHex),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum FontChoice {
    #[default]
    System,
    Geist,
}

impl FontChoice {
    pub const fn family_name(self, platform: VisualPlatform) -> &'static str {
        match self {
            Self::System => match platform {
                VisualPlatform::MacOs | VisualPlatform::Windows => ".SystemUIFont",
                VisualPlatform::Linux => "Geist",
            },
            Self::Geist => "Geist",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ThemePresetId {
    #[default]
    CapDefault,
    Midnight,
    Aurora,
    Dusk,
    Paper,
    Mist,
}

impl ThemePresetId {
    pub const ALL: &'static [Self] = &[
        Self::CapDefault,
        Self::Midnight,
        Self::Aurora,
        Self::Dusk,
        Self::Paper,
        Self::Mist,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::CapDefault => "Cap Default",
            Self::Midnight => "Midnight",
            Self::Aurora => "Aurora",
            Self::Dusk => "Dusk",
            Self::Paper => "Paper",
            Self::Mist => "Mist",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GradientStop {
    pub color: Rgba,
    pub position: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GradientGeometry {
    Linear {
        angle_deg: f32,
    },
    Radial {
        center_x: f32,
        center_y: f32,
        radius: f32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BackdropBlendMode {
    Normal,
    SoftLight,
    Overlay,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GradientBackdrop {
    pub stops: &'static [GradientStop],
    pub geometry: GradientGeometry,
    pub opacity: f32,
    pub blend: BackdropBlendMode,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WindowBackdrop {
    NativeWindow,
    Gradient(GradientBackdrop),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResolvedAccent {
    pub base: Hsla,
    pub ink: Hsla,
    pub fill: Hsla,
    pub fill_lit: Hsla,
    pub soft_wash: Hsla,
    pub focus_ring: Hsla,
}

impl ResolvedAccent {
    pub fn resolve(base: Hsla, appearance: Appearance) -> Self {
        let base_rgba: Rgba = base.into();
        let [l, a, b] = cap_gpui_kernels::backdrop::linear_srgb_to_oklab(
            cap_gpui_kernels::backdrop::srgb_to_linear(base_rgba.r),
            cap_gpui_kernels::backdrop::srgb_to_linear(base_rgba.g),
            cap_gpui_kernels::backdrop::srgb_to_linear(base_rgba.b),
        );

        let oklab_hsla = |target_l: f32, chroma_scale: f32, alpha: f32| -> Hsla {
            let [lr, lg, lb] = cap_gpui_kernels::backdrop::oklab_to_linear_srgb(
                target_l.clamp(0.0, 1.0),
                a * chroma_scale,
                b * chroma_scale,
            );
            let mut hsla: Hsla = Rgba {
                r: cap_gpui_kernels::backdrop::linear_to_srgb(lr),
                g: cap_gpui_kernels::backdrop::linear_to_srgb(lg),
                b: cap_gpui_kernels::backdrop::linear_to_srgb(lb),
                a: 1.0,
            }
            .into();
            hsla.a = alpha;
            hsla
        };

        let ink = match appearance {
            Appearance::Light => oklab_hsla(l.min(0.46), 1.0, 1.0),
            Appearance::Dark => oklab_hsla(l.max(0.76), 0.92, 1.0),
        };
        let fill = oklab_hsla(l.clamp(0.42, 0.50), 1.0, 1.0);
        let fill_lit = oklab_hsla(l.clamp(0.47, 0.56), 1.0, 1.0);
        let soft_wash = Hsla {
            a: match appearance {
                Appearance::Light => 0.14,
                Appearance::Dark => 0.24,
            },
            ..base
        };
        let focus_ring = Hsla {
            a: match appearance {
                Appearance::Light => 0.55,
                Appearance::Dark => 0.65,
            },
            ..base
        };

        Self {
            base: Hsla { a: 1.0, ..base },
            ink,
            fill,
            fill_lit,
            soft_wash,
            focus_ring,
        }
    }

    pub fn cap_default(appearance: Appearance) -> Self {
        let base: Hsla = match appearance {
            Appearance::Light => rgb(CAP_LIGHT_ACCENT).into(),
            Appearance::Dark => rgb(CAP_DARK_ACCENT).into(),
        };
        Self::resolve(base, appearance)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColorRole {
    pub base: Hsla,
    pub foreground: Hsla,
    pub soft: Hsla,
}

impl ColorRole {
    pub fn from_base(base: Hsla, appearance: Appearance) -> Self {
        let resolved = ResolvedAccent::resolve(base, appearance);
        Self {
            base: resolved.fill,
            foreground: gpui::white(),
            soft: resolved.soft_wash,
        }
    }

    fn format_rust_literal(&self, indent: &str) -> String {
        format!(
            "ColorRole {{\n\
             {indent}    base: {},\n\
             {indent}    foreground: {},\n\
             {indent}    soft: {},\n\
             {indent}}}",
            format_hsla_literal(self.base),
            format_hsla_literal(self.foreground),
            format_hsla_literal(self.soft),
        )
    }
}

pub fn format_hsla_literal(color: Hsla) -> String {
    let c: Rgba = color.into();
    let r = (c.r.clamp(0.0, 1.0) * 255.0).round() as u32;
    let g = (c.g.clamp(0.0, 1.0) * 255.0).round() as u32;
    let b = (c.b.clamp(0.0, 1.0) * 255.0).round() as u32;
    let a = (c.a.clamp(0.0, 1.0) * 255.0).round() as u32;
    if a == 255 {
        format!("rgb(0x{r:02X}{g:02X}{b:02X}).into()")
    } else {
        format!("rgba(0x{r:02X}{g:02X}{b:02X}{a:02X}).into()")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ColorOverrides {
    pub background: Option<Hsla>,
    pub foreground: Option<Hsla>,
    pub content_primary: Option<Hsla>,
    pub content_secondary: Option<Hsla>,
    pub content_tertiary: Option<Hsla>,
    pub content_elevated: Option<Hsla>,
    pub divider: Option<Hsla>,
    pub focus: Option<Hsla>,
    pub default_base: Option<Hsla>,
    pub secondary_base: Option<Hsla>,
    pub success_base: Option<Hsla>,
    pub warning_base: Option<Hsla>,
    pub danger_base: Option<Hsla>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColorTheme {
    pub appearance: Appearance,
    pub background: Hsla,
    pub foreground: Hsla,
    pub content_primary: Hsla,
    pub content_secondary: Hsla,
    pub content_tertiary: Hsla,
    pub content_elevated: Hsla,
    pub overlay: Hsla,
    pub divider: Hsla,
    pub focus: Hsla,
    pub default: ColorRole,
    pub primary: ColorRole,
    pub secondary: ColorRole,
    pub success: ColorRole,
    pub warning: ColorRole,
    pub danger: ColorRole,
    pub backdrop: WindowBackdrop,
}

impl ColorTheme {
    pub fn resolve(
        appearance: Appearance,
        preset: ThemePresetId,
        accent: ResolvedAccent,
        platform: VisualPlatform,
        glass: bool,
        overrides: ColorOverrides,
    ) -> Self {
        let backdrop = backdrop_for(preset, appearance);

        let background = overrides.background.unwrap_or_else(|| {
            if let Some(native) = platform::system_window_background(appearance.is_dark())
                && platform.is_macos()
                && preset == ThemePresetId::CapDefault
            {
                return native.into();
            }
            match (platform, appearance) {
                (VisualPlatform::Windows, Appearance::Light) => rgb(0xF3F3F3).into(),
                (VisualPlatform::Windows, Appearance::Dark) => rgb(0x202020).into(),
                (VisualPlatform::Linux, Appearance::Light) => rgb(0xF5F5F5).into(),
                (VisualPlatform::Linux, Appearance::Dark) => rgb(0x1B1B1B).into(),
                (_, Appearance::Light) => rgb(0xF5F5F7).into(),
                (_, Appearance::Dark) => rgb(0x18181B).into(),
            }
        });

        let foreground = overrides.foreground.unwrap_or_else(|| match appearance {
            Appearance::Light => rgb(0x18181B).into(),
            Appearance::Dark => rgb(0xF4F4F5).into(),
        });

        let content_primary =
            overrides
                .content_primary
                .unwrap_or_else(|| match (platform, appearance) {
                    (VisualPlatform::MacOs, Appearance::Light) if glass => rgba(0xFFFFFFB8).into(),
                    (VisualPlatform::MacOs, Appearance::Dark) if glass => rgba(0x26262BB0).into(),
                    (VisualPlatform::Windows, Appearance::Light) => rgba(0xFFFFFFE8).into(),
                    (VisualPlatform::Windows, Appearance::Dark) => rgba(0x2B2B2BE8).into(),
                    (VisualPlatform::Linux, Appearance::Light) => rgb(0xFFFFFF).into(),
                    (VisualPlatform::Linux, Appearance::Dark) => rgb(0x242424).into(),
                    (_, Appearance::Light) => rgba(0xFFFFFFDE).into(),
                    (_, Appearance::Dark) => rgba(0x242429D8).into(),
                });

        let content_secondary =
            overrides
                .content_secondary
                .unwrap_or_else(|| match (platform, appearance) {
                    (VisualPlatform::Linux, Appearance::Light) => rgb(0xFFFFFF).into(),
                    (VisualPlatform::Linux, Appearance::Dark) => rgb(0x242424).into(),
                    (_, Appearance::Light) => rgba(0xFFFFFFB8).into(),
                    (_, Appearance::Dark) => rgba(0x141418C8).into(),
                });

        let content_tertiary = overrides
            .content_tertiary
            .unwrap_or_else(|| match appearance {
                Appearance::Light => rgba(0x0000001A).into(),
                Appearance::Dark => rgba(0xFFFFFF24).into(),
            });

        let content_elevated =
            overrides
                .content_elevated
                .unwrap_or_else(|| match (platform, appearance) {
                    (VisualPlatform::Linux, Appearance::Light) => rgb(0xE8E8E8).into(),
                    (VisualPlatform::Linux, Appearance::Dark) => rgb(0x2E2E2E).into(),
                    (_, Appearance::Light) => rgba(0xFFFFFFF2).into(),
                    (_, Appearance::Dark) => rgba(0xFFFFFF14).into(),
                });

        let overlay = match appearance {
            Appearance::Light => rgba(0x00000038).into(),
            Appearance::Dark => rgba(0x00000072).into(),
        };

        let divider = overrides.divider.unwrap_or_else(|| match appearance {
            Appearance::Light => rgba(0x0000001A).into(),
            Appearance::Dark => rgba(0xFFFFFF1E).into(),
        });

        let focus = overrides.focus.unwrap_or(accent.focus_ring);

        let default_base = overrides.default_base.unwrap_or(content_elevated);
        let default = ColorRole {
            base: default_base,
            foreground,
            soft: match appearance {
                Appearance::Light => rgba(0x0000000B).into(),
                Appearance::Dark => rgba(0xFFFFFF20).into(),
            },
        };

        let primary = ColorRole {
            base: accent.fill,
            foreground: gpui::white(),
            soft: accent.soft_wash,
        };

        let secondary_raw = overrides
            .secondary_base
            .unwrap_or_else(|| match appearance {
                Appearance::Light => rgb(0x7828C8).into(),
                Appearance::Dark => rgb(0x9353D3).into(),
            });
        let secondary = ColorRole::from_base(secondary_raw, appearance);

        let success_raw = overrides.success_base.unwrap_or_else(|| match appearance {
            Appearance::Light => rgb(0x17C964).into(),
            Appearance::Dark => rgb(0x17C964).into(),
        });
        let success = ColorRole::from_base(success_raw, appearance);

        let warning_raw = overrides.warning_base.unwrap_or_else(|| match appearance {
            Appearance::Light => rgb(0xF5A524).into(),
            Appearance::Dark => rgb(0xF5A524).into(),
        });
        let warning = ColorRole::from_base(warning_raw, appearance);

        let danger_raw = overrides.danger_base.unwrap_or_else(|| match appearance {
            Appearance::Light => rgb(0xDC2626).into(),
            Appearance::Dark => rgb(0xEF4444).into(),
        });
        let danger = ColorRole {
            base: danger_raw,
            foreground: gpui::white(),
            soft: Hsla {
                a: match appearance {
                    Appearance::Light => 0.14,
                    Appearance::Dark => 0.24,
                },
                ..danger_raw
            },
        };

        Self {
            appearance,
            background,
            foreground,
            content_primary,
            content_secondary,
            content_tertiary,
            content_elevated,
            overlay,
            divider,
            focus,
            default,
            primary,
            secondary,
            success,
            warning,
            danger,
            backdrop,
        }
    }

    pub fn text_muted(&self) -> Hsla {
        match self.appearance {
            Appearance::Light => rgb(0x63636B).into(),
            Appearance::Dark => rgb(0xA1A1AA).into(),
        }
    }

    pub fn to_rust_literal(&self) -> String {
        let backdrop_lit = match self.backdrop {
            WindowBackdrop::NativeWindow => "WindowBackdrop::NativeWindow",
            WindowBackdrop::Gradient(_) => "WindowBackdrop::NativeWindow",
        };
        format!(
            "ColorTheme {{\n\
             \x20   appearance: {},\n\
             \x20   background: {},\n\
             \x20   foreground: {},\n\
             \x20   content_primary: {},\n\
             \x20   content_secondary: {},\n\
             \x20   content_tertiary: {},\n\
             \x20   content_elevated: {},\n\
             \x20   overlay: {},\n\
             \x20   divider: {},\n\
             \x20   focus: {},\n\
             \x20   default: {},\n\
             \x20   primary: {},\n\
             \x20   secondary: {},\n\
             \x20   success: {},\n\
             \x20   warning: {},\n\
             \x20   danger: {},\n\
             \x20   backdrop: {backdrop_lit},\n\
             }}",
            self.appearance.variant_name(),
            format_hsla_literal(self.background),
            format_hsla_literal(self.foreground),
            format_hsla_literal(self.content_primary),
            format_hsla_literal(self.content_secondary),
            format_hsla_literal(self.content_tertiary),
            format_hsla_literal(self.content_elevated),
            format_hsla_literal(self.overlay),
            format_hsla_literal(self.divider),
            format_hsla_literal(self.focus),
            self.default.format_rust_literal("    "),
            self.primary.format_rust_literal("    "),
            self.secondary.format_rust_literal("    "),
            self.success.format_rust_literal("    "),
            self.warning.format_rust_literal("    "),
            self.danger.format_rust_literal("    "),
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThemeState {
    pub preference: ThemePreference,
    pub accent_source: AccentSource,
    pub system_accent: Option<Hsla>,
    pub font: FontChoice,
    pub light_preset: ThemePresetId,
    pub dark_preset: ThemePresetId,
    pub light_overrides: ColorOverrides,
    pub dark_overrides: ColorOverrides,
}

impl Default for ThemeState {
    fn default() -> Self {
        Self::new(ThemePreference::System, None)
    }
}

impl ThemeState {
    pub fn new(preference: ThemePreference, system_accent: Option<Hsla>) -> Self {
        Self {
            preference,
            accent_source: AccentSource::System,
            system_accent,
            font: FontChoice::System,
            light_preset: ThemePresetId::CapDefault,
            dark_preset: ThemePresetId::CapDefault,
            light_overrides: ColorOverrides::default(),
            dark_overrides: ColorOverrides::default(),
        }
    }

    pub const fn preset_for(self, appearance: Appearance) -> ThemePresetId {
        match appearance {
            Appearance::Light => self.light_preset,
            Appearance::Dark => self.dark_preset,
        }
    }

    pub const fn overrides_for(self, appearance: Appearance) -> ColorOverrides {
        match appearance {
            Appearance::Light => self.light_overrides,
            Appearance::Dark => self.dark_overrides,
        }
    }

    pub fn resolve_accent(self, appearance: Appearance) -> ResolvedAccent {
        match self.accent_source {
            AccentSource::System => self
                .system_accent
                .map(|accent| ResolvedAccent::resolve(accent, appearance))
                .unwrap_or_else(|| ResolvedAccent::cap_default(appearance)),
            AccentSource::Cap => ResolvedAccent::cap_default(appearance),
            AccentSource::Custom(hex) => ResolvedAccent::resolve(hex.into(), appearance),
        }
    }
}

impl Global for ThemeState {}

pub fn init(preference: ThemePreference, cx: &mut App) {
    let system_accent = platform::system_accent_color();
    cx.set_global(ThemeState::new(preference, system_accent));
}

pub fn current_state(cx: &App) -> ThemeState {
    cx.try_global::<ThemeState>().copied().unwrap_or_else(|| {
        ThemeState::new(ThemePreference::System, platform::system_accent_color())
    })
}

pub fn set_preference(preference: ThemePreference, cx: &mut App) {
    let mut state = current_state(cx);
    state.preference = preference;
    cx.set_global(state);
    cx.refresh_windows();
}

pub fn set_accent_source(source: AccentSource, cx: &mut App) {
    let mut state = current_state(cx);
    state.accent_source = source;
    cx.set_global(state);
    cx.refresh_windows();
}

pub fn set_font_choice(font: FontChoice, cx: &mut App) {
    let mut state = current_state(cx);
    state.font = font;
    cx.set_global(state);
    cx.refresh_windows();
}

pub fn set_light_preset(preset: ThemePresetId, cx: &mut App) {
    let mut state = current_state(cx);
    state.light_preset = preset;
    cx.set_global(state);
    cx.refresh_windows();
}

pub fn set_dark_preset(preset: ThemePresetId, cx: &mut App) {
    let mut state = current_state(cx);
    state.dark_preset = preset;
    cx.set_global(state);
    cx.refresh_windows();
}

pub fn update_color_overrides(
    appearance: Appearance,
    cx: &mut App,
    f: impl FnOnce(&mut ColorOverrides),
) {
    let mut state = current_state(cx);
    match appearance {
        Appearance::Light => f(&mut state.light_overrides),
        Appearance::Dark => f(&mut state.dark_overrides),
    }
    cx.set_global(state);
    cx.refresh_windows();
}

pub fn reset_color_overrides(cx: &mut App) {
    let mut state = current_state(cx);
    state.light_overrides = ColorOverrides::default();
    state.dark_overrides = ColorOverrides::default();
    cx.set_global(state);
    cx.refresh_windows();
}

pub fn refresh_system_colors(cx: &mut App) -> bool {
    let next_accent = platform::system_accent_color();
    let mut state = current_state(cx);
    if state.system_accent != next_accent {
        state.system_accent = next_accent;
        cx.set_global(state);
        cx.refresh_windows();
        true
    } else {
        false
    }
}

const fn const_rgb(hex: u32) -> Rgba {
    let [_, r, g, b] = hex.to_be_bytes();
    Rgba {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a: 1.0,
    }
}

pub fn backdrop_for(preset: ThemePresetId, appearance: Appearance) -> WindowBackdrop {
    const MIDNIGHT_DARK: &[GradientStop] = &[
        GradientStop {
            color: const_rgb(0x0b1020),
            position: 0.0,
        },
        GradientStop {
            color: const_rgb(0x131932),
            position: 0.55,
        },
        GradientStop {
            color: const_rgb(0x0d1018),
            position: 1.0,
        },
    ];
    const MIDNIGHT_LIGHT: &[GradientStop] = &[
        GradientStop {
            color: const_rgb(0xe8eefc),
            position: 0.0,
        },
        GradientStop {
            color: const_rgb(0xf2f4fa),
            position: 1.0,
        },
    ];
    const AURORA_DARK: &[GradientStop] = &[
        GradientStop {
            color: const_rgb(0x0b1a20),
            position: 0.0,
        },
        GradientStop {
            color: const_rgb(0x121828),
            position: 0.55,
        },
        GradientStop {
            color: const_rgb(0x181326),
            position: 1.0,
        },
    ];
    const AURORA_LIGHT: &[GradientStop] = &[
        GradientStop {
            color: const_rgb(0xe4f5f2),
            position: 0.0,
        },
        GradientStop {
            color: const_rgb(0xedf0fb),
            position: 0.55,
        },
        GradientStop {
            color: const_rgb(0xf5ecfa),
            position: 1.0,
        },
    ];
    const DUSK_DARK: &[GradientStop] = &[
        GradientStop {
            color: const_rgb(0x1f141c),
            position: 0.0,
        },
        GradientStop {
            color: const_rgb(0x161422),
            position: 0.6,
        },
        GradientStop {
            color: const_rgb(0x0f1016),
            position: 1.0,
        },
    ];
    const DUSK_LIGHT: &[GradientStop] = &[
        GradientStop {
            color: const_rgb(0xfbeee8),
            position: 0.0,
        },
        GradientStop {
            color: const_rgb(0xf4eef8),
            position: 1.0,
        },
    ];
    const PAPER_LIGHT: &[GradientStop] = &[
        GradientStop {
            color: const_rgb(0xfaf6ef),
            position: 0.0,
        },
        GradientStop {
            color: const_rgb(0xf3eee6),
            position: 1.0,
        },
    ];
    const PAPER_DARK: &[GradientStop] = &[
        GradientStop {
            color: const_rgb(0x191714),
            position: 0.0,
        },
        GradientStop {
            color: const_rgb(0x121110),
            position: 1.0,
        },
    ];
    const MIST_LIGHT: &[GradientStop] = &[
        GradientStop {
            color: const_rgb(0xedf2f7),
            position: 0.0,
        },
        GradientStop {
            color: const_rgb(0xf6f8fa),
            position: 1.0,
        },
    ];
    const MIST_DARK: &[GradientStop] = &[
        GradientStop {
            color: const_rgb(0x12171d),
            position: 0.0,
        },
        GradientStop {
            color: const_rgb(0x0e1115),
            position: 1.0,
        },
    ];

    match (preset, appearance) {
        (ThemePresetId::CapDefault, _) => WindowBackdrop::NativeWindow,
        (ThemePresetId::Midnight, Appearance::Dark) => WindowBackdrop::Gradient(GradientBackdrop {
            stops: MIDNIGHT_DARK,
            geometry: GradientGeometry::Linear { angle_deg: 155.0 },
            opacity: 0.78,
            blend: BackdropBlendMode::Normal,
        }),
        (ThemePresetId::Midnight, Appearance::Light) => {
            WindowBackdrop::Gradient(GradientBackdrop {
                stops: MIDNIGHT_LIGHT,
                geometry: GradientGeometry::Linear { angle_deg: 155.0 },
                opacity: 0.65,
                blend: BackdropBlendMode::Normal,
            })
        }
        (ThemePresetId::Aurora, Appearance::Dark) => WindowBackdrop::Gradient(GradientBackdrop {
            stops: AURORA_DARK,
            geometry: GradientGeometry::Linear { angle_deg: 135.0 },
            opacity: 0.80,
            blend: BackdropBlendMode::Normal,
        }),
        (ThemePresetId::Aurora, Appearance::Light) => WindowBackdrop::Gradient(GradientBackdrop {
            stops: AURORA_LIGHT,
            geometry: GradientGeometry::Linear { angle_deg: 135.0 },
            opacity: 0.68,
            blend: BackdropBlendMode::Normal,
        }),
        (ThemePresetId::Dusk, Appearance::Dark) => WindowBackdrop::Gradient(GradientBackdrop {
            stops: DUSK_DARK,
            geometry: GradientGeometry::Radial {
                center_x: 0.25,
                center_y: 0.15,
                radius: 1.15,
            },
            opacity: 0.78,
            blend: BackdropBlendMode::Normal,
        }),
        (ThemePresetId::Dusk, Appearance::Light) => WindowBackdrop::Gradient(GradientBackdrop {
            stops: DUSK_LIGHT,
            geometry: GradientGeometry::Radial {
                center_x: 0.25,
                center_y: 0.15,
                radius: 1.15,
            },
            opacity: 0.65,
            blend: BackdropBlendMode::Normal,
        }),
        (ThemePresetId::Paper, Appearance::Light) => WindowBackdrop::Gradient(GradientBackdrop {
            stops: PAPER_LIGHT,
            geometry: GradientGeometry::Linear { angle_deg: 180.0 },
            opacity: 0.72,
            blend: BackdropBlendMode::SoftLight,
        }),
        (ThemePresetId::Paper, Appearance::Dark) => WindowBackdrop::Gradient(GradientBackdrop {
            stops: PAPER_DARK,
            geometry: GradientGeometry::Linear { angle_deg: 180.0 },
            opacity: 0.72,
            blend: BackdropBlendMode::SoftLight,
        }),
        (ThemePresetId::Mist, Appearance::Light) => WindowBackdrop::Gradient(GradientBackdrop {
            stops: MIST_LIGHT,
            geometry: GradientGeometry::Linear { angle_deg: 170.0 },
            opacity: 0.60,
            blend: BackdropBlendMode::Normal,
        }),
        (ThemePresetId::Mist, Appearance::Dark) => WindowBackdrop::Gradient(GradientBackdrop {
            stops: MIST_DARK,
            geometry: GradientGeometry::Linear { angle_deg: 170.0 },
            opacity: 0.68,
            blend: BackdropBlendMode::Normal,
        }),
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Theme {
    pub appearance: Appearance,
    pub preset: ThemePresetId,
    pub accent: ResolvedAccent,
    pub font_family: &'static str,
    pub platform: VisualPlatform,
    pub solarium_glass: bool,
    pub style: StyleConfig,
    pub colors: ColorTheme,
}

impl Theme {
    pub fn for_window(window: &Window, cx: &App) -> Self {
        let state = current_state(cx);
        let system = Appearance::from_window(window.appearance());
        let appearance = state.preference.resolve(system);
        let platform = visual_platform::visual_platform(cx);
        let style = style::current_style(cx);
        let glass = style.glass;
        let preset = state.preset_for(appearance);
        let accent = state.resolve_accent(appearance);
        let colors = ColorTheme::resolve(
            appearance,
            preset,
            accent,
            platform,
            glass,
            state.overrides_for(appearance),
        );
        Self {
            appearance,
            preset,
            accent,
            font_family: state.font.family_name(platform),
            platform,
            solarium_glass: glass,
            style,
            colors,
        }
    }

    pub fn resolve(
        state: ThemeState,
        system: Appearance,
        platform: VisualPlatform,
        solarium_glass: bool,
    ) -> Self {
        let appearance = state.preference.resolve(system);
        let preset = state.preset_for(appearance);
        let accent = state.resolve_accent(appearance);
        let style = StyleConfig::for_platform(platform, solarium_glass);
        let colors = ColorTheme::resolve(
            appearance,
            preset,
            accent,
            platform,
            style.glass,
            state.overrides_for(appearance),
        );
        Self {
            appearance,
            preset,
            accent,
            font_family: state.font.family_name(platform),
            platform,
            solarium_glass: style.glass,
            style,
            colors,
        }
    }

    pub fn backdrop(self) -> WindowBackdrop {
        self.colors.backdrop
    }

    pub fn shell_bg(self) -> Hsla {
        self.colors.background
    }

    pub fn sidebar_bg(self) -> Hsla {
        self.colors.content_secondary
    }

    pub fn card_bg(self) -> Hsla {
        self.colors.content_primary
    }

    pub fn control_bg(self) -> Hsla {
        self.colors.default.base
    }

    pub fn control_hover_bg(self) -> Hsla {
        self.colors.default.soft
    }

    pub fn track_bg(self) -> Hsla {
        self.colors.content_tertiary
    }

    pub fn text(self) -> Hsla {
        self.colors.foreground
    }

    pub fn text_muted(self) -> Hsla {
        self.colors.text_muted()
    }

    pub fn border(self) -> Hsla {
        self.colors.divider
    }

    pub fn border_strong(self) -> Hsla {
        match self.appearance {
            Appearance::Light => rgba(0x00000038).into(),
            Appearance::Dark => rgba(0xFFFFFF40).into(),
        }
    }

    pub fn destructive(self) -> Hsla {
        self.colors.danger.base
    }
}

pub trait ControlTheme {
    fn is_dark(&self) -> bool;
    fn toggle_off_fill(&self) -> Hsla;
    fn toggle_on_fill(&self) -> Hsla;

    fn toggle_settings_off_fill(&self) -> Hsla {
        if self.is_dark() {
            gpui::hsla(0., 0., 1., 0.16)
        } else {
            gpui::hsla(0., 0., 0., 0.13)
        }
    }

    fn toggle_settings_on_fill(&self) -> Hsla {
        self.toggle_on_fill()
    }

    fn toggle_glass_off_fill(&self) -> Hsla {
        self.toggle_off_fill()
    }

    fn toggle_disabled_off_fill(&self) -> Hsla {
        self.toggle_off_fill()
    }

    fn slider_track_fill(&self) -> Hsla;
    fn slider_accent_fill(&self) -> Hsla;
    fn slider_disabled_fill(&self) -> Hsla;
}

impl ControlTheme for Theme {
    fn is_dark(&self) -> bool {
        self.appearance.is_dark()
    }

    fn toggle_off_fill(&self) -> Hsla {
        self.track_bg()
    }

    fn toggle_on_fill(&self) -> Hsla {
        self.colors.primary.base
    }

    fn slider_track_fill(&self) -> Hsla {
        self.track_bg()
    }

    fn slider_accent_fill(&self) -> Hsla {
        self.colors.primary.base
    }

    fn slider_disabled_fill(&self) -> Hsla {
        self.text_muted()
    }
}

pub fn thumb_shadow() -> Vec<BoxShadow> {
    vec![
        BoxShadow {
            color: gpui::hsla(0., 0., 0., 0.14),
            offset: point(px(0.), px(1.)),
            blur_radius: px(5.),
            spread_radius: px(0.),
            inset: false,
        },
        BoxShadow {
            color: gpui::hsla(0., 0., 0., 0.10),
            offset: point(px(0.), px(2.)),
            blur_radius: px(6.),
            spread_radius: px(0.),
            inset: false,
        },
    ]
}

pub fn mix_rgba(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let t = t.clamp(0.0, 1.0);
    Rgba {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: a.a + (b.a - a.a) * t,
    }
}

pub fn blend_hsla(a: Hsla, b: Hsla, t: f32) -> Hsla {
    mix_rgba(Rgba::from(a), Rgba::from(b), t).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn independent_light_and_dark_presets() {
        let mut state = ThemeState::new(ThemePreference::System, None);
        state.light_preset = ThemePresetId::Paper;
        state.dark_preset = ThemePresetId::Midnight;
        assert_eq!(state.preset_for(Appearance::Light), ThemePresetId::Paper);
        assert_eq!(state.preset_for(Appearance::Dark), ThemePresetId::Midnight);
    }

    #[test]
    fn resolved_accent_is_contrast_safe_in_light_and_dark() {
        let bright_yellow: Hsla = rgb(0xFFEE00).into();
        let light = ResolvedAccent::resolve(bright_yellow, Appearance::Light);
        let dark = ResolvedAccent::resolve(bright_yellow, Appearance::Dark);
        assert!(light.ink.l < 0.65);
        assert!(dark.ink.l > 0.55);
    }

    #[test]
    fn cap_default_uses_native_window_backdrop() {
        assert_eq!(
            backdrop_for(ThemePresetId::CapDefault, Appearance::Dark),
            WindowBackdrop::NativeWindow
        );
        assert!(matches!(
            backdrop_for(ThemePresetId::Aurora, Appearance::Dark),
            WindowBackdrop::Gradient(_)
        ));
    }

    #[test]
    fn color_theme_rust_literal_contains_heroui_fields() {
        let accent = ResolvedAccent::cap_default(Appearance::Dark);
        let colors = ColorTheme::resolve(
            Appearance::Dark,
            ThemePresetId::CapDefault,
            accent,
            VisualPlatform::MacOs,
            true,
            ColorOverrides::default(),
        );
        let lit = colors.to_rust_literal();
        assert!(lit.starts_with("ColorTheme {"));
        assert!(lit.contains("content_primary:"));
        assert!(lit.contains("content_elevated:"));
        assert!(lit.contains("primary: ColorRole {"));
        assert!(lit.contains("danger: ColorRole {"));
        assert!(lit.contains("rgb(0x") || lit.contains("rgba(0x"));
    }
}
