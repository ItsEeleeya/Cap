use std::ptr::NonNull;

use gpui::{Hsla, Rgba};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2_app_kit::{
    NSAppearance, NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSColor,
    NSSystemColorsDidChangeNotification, NSWindow,
};
use objc2_foundation::{NSNotification, NSNotificationCenter, NSObjectProtocol, NSOperationQueue};

use super::convert::NsColorExt;

pub struct ObserverToken(Retained<ProtocolObject<dyn NSObjectProtocol>>);

impl Drop for ObserverToken {
    fn drop(&mut self) {
        unsafe {
            let observer: &AnyObject = &*(Retained::as_ptr(&self.0).cast::<AnyObject>());
            NSNotificationCenter::defaultCenter().removeObserver(observer);
        }
    }
}

pub fn control_accent_color() -> Option<Hsla> {
    NSColor::controlAccentColor().to_gpui_hsla()
}

pub fn window_background_color(dark: bool) -> Option<Rgba> {
    let appearance_name = unsafe {
        if dark {
            NSAppearanceNameDarkAqua
        } else {
            NSAppearanceNameAqua
        }
    };
    let Some(appearance) = NSAppearance::appearanceNamed(appearance_name) else {
        return NSColor::windowBackgroundColor().to_gpui_rgba();
    };
    let resolved = std::cell::Cell::new(None);
    let block = block2::StackBlock::new(|| {
        resolved.set(NSColor::windowBackgroundColor().to_gpui_rgba());
    });
    appearance.performAsCurrentDrawingAppearance(&block);
    resolved.get()
}

pub fn apply_native_window_background(window: &NSWindow) {
    let color = NSColor::windowBackgroundColor();
    window.setBackgroundColor(Some(&color));
    window.setOpaque(true);
}

pub fn subscribe_system_colors(on_change: flume::Sender<()>) -> ObserverToken {
    let block = block2::RcBlock::new(move |_notification: NonNull<NSNotification>| {
        let _ = on_change.try_send(());
    });
    let token = unsafe {
        NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
            Some(NSSystemColorsDidChangeNotification),
            None,
            Some(&NSOperationQueue::mainQueue()),
            &block,
        )
    };
    ObserverToken(token)
}
