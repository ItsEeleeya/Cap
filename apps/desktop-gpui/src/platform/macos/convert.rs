use gpui::{Hsla, Rgba};
use objc2::rc::Retained;
use objc2_app_kit::{NSColor, NSColorSpace};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SrgbColor(pub Rgba);

impl From<SrgbColor> for Rgba {
    fn from(value: SrgbColor) -> Self {
        value.0
    }
}

impl From<SrgbColor> for Hsla {
    fn from(value: SrgbColor) -> Self {
        value.0.into()
    }
}

impl From<Rgba> for SrgbColor {
    fn from(value: Rgba) -> Self {
        Self(value)
    }
}

impl From<Hsla> for SrgbColor {
    fn from(value: Hsla) -> Self {
        Self(value.into())
    }
}

impl TryFrom<&NSColor> for SrgbColor {
    type Error = ();

    fn try_from(color: &NSColor) -> Result<Self, Self::Error> {
        let srgb = color
            .colorUsingColorSpace(&NSColorSpace::sRGBColorSpace())
            .ok_or(())?;
        Ok(Self(Rgba {
            r: srgb.redComponent() as f32,
            g: srgb.greenComponent() as f32,
            b: srgb.blueComponent() as f32,
            a: srgb.alphaComponent() as f32,
        }))
    }
}

impl From<SrgbColor> for Retained<NSColor> {
    fn from(value: SrgbColor) -> Self {
        NSColor::colorWithSRGBRed_green_blue_alpha(
            f64::from(value.0.r),
            f64::from(value.0.g),
            f64::from(value.0.b),
            f64::from(value.0.a),
        )
    }
}

pub trait NsColorExt {
    fn to_gpui_rgba(&self) -> Option<Rgba>;
    fn to_gpui_hsla(&self) -> Option<Hsla>;
}

impl NsColorExt for NSColor {
    fn to_gpui_rgba(&self) -> Option<Rgba> {
        SrgbColor::try_from(self).ok().map(Into::into)
    }

    fn to_gpui_hsla(&self) -> Option<Hsla> {
        SrgbColor::try_from(self).ok().map(Into::into)
    }
}
