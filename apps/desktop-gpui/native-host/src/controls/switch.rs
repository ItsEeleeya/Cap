use gpui::{App, ElementId, Hsla, Rgba, Style, Window};
use objc2::{MainThreadOnly, msg_send, sel};
use objc2_app_kit::{NSBackingStoreType, NSColor, NSSwitch, NSWindow, NSWindowStyleMask};
use objc2_foundation::NSRect;

use crate::ControlSize;
use crate::bridge::host::{NativeHandler, Slot, ValueKind, hosted_element};
use crate::controls::{
    CheckState, bool_handler, measured, place_control, sync_control_size, sync_enabled,
};

pub fn native_switch(id: impl Into<ElementId>, on: bool) -> NativeSwitch {
    NativeSwitch {
        id: id.into(),
        on,
        enabled: true,
        control_size: ControlSize::default(),
        tint_color: None,
        on_change: None,
    }
}

pub struct NativeSwitch {
    id: ElementId,
    on: bool,
    enabled: bool,
    control_size: ControlSize,
    tint_color: Option<Hsla>,
    on_change: Option<NativeHandler>,
}

impl NativeSwitch {
    pub fn on_change(mut self, handler: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(bool_handler(handler));
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn control_size(mut self, control_size: ControlSize) -> Self {
        self.control_size = control_size;
        self
    }

    pub fn tint_color(mut self, color: Hsla) -> Self {
        self.tint_color = Some(color);
        self
    }

    fn layout(&self) -> Style {
        measured("NSSwitch", self.control_size, |mtm| {
            // Out of a window, a switch reports its regular size at every control size.
            let window = unsafe {
                NSWindow::initWithContentRect_styleMask_backing_defer(
                    NSWindow::alloc(mtm),
                    NSRect::ZERO,
                    NSWindowStyleMask::Borderless,
                    NSBackingStoreType::Buffered,
                    true,
                )
            };
            unsafe { window.setReleasedWhenClosed(false) };
            let switch = NSSwitch::new(mtm);
            switch.setControlSize(self.control_size.into());
            if let Some(content) = window.contentView() {
                content.addSubview(&switch);
            }
            switch.fittingSize()
        })
    }

    fn paint(&mut self, slot: Slot, _: &mut Window, _: &mut App) {
        let switch = place_control(&slot, NSSwitch::new);
        let wanted = CheckState::from(self.on).to_native();
        sync_control_size(&switch, self.control_size);
        if switch.state() != wanted {
            switch.setState(wanted);
        }
        sync_enabled(&switch, self.enabled);
        if let Some(color) = self.tint_color {
            let rgba = Rgba::from(color);
            let ns_color = NSColor::colorWithSRGBRed_green_blue_alpha(
                f64::from(rgba.r),
                f64::from(rgba.g),
                f64::from(rgba.b),
                f64::from(rgba.a),
            );
            unsafe {
                let responds_tint: bool =
                    msg_send![&*switch, respondsToSelector: sel!(setTintColor:)];
                if responds_tint {
                    let _: () = msg_send![&*switch, setTintColor: &*ns_color];
                } else {
                    let responds_content: bool =
                        msg_send![&*switch, respondsToSelector: sel!(setContentTintColor:)];
                    if responds_content {
                        let _: () = msg_send![&*switch, setContentTintColor: &*ns_color];
                    }
                }
            }
        }
        slot.on_change(ValueKind::Bool, self.on_change.take());
    }
}

hosted_element!(NativeSwitch);
