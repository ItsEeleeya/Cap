mod button;
mod slider;
mod switch;
mod text_field;

use std::ffi::CStr;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;

use gpui::{App, FontWeight, Length, Pixels, Style, Window, px, relative, size};
use objc2::Message;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSControl, NSControlSize, NSFont, NSFontWeight, NSFontWeightBlack, NSFontWeightBold,
    NSFontWeightHeavy, NSFontWeightLight, NSFontWeightMedium, NSFontWeightRegular,
    NSFontWeightSemibold, NSFontWeightThin, NSFontWeightUltraLight, NSImage, NSView,
};
use objc2_foundation::{MainThreadMarker, NSSize, NSString};

use crate::ControlSize;
use crate::NativeLayer;
use crate::bridge::appkit::fitting_size_keyed;
use crate::bridge::host::{NativeHandler, NativeValue, Slot, wire};

pub use button::{
    ButtonBezel, CheckState, NativeButton, NativeCheckbox, NativeRadio, native_button,
    native_checkbox, native_radio,
};
pub use slider::{NativeSlider, native_slider};
pub use switch::{NativeSwitch, native_switch};
pub use text_field::{
    NativeTextField, native_combo_box, native_search_field, native_secure_field, native_text_field,
};

fn axis(reported: f64) -> Length {
    if reported > 0. {
        px(reported as f32).into()
    } else {
        relative(1.).into()
    }
}

fn hash_of(value: impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

fn fitting_size_of(
    class: &'static str,
    inputs: impl Hash,
    measure: impl FnOnce(MainThreadMarker) -> NSSize,
) -> NSSize {
    fitting_size_keyed(class, hash_of(inputs), measure)
}

fn measured(
    class: &'static str,
    inputs: impl Hash,
    measure: impl FnOnce(MainThreadMarker) -> NSSize,
) -> Style {
    let fitting = fitting_size_of(class, inputs, measure);
    Style {
        size: size(axis(fitting.width), axis(fitting.height)),
        ..Default::default()
    }
}

fn with_width(mut style: Style, width: Option<Length>) -> Style {
    if let Some(width) = width {
        style.size.width = width;
    }
    style
}

fn place_control<V>(slot: &Slot, new: impl FnOnce(MainThreadMarker) -> Retained<V>) -> Retained<V>
where
    V: Message + AsRef<NSView> + AsRef<NSControl> + 'static,
{
    slot.place(NativeLayer::Above, |mtm, target| {
        let control = new(mtm);
        let wired: &NSControl = (*control).as_ref();
        wire(wired, target, slot.key);
        control
    })
}

fn sync_enabled(control: &NSControl, enabled: bool) {
    if control.isEnabled() != enabled {
        control.setEnabled(enabled);
    }
}

fn sync_control_size(control: &NSControl, size: ControlSize) {
    let size = NSControlSize::from(size);
    if control.controlSize() != size {
        control.setControlSize(size);
    }
}

fn sync_font_size(control: &NSControl, size: Option<f64>) {
    let Some(size) = size else {
        return;
    };
    if control.font().map(|font| font.pointSize()) != Some(size) {
        control.setFont(Some(&NSFont::systemFontOfSize(size)));
    }
}

fn nsstring_is(text: &NSString, want: &str) -> bool {
    let ptr = text.UTF8String();
    if ptr.is_null() {
        return want.is_empty();
    }
    unsafe { CStr::from_ptr(ptr) }.to_bytes() == want.as_bytes()
}

fn symbol_image(name: &str, description: Option<&str>) -> Option<Retained<NSImage>> {
    NSImage::imageWithSystemSymbolName_accessibilityDescription(
        &NSString::from_str(name),
        description.map(NSString::from_str).as_deref(),
    )
}

fn system_font_size_for(size: ControlSize) -> Pixels {
    px(NSFont::systemFontSizeForControlSize(size.into()) as f32)
}

fn ns_font_weight(weight: FontWeight) -> NSFontWeight {
    unsafe {
        if weight.0 <= 150.0 {
            NSFontWeightUltraLight
        } else if weight.0 <= 250.0 {
            NSFontWeightThin
        } else if weight.0 <= 350.0 {
            NSFontWeightLight
        } else if weight.0 <= 450.0 {
            NSFontWeightRegular
        } else if weight.0 <= 550.0 {
            NSFontWeightMedium
        } else if weight.0 <= 650.0 {
            NSFontWeightSemibold
        } else if weight.0 <= 750.0 {
            NSFontWeightBold
        } else if weight.0 <= 850.0 {
            NSFontWeightHeavy
        } else {
            NSFontWeightBlack
        }
    }
}

fn bool_handler(handler: impl Fn(&bool, &mut Window, &mut App) + 'static) -> NativeHandler {
    Rc::new(move |value, window, cx| {
        if let NativeValue::Bool(on) = value {
            handler(&on, window, cx);
        }
    })
}

fn number_handler(handler: impl Fn(&f64, &mut Window, &mut App) + 'static) -> NativeHandler {
    Rc::new(move |value, window, cx| {
        if let NativeValue::Number(number) = value {
            handler(&number, window, cx);
        }
    })
}
