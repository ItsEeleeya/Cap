use gpui::{App, DefiniteLength, Length, Styled};

use crate::i18n::Locale;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LinuxDesktop {
    Adwaita,
    Breeze,
    Cosmic,
    Generic,
}

impl LinuxDesktop {
    pub fn detect() -> Self {
        #[cfg(target_os = "linux")]
        {
            static DETECTED: std::sync::OnceLock<LinuxDesktop> = std::sync::OnceLock::new();
            *DETECTED.get_or_init(|| {
                let raw = std::env::var("XDG_CURRENT_DESKTOP")
                    .or_else(|_| std::env::var("XDG_SESSION_DESKTOP"))
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                if raw.contains("gnome") || raw.contains("ubuntu") || raw.contains("pantheon") {
                    Self::Adwaita
                } else if raw.contains("kde") || raw.contains("plasma") {
                    Self::Breeze
                } else if raw.contains("cosmic") {
                    Self::Cosmic
                } else {
                    Self::Generic
                }
            })
        }
        #[cfg(not(target_os = "linux"))]
        {
            Self::Adwaita
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VisualPlatform {
    MacOs,
    Windows,
    Linux,
}

impl VisualPlatform {
    pub const fn host() -> Self {
        #[cfg(target_os = "macos")]
        {
            Self::MacOs
        }
        #[cfg(target_os = "windows")]
        {
            Self::Windows
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            Self::Linux
        }
    }

    pub const fn is_macos(self) -> bool {
        matches!(self, Self::MacOs)
    }

    pub const fn is_windows(self) -> bool {
        matches!(self, Self::Windows)
    }

    pub const fn is_linux(self) -> bool {
        matches!(self, Self::Linux)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LayoutDirection {
    Ltr,
    Rtl,
}

impl LayoutDirection {
    pub const fn from_locale(_locale: Locale) -> Self {
        Self::Ltr
    }

    pub const fn is_rtl(self) -> bool {
        matches!(self, Self::Rtl)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CaptionSide {
    Leading,
    Trailing,
}

impl VisualPlatform {
    pub const fn caption_side(self, direction: LayoutDirection) -> CaptionSide {
        let base = match self {
            Self::MacOs => CaptionSide::Leading,
            Self::Windows | Self::Linux => CaptionSide::Trailing,
        };
        if direction.is_rtl() {
            match base {
                CaptionSide::Leading => CaptionSide::Trailing,
                CaptionSide::Trailing => CaptionSide::Leading,
            }
        } else {
            base
        }
    }
}

#[cfg(feature = "cap-ui-tuning")]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct VisualOverrides {
    pub platform: Option<VisualPlatform>,
    pub linux_desktop: Option<LinuxDesktop>,
    pub direction: Option<LayoutDirection>,
}

#[cfg(feature = "cap-ui-tuning")]
impl gpui::Global for VisualOverrides {}

#[inline(always)]
pub fn visual_platform(cx: &App) -> VisualPlatform {
    #[cfg(feature = "cap-ui-tuning")]
    {
        cx.try_global::<VisualOverrides>()
            .and_then(|overrides| overrides.platform)
            .unwrap_or_else(VisualPlatform::host)
    }
    #[cfg(not(feature = "cap-ui-tuning"))]
    {
        let _ = cx;
        VisualPlatform::host()
    }
}

#[inline(always)]
pub fn linux_desktop(cx: &App) -> LinuxDesktop {
    #[cfg(feature = "cap-ui-tuning")]
    {
        cx.try_global::<VisualOverrides>()
            .and_then(|overrides| overrides.linux_desktop)
            .unwrap_or_else(LinuxDesktop::detect)
    }
    #[cfg(not(feature = "cap-ui-tuning"))]
    {
        let _ = cx;
        LinuxDesktop::detect()
    }
}

#[inline(always)]
pub fn layout_direction(cx: &App) -> LayoutDirection {
    #[cfg(feature = "cap-ui-tuning")]
    {
        cx.try_global::<VisualOverrides>()
            .and_then(|overrides| overrides.direction)
            .unwrap_or_else(|| LayoutDirection::from_locale(crate::i18n::current()))
    }
    #[cfg(not(feature = "cap-ui-tuning"))]
    {
        let _ = cx;
        LayoutDirection::from_locale(crate::i18n::current())
    }
}

#[cfg(feature = "cap-ui-tuning")]
pub fn set_visual_platform(platform: Option<VisualPlatform>, cx: &mut App) {
    cx.default_global::<VisualOverrides>().platform = platform;
    crate::app_windows::broadcast_theme(cx);
}

#[cfg(feature = "cap-ui-tuning")]
pub fn set_linux_desktop(desktop: Option<LinuxDesktop>, cx: &mut App) {
    cx.default_global::<VisualOverrides>().linux_desktop = desktop;
    crate::app_windows::broadcast_theme(cx);
}

#[cfg(feature = "cap-ui-tuning")]
pub fn set_layout_direction(direction: Option<LayoutDirection>, cx: &mut App) {
    cx.default_global::<VisualOverrides>().direction = direction;
    crate::app_windows::broadcast_theme(cx);
}

#[cfg(feature = "cap-ui-tuning")]
pub fn clear_overrides(cx: &mut App) {
    cx.set_global(VisualOverrides::default());
    crate::app_windows::broadcast_theme(cx);
}

pub trait RtlStyled: Styled + Sized {
    fn flex_row_dir(self, direction: LayoutDirection) -> Self {
        if direction.is_rtl() {
            self.flex_row_reverse()
        } else {
            self.flex_row()
        }
    }

    fn ps(self, direction: LayoutDirection, value: impl Into<DefiniteLength> + Clone) -> Self {
        if direction.is_rtl() {
            self.pr(value)
        } else {
            self.pl(value)
        }
    }

    fn pe(self, direction: LayoutDirection, value: impl Into<DefiniteLength> + Clone) -> Self {
        if direction.is_rtl() {
            self.pl(value)
        } else {
            self.pr(value)
        }
    }

    fn ms(self, direction: LayoutDirection, value: impl Into<Length> + Clone) -> Self {
        if direction.is_rtl() {
            self.mr(value)
        } else {
            self.ml(value)
        }
    }

    fn me(self, direction: LayoutDirection, value: impl Into<Length> + Clone) -> Self {
        if direction.is_rtl() {
            self.ml(value)
        } else {
            self.mr(value)
        }
    }

    fn border_s_1(self, direction: LayoutDirection) -> Self {
        if direction.is_rtl() {
            self.border_r_1()
        } else {
            self.border_l_1()
        }
    }

    fn border_e_1(self, direction: LayoutDirection) -> Self {
        if direction.is_rtl() {
            self.border_l_1()
        } else {
            self.border_r_1()
        }
    }
}

impl<T: Styled> RtlStyled for T {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caption_side_flips_in_rtl() {
        assert_eq!(
            VisualPlatform::MacOs.caption_side(LayoutDirection::Ltr),
            CaptionSide::Leading
        );
        assert_eq!(
            VisualPlatform::MacOs.caption_side(LayoutDirection::Rtl),
            CaptionSide::Trailing
        );
        assert_eq!(
            VisualPlatform::Windows.caption_side(LayoutDirection::Ltr),
            CaptionSide::Trailing
        );
        assert_eq!(
            VisualPlatform::Windows.caption_side(LayoutDirection::Rtl),
            CaptionSide::Leading
        );
    }
}
