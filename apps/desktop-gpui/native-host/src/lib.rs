#![cfg(target_os = "macos")]

mod bridge;
mod controls;
mod native_view;

use gpui::Pixels;

#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
pub enum NativeLayer {
    #[default]
    Above,
    /// Beneath GPUI's view: GPUI paints over it and it never receives input.
    Below,
}

#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug, Default)]
pub enum ControlSize {
    Mini,
    Small,
    #[default]
    Regular,
    Large,
    ExtraLarge,
}

#[derive(Copy, Clone, PartialEq, Debug)]
pub struct NativeTransform {
    pub translate_x: f64,
    pub translate_y: f64,
    pub scale_x: f64,
    pub scale_y: f64,
    pub rotate_radians: f64,
}

impl Default for NativeTransform {
    fn default() -> Self {
        Self::identity()
    }
}

impl NativeTransform {
    pub const fn identity() -> Self {
        Self {
            translate_x: 0.0,
            translate_y: 0.0,
            scale_x: 1.0,
            scale_y: 1.0,
            rotate_radians: 0.0,
        }
    }

    pub fn translate(x: Pixels, y: Pixels) -> Self {
        Self {
            translate_x: x.to_f64(),
            translate_y: y.to_f64(),
            ..Self::identity()
        }
    }

    pub fn scale(factor: f32) -> Self {
        Self {
            scale_x: f64::from(factor),
            scale_y: f64::from(factor),
            ..Self::identity()
        }
    }

    pub fn scale_xy(x: f32, y: f32) -> Self {
        Self {
            scale_x: f64::from(x),
            scale_y: f64::from(y),
            ..Self::identity()
        }
    }

    pub fn rotate(radians: f32) -> Self {
        Self {
            rotate_radians: f64::from(radians),
            ..Self::identity()
        }
    }

    pub fn rotate_deg(degrees: f32) -> Self {
        Self::rotate(degrees.to_radians())
    }

    pub fn with_translate(mut self, x: Pixels, y: Pixels) -> Self {
        self.translate_x = x.to_f64();
        self.translate_y = y.to_f64();
        self
    }

    pub fn with_scale(mut self, factor: f32) -> Self {
        self.scale_x = f64::from(factor);
        self.scale_y = f64::from(factor);
        self
    }

    pub fn with_scale_xy(mut self, x: f32, y: f32) -> Self {
        self.scale_x = f64::from(x);
        self.scale_y = f64::from(y);
        self
    }

    pub fn with_rotate(mut self, radians: f32) -> Self {
        self.rotate_radians = f64::from(radians);
        self
    }

    pub fn with_rotate_deg(mut self, degrees: f32) -> Self {
        self.rotate_radians = f64::from(degrees.to_radians());
        self
    }

    pub fn is_identity(self) -> bool {
        self == Self::identity()
    }
}

pub use bridge::host::{
    CA_SYNC_CARET, CA_SYNC_GLASS_LENS, CA_SYNC_NATIVE_HOST, NativeHost, NativeValue, Slot,
    set_ca_transaction_sync,
};
pub use bridge::root::{
    NativeCached, NativeOpacity, NativeRoot, native_cached, native_opacity, native_root,
};
pub use controls::{
    ButtonBezel, CheckState, NativeButton, NativeCheckbox, NativeRadio, NativeSlider, NativeSwitch,
    NativeTextField, native_button, native_checkbox, native_combo_box, native_radio,
    native_search_field, native_secure_field, native_slider, native_switch, native_text_field,
};
pub use native_view::{NativeView, native_view};

#[cfg(test)]
mod tests {
    use gpui::px;

    use super::{ControlSize, NativeLayer, NativeTransform};

    #[test]
    fn native_transform_identity_and_builders() {
        let id = NativeTransform::default();
        assert!(id.is_identity());

        let moved = id.with_translate(px(12.0), px(-4.0));
        assert!(!moved.is_identity());
        assert_eq!(moved.translate_x, 12.0);
        assert_eq!(moved.translate_y, -4.0);

        let scaled = id.with_scale(1.25);
        assert!(!scaled.is_identity());
        assert_eq!(scaled.scale_x, 1.25);
        assert_eq!(scaled.scale_y, 1.25);

        let rotated = id.with_rotate_deg(90.0);
        assert!(!rotated.is_identity());
        assert!((rotated.rotate_radians - std::f64::consts::FRAC_PI_2).abs() < 1e-6);

        let combined = NativeTransform::translate(px(4.0), px(8.0))
            .with_scale_xy(1.5, 0.5)
            .with_rotate_deg(45.0);
        assert!(!combined.is_identity());
        assert_eq!(combined.translate_x, 4.0);
        assert_eq!(combined.scale_x, 1.5);
        assert_eq!(combined.scale_y, 0.5);
    }

    #[test]
    fn control_size_and_layer_defaults() {
        assert_eq!(ControlSize::default(), ControlSize::Regular);
        assert_eq!(NativeLayer::default(), NativeLayer::Above);
    }
}
