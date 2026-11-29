#![allow(non_snake_case)]

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ptr::{self, NonNull};
use std::sync::Once;

use block2::{DynBlock, RcBlock, StackBlock};
use gpui::{
    AnyWindowHandle, App, AsyncWindowContext, Bounds, Global, Hsla, Pixels, Point, Rgba,
    WeakEntity, Window,
};
use objc2::rc::{Retained, Weak};
use objc2::runtime::{AnyClass, AnyObject, Bool, Imp, NSObject, ProtocolObject, Sel};
use objc2::{
    AnyThread, ClassType, DefinedClass, Encode, MainThreadOnly, available, define_class, ffi,
    msg_send, sel,
};
use objc2_app_kit::{
    NSAppearanceCustomization, NSApplication, NSBezierPath, NSColor, NSColorSpace, NSFont,
    NSFontAttributeName, NSFontWeight, NSFontWeightBlack, NSFontWeightBold, NSFontWeightHeavy,
    NSFontWeightLight, NSFontWeightMedium, NSFontWeightRegular, NSFontWeightSemibold,
    NSFontWeightThin, NSFontWeightUltraLight, NSImage, NSMenu, NSMenuItem, NSMenuItemValidation,
    NSPasteboard, NSPasteboardType, NSPasteboardTypeString, NSPopover, NSSharingServicePicker,
    NSSpeechSynthesizer, NSTextInsertionIndicator, NSTextInsertionIndicatorAutomaticModeOptions,
    NSTextInsertionIndicatorDisplayMode, NSTextPreview, NSTextView, NSView, NSWindowOrderingMode,
    NSWritingToolsBehavior, NSWritingToolsCoordinator,
    NSWritingToolsCoordinatorAnimationParameters, NSWritingToolsCoordinatorContext,
    NSWritingToolsCoordinatorContextScope, NSWritingToolsCoordinatorDelegate,
    NSWritingToolsCoordinatorState, NSWritingToolsCoordinatorTextAnimation,
    NSWritingToolsCoordinatorTextReplacementReason,
};
use objc2_foundation::{
    MainThreadMarker, NSArray, NSAttributedString, NSAttributedStringKey, NSBundle, NSDictionary,
    NSObjectProtocol, NSOperationQueue, NSPoint, NSRange, NSRect, NSRectEdge, NSSize, NSString,
    NSUndoManager, NSValue, ns_string,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use super::{ContextAction, ContextMenuState, LookupTarget};
use crate::ui::TextInputState;

const TAG_UNDO: isize = 1;
const TAG_REDO: isize = 2;
const TAG_CUT: isize = 3;
const TAG_COPY: isize = 4;
const TAG_PASTE: isize = 5;
const TAG_DELETE: isize = 6;
const TAG_SELECT_ALL: isize = 7;
const TAG_UPPERCASE: isize = 8;
const TAG_LOWERCASE: isize = 9;
const TAG_CAPITALIZE: isize = 10;
const TAG_LOOKUP: isize = 11;
const TAG_SHARE: isize = 13;
const TAG_SPEAK_START: isize = 14;
const TAG_SPEAK_STOP: isize = 15;
const TAG_WRITING_TOOLS_SHOW: isize = 16;
const TAG_WRITING_TOOLS_PROOFREAD: isize = 17;
const TAG_WRITING_TOOLS_REWRITE: isize = 18;

const WT_ACTION_SHOW: isize = 0;
const WT_ACTION_PROOFREAD: isize = 1;
const WT_ACTION_REWRITE: isize = 2;

thread_local! {
    static SPEECH_SYNTHESIZER: RefCell<Option<Retained<NSSpeechSynthesizer>>> = const { RefCell::new(None) };
    static WRITING_TOOLS_ANCHOR_RECTS: RefCell<HashMap<usize, NSRect>> = RefCell::new(HashMap::new());
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NativeMenuEffect {
    Lookup,
    Share,
    StartSpeaking,
    StopSpeaking,
    WritingTools(isize),
}

impl ContextAction {
    fn from_tag(tag: isize) -> Option<Self> {
        match tag {
            TAG_UNDO => Some(Self::Undo),
            TAG_REDO => Some(Self::Redo),
            TAG_CUT => Some(Self::Cut),
            TAG_COPY => Some(Self::Copy),
            TAG_PASTE => Some(Self::Paste),
            TAG_DELETE => Some(Self::Delete),
            TAG_SELECT_ALL => Some(Self::SelectAll),
            TAG_UPPERCASE => Some(Self::Uppercase),
            TAG_LOWERCASE => Some(Self::Lowercase),
            TAG_CAPITALIZE => Some(Self::Capitalize),
            _ => None,
        }
    }
}

fn gpui_view(window: &Window) -> Option<Retained<NSView>> {
    let handle = HasWindowHandle::window_handle(window).ok()?;
    let RawWindowHandle::AppKit(appkit) = handle.as_raw() else {
        return None;
    };
    unsafe { Retained::retain(appkit.ns_view.as_ptr().cast::<NSView>()) }
}

fn resolve_nscolor(window: &Window, pick: fn() -> Retained<NSColor>) -> Option<Hsla> {
    let view = gpui_view(window)?;
    let appearance = NSAppearanceCustomization::effectiveAppearance(&*view);
    let result: Cell<Option<Hsla>> = Cell::new(None);
    let block = StackBlock::new(|| {
        let color = pick();
        if let Some(srgb) = color.colorUsingColorSpace(&NSColorSpace::sRGBColorSpace()) {
            let rgba = Rgba {
                r: srgb.redComponent() as f32,
                g: srgb.greenComponent() as f32,
                b: srgb.blueComponent() as f32,
                a: srgb.alphaComponent() as f32,
            };
            result.set(Some(Hsla::from(rgba)));
        }
    });
    appearance.performAsCurrentDrawingAppearance(&block);
    result.get()
}

pub fn system_selection_color(window: &Window) -> Option<Hsla> {
    let pick = if window.is_window_active() {
        NSColor::selectedTextBackgroundColor
    } else {
        NSColor::unemphasizedSelectedTextBackgroundColor
    };
    resolve_nscolor(window, pick)
}

pub fn system_accent_color(window: &Window) -> Option<Hsla> {
    resolve_nscolor(window, NSColor::controlAccentColor)
}

struct CaretIndicatorEntry {
    indicator: Retained<NSTextInsertionIndicator>,
    last_frame: Option<NSRect>,
    visible: bool,
    synced_with_transaction: bool,
}

#[derive(Default)]
struct CaretIndicators(HashMap<AnyWindowHandle, CaretIndicatorEntry>);
impl Global for CaretIndicators {}

fn ensure_indicator<'a>(
    window: &mut Window,
    view: &NSView,
    cx: &'a mut App,
) -> Option<&'a mut CaretIndicatorEntry> {
    if !available!(macos = 14.0) {
        return None;
    }
    let mtm = MainThreadMarker::new()?;
    let handle = Window::window_handle(window);
    let exists = cx
        .try_global::<CaretIndicators>()
        .is_some_and(|map| map.0.contains_key(&handle));

    if !exists {
        let indicator = NSTextInsertionIndicator::initWithFrame(
            mtm.alloc::<NSTextInsertionIndicator>(),
            NSRect::ZERO,
        );
        indicator.setDisplayMode(NSTextInsertionIndicatorDisplayMode::Hidden);
        indicator
            .setAutomaticModeOptions(NSTextInsertionIndicatorAutomaticModeOptions::ShowEffectsView);
        indicator.setColor(None);

        // Default insertion places the dictation glow behind the opaque GPUI Metal view.
        // Insert it inside GPUI's view just below the caret indicator so it stays visible.
        let weak_indicator: Weak<NSTextInsertionIndicator> = Weak::from_retained(&indicator);
        let inserter = RcBlock::new(move |effects_view: NonNull<NSView>| {
            if let Some(ind) = weak_indicator.load()
                && let Some(superview) = unsafe { ind.superview() }
            {
                let effects = unsafe { effects_view.as_ref() };
                superview.addSubview_positioned_relativeTo(
                    effects,
                    NSWindowOrderingMode::Below,
                    Some(&ind),
                );
            }
        });
        indicator.setEffectsViewInserter(Some(&inserter));
        view.addSubview(&indicator);

        if cx.try_global::<CaretIndicators>().is_none() {
            cx.on_window_closed(|cx, closed| {
                cx.default_global::<CaretIndicators>()
                    .0
                    .retain(|handle, entry| {
                        let open = handle.window_id() != closed;
                        if !open {
                            entry.indicator.removeFromSuperview();
                        }
                        open
                    });
            })
            .detach();
        }
        cx.default_global::<CaretIndicators>().0.insert(
            handle,
            CaretIndicatorEntry {
                indicator,
                last_frame: None,
                visible: false,
                synced_with_transaction: false,
            },
        );
    }

    let entry = cx.default_global::<CaretIndicators>().0.get_mut(&handle)?;
    if unsafe { entry.indicator.superview() }.is_none() {
        view.addSubview(&entry.indicator);
    }
    Some(entry)
}

fn to_appkit_rect(view: &NSView, bounds: Bounds<Pixels>) -> NSRect {
    let x = bounds.origin.x.to_f64();
    let y = bounds.origin.y.to_f64();
    let w = bounds.size.width.to_f64();
    let h = bounds.size.height.to_f64();
    if view.isFlipped() {
        NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
    } else {
        let view_height = view.bounds().size.height;
        NSRect::new(NSPoint::new(x, view_height - y - h), NSSize::new(w, h))
    }
}

fn to_appkit_point(view: &NSView, pos: Point<Pixels>) -> NSPoint {
    let x = pos.x.to_f64();
    let y = pos.y.to_f64();
    if view.isFlipped() {
        NSPoint::new(x, y)
    } else {
        let view_height = view.bounds().size.height;
        NSPoint::new(x, view_height - y)
    }
}

pub fn show_native_caret(
    window: &mut Window,
    caret_bounds: Bounds<Pixels>,
    content_mask: Bounds<Pixels>,
    cx: &mut App,
) -> bool {
    if !available!(macos = 14.0) {
        return false;
    }
    let clipped = caret_bounds.intersect(&content_mask);
    if !window.is_window_active()
        || clipped.size.width <= gpui::px(0.)
        || clipped.size.height <= gpui::px(0.)
    {
        hide_native_caret(window, cx);
        return true;
    }
    let Some(view) = gpui_view(window) else {
        return false;
    };
    let Some(entry) = ensure_indicator(window, &view, cx) else {
        return false;
    };

    let caret_rect = Bounds::new(
        gpui::point(caret_bounds.origin.x - gpui::px(1.0), caret_bounds.origin.y),
        gpui::size(gpui::px(2.0), caret_bounds.size.height),
    );
    let frame = to_appkit_rect(&view, caret_rect);
    let moved = entry.last_frame != Some(frame);
    if moved {
        entry.indicator.setFrame(frame);
        entry.last_frame = Some(frame);
    }
    let became_visible = !entry.visible;
    if became_visible {
        entry
            .indicator
            .setDisplayMode(NSTextInsertionIndicatorDisplayMode::Automatic);
        entry.visible = true;
    }
    let wants_sync = moved || became_visible;
    if wants_sync != entry.synced_with_transaction {
        window.set_presents_with_transaction(wants_sync);
        entry.synced_with_transaction = wants_sync;
    }
    true
}

pub fn hide_native_caret(window: &Window, cx: &mut App) {
    if !available!(macos = 14.0) || !cx.has_global::<CaretIndicators>() {
        return;
    }
    let handle = Window::window_handle(window);
    if let Some(entry) = cx.global_mut::<CaretIndicators>().0.get_mut(&handle) {
        if entry.visible {
            entry
                .indicator
                .setDisplayMode(NSTextInsertionIndicatorDisplayMode::Hidden);
            entry.visible = false;
        }
        if entry.synced_with_transaction {
            window.set_presents_with_transaction(false);
            entry.synced_with_transaction = false;
        }
    }
}

struct MenuTargetIvars {
    chosen: Cell<Option<ContextAction>>,
    effect: Cell<Option<NativeMenuEffect>>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "CapTextContextMenuTarget"]
    #[ivars = MenuTargetIvars]
    struct MenuTarget;

    impl MenuTarget {
        #[unsafe(method(performAction:))]
        fn perform_action(&self, sender: &NSMenuItem) {
            let tag = sender.tag();
            if let Some(action) = ContextAction::from_tag(tag) {
                self.ivars().chosen.set(Some(action));
            } else {
                let effect = match tag {
                    TAG_LOOKUP => Some(NativeMenuEffect::Lookup),
                    TAG_SHARE => Some(NativeMenuEffect::Share),
                    TAG_SPEAK_START => Some(NativeMenuEffect::StartSpeaking),
                    TAG_SPEAK_STOP => Some(NativeMenuEffect::StopSpeaking),
                    TAG_WRITING_TOOLS_SHOW => {
                        Some(NativeMenuEffect::WritingTools(WT_ACTION_SHOW))
                    }
                    TAG_WRITING_TOOLS_PROOFREAD => {
                        Some(NativeMenuEffect::WritingTools(WT_ACTION_PROOFREAD))
                    }
                    TAG_WRITING_TOOLS_REWRITE => {
                        Some(NativeMenuEffect::WritingTools(WT_ACTION_REWRITE))
                    }
                    _ => None,
                };
                self.ivars().effect.set(effect);
            }
        }
    }
);

impl MenuTarget {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(MenuTargetIvars {
            chosen: Cell::new(None),
            effect: Cell::new(None),
        });
        unsafe { msg_send![super(this), init] }
    }
}

fn make_item_with_image(
    mtm: MainThreadMarker,
    title: &str,
    tag: isize,
    enabled: bool,
    target: &MenuTarget,
    image: Option<&NSImage>,
) -> Retained<NSMenuItem> {
    let title = NSString::from_str(title);
    let empty = NSString::from_str("");
    let item = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            mtm.alloc::<NSMenuItem>(),
            &title,
            Some(sel!(performAction:)),
            &empty,
        )
    };
    unsafe {
        item.setTarget(Some(target));
    }
    item.setTag(tag);
    item.setEnabled(enabled);
    if let Some(image) = image {
        item.setImage(Some(image));
    }
    item
}

fn make_item(
    mtm: MainThreadMarker,
    title: &str,
    tag: isize,
    enabled: bool,
    target: &MenuTarget,
    symbol: Option<&str>,
) -> Retained<NSMenuItem> {
    let image = symbol.and_then(|symbol_name| {
        NSImage::imageWithSystemSymbolName_accessibilityDescription(
            &NSString::from_str(symbol_name),
            None,
        )
    });
    make_item_with_image(mtm, title, tag, enabled, target, image.as_deref())
}

fn appkit_localized(key: &str, table: &str) -> String {
    let bundle = unsafe { NSBundle::bundleForClass(NSTextView::class()) };
    let ns_key = NSString::from_str(key);
    let ns_table = NSString::from_str(table);
    bundle
        .localizedStringForKey_value_table(&ns_key, Some(&ns_key), Some(&ns_table))
        .to_string()
}

fn undo_redo_titles(mtm: MainThreadMarker) -> (String, String) {
    let manager = NSUndoManager::new(mtm);
    let empty = NSString::from_str("");
    let undo = manager
        .undoMenuTitleForUndoActionName(&empty)
        .to_string()
        .trim()
        .to_string();
    let redo = manager
        .redoMenuTitleForUndoActionName(&empty)
        .to_string()
        .trim()
        .to_string();
    (
        if undo.is_empty() {
            "Undo".to_string()
        } else {
            undo
        },
        if redo.is_empty() {
            "Redo".to_string()
        } else {
            redo
        },
    )
}

fn localized_lookup_title(word: &str) -> String {
    let webcore = NSBundle::bundleWithIdentifier(ns_string!("com.apple.WebCore")).or_else(|| {
        NSBundle::bundleWithPath(ns_string!(
            "/System/Library/Frameworks/WebKit.framework/Versions/A/Frameworks/WebCore.framework"
        ))
    });
    let key = ns_string!("Look Up “%@”");
    let template = webcore
        .map(|bundle| {
            bundle
                .localizedStringForKey_value_table(key, Some(key), None)
                .to_string()
        })
        .unwrap_or_else(|| "Look Up “%@”".to_string());
    template.replacen("%@", word, 1)
}

struct DefaultMenuItemMeta {
    title: String,
    image: Option<Retained<NSImage>>,
}

fn find_default_item(menu: &NSMenu, action: Sel) -> Option<DefaultMenuItemMeta> {
    for item in menu.itemArray() {
        if item.action() == Some(action) {
            return Some(DefaultMenuItemMeta {
                title: item.title().to_string(),
                image: item.image(),
            });
        }
    }
    None
}

fn find_default_submenu(
    menu: &NSMenu,
    child_action: Sel,
) -> Option<(DefaultMenuItemMeta, Retained<NSMenu>)> {
    for item in menu.itemArray() {
        if let Some(sub) = item.submenu()
            && find_default_item(&sub, child_action).is_some()
        {
            return Some((
                DefaultMenuItemMeta {
                    title: item.title().to_string(),
                    image: item.image(),
                },
                sub,
            ));
        }
    }
    None
}

struct ServicesMenuViewIvars {
    selected_text: RefCell<Option<String>>,
    editable: Cell<bool>,
    active_input: RefCell<Option<WeakEntity<TextInputState>>>,
    window_cx: AsyncWindowContext,
}

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "CapTextServicesMenuView"]
    #[ivars = ServicesMenuViewIvars]
    struct ServicesMenuView;

    impl ServicesMenuView {
        #[unsafe(method(hitTest:))]
        fn hit_test(&self, _point: NSPoint) -> *mut NSView {
            ptr::null_mut()
        }

        #[unsafe(method(validRequestorForSendType:returnType:))]
        fn valid_requestor_for_send_type_return_type(
            &self,
            send_type: Option<&NSPasteboardType>,
            return_type: Option<&NSPasteboardType>,
        ) -> *mut AnyObject {
            let is_string_type = |ty: &NSPasteboardType| unsafe {
                ty.isEqualToString(NSPasteboardTypeString)
                    || ty.isEqualToString(ns_string!("NSStringPboardType"))
            };
            let has_selection = self.ivars().selected_text.borrow().is_some();
            let editable = self.ivars().editable.get();

            let send_ok = match send_type {
                None => true,
                Some(ty) => has_selection && is_string_type(ty),
            };
            let return_ok = match return_type {
                None => true,
                Some(ty) => editable && is_string_type(ty),
            };
            if send_ok && return_ok && (send_type.is_some() || return_type.is_some()) {
                return (self as *const Self as *mut Self).cast();
            }
            if let Some(next) = unsafe { self.nextResponder() } {
                let next_ptr: *mut AnyObject = unsafe {
                    msg_send![
                        &*next,
                        validRequestorForSendType: send_type,
                        returnType: return_type
                    ]
                };
                return next_ptr;
            }
            ptr::null_mut()
        }

        #[unsafe(method(writeSelectionToPasteboard:types:))]
        fn write_selection_to_pasteboard_types(
            &self,
            pboard: &NSPasteboard,
            types: &NSArray<NSPasteboardType>,
        ) -> Bool {
            let Some(text) = self.ivars().selected_text.borrow().clone() else {
                return Bool::NO;
            };
            let wants_string = types.iter().any(|ty| unsafe {
                ty.isEqualToString(NSPasteboardTypeString)
                    || ty.isEqualToString(ns_string!("NSStringPboardType"))
            });
            if !wants_string {
                return Bool::NO;
            }
            pboard.clearContents();
            let ok = pboard.setString_forType(&NSString::from_str(&text), unsafe {
                NSPasteboardTypeString
            });
            Bool::new(ok)
        }

        #[unsafe(method(readSelectionFromPasteboard:))]
        fn read_selection_from_pasteboard(&self, pboard: &NSPasteboard) -> Bool {
            if !self.ivars().editable.get() {
                return Bool::NO;
            }
            let Some(ns_text) = pboard.stringForType(unsafe { NSPasteboardTypeString }) else {
                return Bool::NO;
            };
            let replacement = ns_text.to_string();
            let Some(weak_input) = self.ivars().active_input.borrow().clone() else {
                return Bool::NO;
            };
            let mut window_cx = self.ivars().window_cx.clone();
            let _ = window_cx.update(|_window, cx| {
                if let Some(entity) = weak_input.upgrade() {
                    entity.update(cx, |input, cx| {
                        input.replace_selection_from_service(&replacement, cx);
                    });
                }
            });
            Bool::YES
        }
    }
);

impl ServicesMenuView {
    fn new(mtm: MainThreadMarker, window_cx: AsyncWindowContext) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(ServicesMenuViewIvars {
            selected_text: RefCell::new(None),
            editable: Cell::new(false),
            active_input: RefCell::new(None),
            window_cx,
        });
        unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] }
    }
}

#[derive(Default)]
struct ServicesMenuViews(HashMap<AnyWindowHandle, Retained<ServicesMenuView>>);
impl Global for ServicesMenuViews {}

fn services_menu_view_for_window(
    window: &mut Window,
    view: &NSView,
    mtm: MainThreadMarker,
    cx: &mut App,
) -> Retained<ServicesMenuView> {
    static REGISTER_SERVICES: Once = Once::new();
    REGISTER_SERVICES.call_once(|| {
        let app = NSApplication::sharedApplication(mtm);
        let types = NSArray::from_slice(&[unsafe { NSPasteboardTypeString }]);
        app.registerServicesMenuSendTypes_returnTypes(&types, &types);
    });

    let handle = Window::window_handle(window);
    if cx.try_global::<ServicesMenuViews>().is_none() {
        cx.on_window_closed(|cx, closed| {
            cx.default_global::<ServicesMenuViews>()
                .0
                .retain(|handle, services_view| {
                    let open = handle.window_id() != closed;
                    if !open {
                        services_view.removeFromSuperview();
                    }
                    open
                });
        })
        .detach();
    }

    let window_cx = window.to_async(cx);
    let services_view = cx
        .default_global::<ServicesMenuViews>()
        .0
        .entry(handle)
        .or_insert_with(|| ServicesMenuView::new(mtm, window_cx))
        .clone();
    if unsafe { services_view.superview() }.is_none() {
        view.addSubview(&services_view);
    }
    services_view
}

fn is_speaking() -> bool {
    SPEECH_SYNTHESIZER.with(|slot| {
        slot.borrow()
            .as_ref()
            .is_some_and(|synth| synth.isSpeaking())
    })
}

fn start_speaking(text: &str) {
    SPEECH_SYNTHESIZER.with(|slot| {
        let mut guard = slot.borrow_mut();
        let synth = guard.get_or_insert_with(NSSpeechSynthesizer::new);
        synth.startSpeakingString(&NSString::from_str(text));
    });
}

fn stop_speaking() {
    SPEECH_SYNTHESIZER.with(|slot| {
        if let Some(synth) = slot.borrow().as_ref() {
            synth.stopSpeaking();
        }
    });
}

fn ns_font_weight(weight: f32) -> NSFontWeight {
    unsafe {
        match weight as i32 {
            ..=149 => NSFontWeightUltraLight,
            150..=249 => NSFontWeightThin,
            250..=349 => NSFontWeightLight,
            350..=449 => NSFontWeightRegular,
            450..=549 => NSFontWeightMedium,
            550..=649 => NSFontWeightSemibold,
            650..=749 => NSFontWeightBold,
            750..=849 => NSFontWeightHeavy,
            _ => NSFontWeightBlack,
        }
    }
}

fn ns_font_for_target(target: &LookupTarget) -> Retained<NSFont> {
    let size = target.font_size.max(1.0) as f64;
    let weight = ns_font_weight(target.font_weight);
    let family = target.font_family.as_str();
    if !family.is_empty()
        && family != ".SystemUIFont"
        && family != ".AppleSystemUIFont"
        && let Some(font) = NSFont::fontWithName_size(&NSString::from_str(family), size)
    {
        return font;
    }
    NSFont::systemFontOfSize_weight(size, weight)
}

fn show_lookup_in_view(view: &NSView, target: &LookupTarget) {
    let font = ns_font_for_target(target);
    let font_obj: &AnyObject = font.as_ref();
    let attrs = NSDictionary::<NSAttributedStringKey, AnyObject>::from_slices(
        &[unsafe { NSFontAttributeName }],
        &[font_obj],
    );
    let attr_str = unsafe {
        NSAttributedString::initWithString_attributes(
            NSAttributedString::alloc(),
            &NSString::from_str(&target.text),
            Some(&attrs),
        )
    };
    let pt = to_appkit_point(view, target.baseline_origin);
    view.showDefinitionForAttributedString_atPoint(Some(&attr_str), pt);
}

pub fn show_lookup(window: &Window, target: LookupTarget) {
    if MainThreadMarker::new().is_none() {
        return;
    }
    let Some(view) = gpui_view(window) else {
        return;
    };
    let payload = RefCell::new(Some((view, target)));
    // Defer outside GPUI's event handler so AppKit's nested Look Up runloop
    // cannot collide with GPUI's `AppCell` borrow (e.g., Editor playback timers).
    let block = RcBlock::new(move || {
        let Some((view, target)) = payload.borrow_mut().take() else {
            return;
        };
        show_lookup_in_view(&view, &target);
    });
    unsafe {
        NSOperationQueue::mainQueue().addOperationWithBlock(&block);
    }
}

pub fn show_text_context_menu(
    window: &mut Window,
    position: Point<Pixels>,
    state: ContextMenuState,
    on_action: impl FnOnce(ContextAction, &mut Window, &mut App) + 'static,
    cx: &mut App,
) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let Some(view) = gpui_view(window) else {
        return;
    };
    let services_view = services_menu_view_for_window(window, &view, mtm, cx);
    services_view.ivars().selected_text.replace(
        state
            .selected_text
            .as_deref()
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned),
    );
    services_view.ivars().editable.set(!state.disabled);
    services_view
        .ivars()
        .active_input
        .replace(Some(state.input.clone()));
    let event = NSApplication::sharedApplication(mtm).currentEvent();
    let window_cx = window.to_async(cx);
    let payload = RefCell::new(Some((
        view,
        services_view,
        event,
        state,
        on_action,
        window_cx,
    )));
    // Defer outside GPUI's mouse handler so `NSMenu`'s modal tracking loop and
    // Look Up / Share popovers never run while `AppCell` is mutably borrowed.
    let block = RcBlock::new(move || {
        let Some((view, services_view, event, state, on_action, mut window_cx)) =
            payload.borrow_mut().take()
        else {
            return;
        };
        let Some(action) =
            run_text_context_menu(&view, &services_view, event.as_deref(), position, &state)
        else {
            return;
        };
        let _ = window_cx.update(|window, cx| on_action(action, window, cx));
    });
    unsafe {
        NSOperationQueue::mainQueue().addOperationWithBlock(&block);
    }
}

fn run_text_context_menu(
    view: &NSView,
    services_view: &ServicesMenuView,
    event: Option<&objc2_app_kit::NSEvent>,
    position: Point<Pixels>,
    state: &ContextMenuState,
) -> Option<ContextAction> {
    let mtm = MainThreadMarker::new()?;
    let target = MenuTarget::new(mtm);
    let default_menu: Option<Retained<NSMenu>> =
        unsafe { msg_send![NSTextView::class(), defaultMenu] };

    let menu = NSMenu::initWithTitle(mtm.alloc::<NSMenu>(), &NSString::from_str(""));
    menu.setAutoenablesItems(false);

    let lookup_target = state.lookup.as_ref().filter(|t| !t.text.is_empty());
    if let Some(lookup) = lookup_target {
        let title = localized_lookup_title(&lookup.text);
        menu.addItem(&make_item(mtm, &title, TAG_LOOKUP, true, &target, None));
        menu.addItem(&NSMenuItem::separatorItem(mtm));
    }

    let make_standard_item = |action_sel: Sel, fallback_key: &str, tag: isize, enabled: bool| {
        if let Some(meta) = default_menu
            .as_deref()
            .and_then(|m| find_default_item(m, action_sel))
        {
            make_item_with_image(
                mtm,
                &meta.title,
                tag,
                enabled,
                &target,
                meta.image.as_deref(),
            )
        } else {
            let title = appkit_localized(fallback_key, "MenuCommands");
            make_item(mtm, &title, tag, enabled, &target, None)
        }
    };

    menu.addItem(&make_standard_item(
        sel!(cut:),
        "Cut",
        TAG_CUT,
        !state.disabled && state.has_selection,
    ));
    menu.addItem(&make_standard_item(
        sel!(copy:),
        "Copy",
        TAG_COPY,
        state.has_selection,
    ));
    menu.addItem(&make_standard_item(
        sel!(paste:),
        "Paste",
        TAG_PASTE,
        !state.disabled && state.has_clipboard_text,
    ));
    menu.addItem(&make_item(
        mtm,
        &appkit_localized("Delete", "MenuCommands"),
        TAG_DELETE,
        !state.disabled && state.has_selection,
        &target,
        None,
    ));
    menu.addItem(&make_item(
        mtm,
        &appkit_localized("Select All", "MenuCommands"),
        TAG_SELECT_ALL,
        state.has_text,
        &target,
        None,
    ));

    if state.can_undo || state.can_redo {
        let (undo_title, redo_title) = undo_redo_titles(mtm);
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        menu.addItem(&make_item(
            mtm,
            &undo_title,
            TAG_UNDO,
            !state.disabled && state.can_undo,
            &target,
            None,
        ));
        menu.addItem(&make_item(
            mtm,
            &redo_title,
            TAG_REDO,
            !state.disabled && state.can_redo,
            &target,
            None,
        ));
    }

    let share_text = state.selected_text.as_deref().filter(|s| !s.is_empty());
    if let Some(text) = share_text {
        let ns_str = NSString::from_str(text);
        let any_ref: &AnyObject = ns_str.as_ref();
        let items = NSArray::from_slice(&[any_ref]);
        let picker = unsafe {
            NSSharingServicePicker::initWithItems(mtm.alloc::<NSSharingServicePicker>(), &items)
        };
        let std_share = picker.standardShareMenuItem(mtm);
        let share_title = std_share.title().to_string();
        let share_image = std_share.image();
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        menu.addItem(&make_item_with_image(
            mtm,
            &share_title,
            TAG_SHARE,
            true,
            &target,
            share_image.as_deref(),
        ));
    }

    let app = NSApplication::sharedApplication(mtm);
    if available!(macos = 15.2)
        && !state.disabled
        && view
            .writingToolsCoordinator()
            .is_some_and(|coord| coord.behavior() != NSWritingToolsBehavior::None)
    {
        let can_validate = |wt_tag: isize| {
            let probe = unsafe {
                NSMenuItem::initWithTitle_action_keyEquivalent(
                    mtm.alloc::<NSMenuItem>(),
                    &NSString::from_str(""),
                    Some(sel!(showWritingTools:)),
                    &NSString::from_str(""),
                )
            };
            probe.setTag(wt_tag);
            app.validateMenuItem(&probe)
        };

        let mut wt_items: Vec<Retained<NSMenuItem>> = Vec::new();
        if can_validate(WT_ACTION_SHOW) {
            wt_items.push(make_item(
                mtm,
                &appkit_localized("Show Writing Tools", "WritingTools"),
                TAG_WRITING_TOOLS_SHOW,
                true,
                &target,
                Some("apple.writing.tools"),
            ));
        }
        if state.has_selection && can_validate(WT_ACTION_PROOFREAD) {
            wt_items.push(make_item(
                mtm,
                &appkit_localized("Proofread", "WritingTools"),
                TAG_WRITING_TOOLS_PROOFREAD,
                true,
                &target,
                Some("text.magnifyingglass"),
            ));
        }
        if state.has_selection && can_validate(WT_ACTION_REWRITE) {
            wt_items.push(make_item(
                mtm,
                &appkit_localized("Rewrite", "WritingTools"),
                TAG_WRITING_TOOLS_REWRITE,
                true,
                &target,
                Some("pencil.arrow.trianglehead.clockwise"),
            ));
        }
        if !wt_items.is_empty() {
            menu.addItem(&NSMenuItem::separatorItem(mtm));
            for item in wt_items {
                menu.addItem(&item);
            }
        }
    }

    menu.addItem(&NSMenuItem::separatorItem(mtm));

    let transform_enabled = !state.disabled && state.has_selection;
    let (transform_meta, default_transform_sub) = default_menu
        .as_deref()
        .and_then(|m| find_default_submenu(m, sel!(uppercaseWord:)))
        .map(|(meta, sub)| (Some(meta), Some(sub)))
        .unwrap_or((None, None));
    let transform_title = transform_meta
        .as_ref()
        .map(|m| m.title.as_str())
        .unwrap_or("Transformations");
    let transform_item = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            mtm.alloc::<NSMenuItem>(),
            &NSString::from_str(transform_title),
            None,
            &NSString::from_str(""),
        )
    };
    if let Some(image) = transform_meta.as_ref().and_then(|m| m.image.as_deref()) {
        transform_item.setImage(Some(image));
    }
    transform_item.setEnabled(transform_enabled);
    let transform_menu =
        NSMenu::initWithTitle(mtm.alloc::<NSMenu>(), &NSString::from_str(transform_title));
    transform_menu.setAutoenablesItems(false);
    for (action_sel, fallback, tag) in [
        (sel!(uppercaseWord:), "Make Upper Case", TAG_UPPERCASE),
        (sel!(lowercaseWord:), "Make Lower Case", TAG_LOWERCASE),
        (sel!(capitalizeWord:), "Capitalize", TAG_CAPITALIZE),
    ] {
        let meta = default_transform_sub
            .as_deref()
            .and_then(|sub| find_default_item(sub, action_sel));
        let title = meta.as_ref().map(|m| m.title.as_str()).unwrap_or(fallback);
        transform_menu.addItem(&make_item_with_image(
            mtm,
            title,
            tag,
            transform_enabled,
            &target,
            meta.as_ref().and_then(|m| m.image.as_deref()),
        ));
    }
    menu.setSubmenu_forItem(Some(&transform_menu), &transform_item);
    menu.addItem(&transform_item);

    let (speech_meta, default_speech_sub) = default_menu
        .as_deref()
        .and_then(|m| find_default_submenu(m, sel!(startSpeaking:)))
        .map(|(meta, sub)| (Some(meta), Some(sub)))
        .unwrap_or((None, None));
    let speech_title = speech_meta
        .as_ref()
        .map(|m| m.title.as_str())
        .unwrap_or("Speech");
    let speech_item = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            mtm.alloc::<NSMenuItem>(),
            &NSString::from_str(speech_title),
            None,
            &NSString::from_str(""),
        )
    };
    if let Some(image) = speech_meta.as_ref().and_then(|m| m.image.as_deref()) {
        speech_item.setImage(Some(image));
    }
    let speech_menu =
        NSMenu::initWithTitle(mtm.alloc::<NSMenu>(), &NSString::from_str(speech_title));
    speech_menu.setAutoenablesItems(false);
    for (action_sel, fallback, tag, enabled) in [
        (
            sel!(startSpeaking:),
            "Start Speaking",
            TAG_SPEAK_START,
            state.has_text,
        ),
        (
            sel!(stopSpeaking:),
            "Stop Speaking",
            TAG_SPEAK_STOP,
            is_speaking(),
        ),
    ] {
        let meta = default_speech_sub
            .as_deref()
            .and_then(|sub| find_default_item(sub, action_sel));
        let title = meta.as_ref().map(|m| m.title.as_str()).unwrap_or(fallback);
        speech_menu.addItem(&make_item_with_image(
            mtm,
            title,
            tag,
            enabled,
            &target,
            meta.as_ref().and_then(|m| m.image.as_deref()),
        ));
    }
    menu.setSubmenu_forItem(Some(&speech_menu), &speech_item);
    menu.addItem(&speech_item);

    if let Some(event) = event {
        NSMenu::popUpContextMenu_withEvent_forView(&menu, event, services_view);
    } else {
        let location = to_appkit_point(view, position);
        menu.popUpMenuPositioningItem_atLocation_inView(None, location, Some(view));
    }

    if let Some(effect) = target.ivars().effect.get() {
        match effect {
            NativeMenuEffect::Lookup => {
                if let Some(lookup) = lookup_target {
                    show_lookup_in_view(view, lookup);
                }
            }
            NativeMenuEffect::Share => {
                if let Some(text) = share_text {
                    let ns_str = NSString::from_str(text);
                    let any_ref: &AnyObject = ns_str.as_ref();
                    let items = NSArray::from_slice(&[any_ref]);
                    let picker = unsafe {
                        NSSharingServicePicker::initWithItems(
                            mtm.alloc::<NSSharingServicePicker>(),
                            &items,
                        )
                    };
                    let pt = to_appkit_point(view, position);
                    let rect = NSRect::new(pt, NSSize::new(1.0, 1.0));
                    picker.showRelativeToRect_ofView_preferredEdge(rect, view, NSRectEdge::MinY);
                }
            }
            NativeMenuEffect::StartSpeaking => {
                let text = state
                    .selected_text
                    .as_deref()
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&state.full_text);
                if !text.is_empty() {
                    start_speaking(text);
                }
            }
            NativeMenuEffect::StopSpeaking => {
                stop_speaking();
            }
            NativeMenuEffect::WritingTools(wt_tag) => {
                // Defer outside GPUI's right-mouse-down handler so `WritingToolsDelegate`
                // callbacks do not re-enter GPUI while `AppCell` is mutably borrowed.
                let block = RcBlock::new(move || {
                    let Some(mtm) = MainThreadMarker::new() else {
                        return;
                    };
                    let app = NSApplication::sharedApplication(mtm);
                    let sender = unsafe {
                        NSMenuItem::initWithTitle_action_keyEquivalent(
                            mtm.alloc::<NSMenuItem>(),
                            &NSString::from_str(""),
                            Some(sel!(showWritingTools:)),
                            &NSString::from_str(""),
                        )
                    };
                    sender.setTag(wt_tag);
                    unsafe {
                        let _ =
                            app.sendAction_to_from(sel!(showWritingTools:), None, Some(&sender));
                    }
                });
                unsafe {
                    NSOperationQueue::mainQueue().addOperationWithBlock(&block);
                }
            }
        }
        return None;
    }

    target.ivars().chosen.get()
}

struct WritingToolsDelegateIvars {
    active_input: RefCell<Option<WeakEntity<TextInputState>>>,
    window_cx: AsyncWindowContext,
    view: Weak<NSView>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "CapWritingToolsDelegate"]
    #[ivars = WritingToolsDelegateIvars]
    struct WritingToolsDelegate;

    unsafe impl NSObjectProtocol for WritingToolsDelegate {}

    unsafe impl NSWritingToolsCoordinatorDelegate for WritingToolsDelegate {
        #[unsafe(method(writingToolsCoordinator:requestsContextsForScope:completion:))]
        fn writingToolsCoordinator_requestsContextsForScope_completion(
            &self,
            _coordinator: &NSWritingToolsCoordinator,
            scope: NSWritingToolsCoordinatorContextScope,
            completion: &DynBlock<dyn Fn(NonNull<NSArray<NSWritingToolsCoordinatorContext>>)>,
        ) {
            let mut window_cx = self.ivars().window_cx.clone();
            let snapshot = self
                .ivars()
                .active_input
                .borrow()
                .as_ref()
                .and_then(|weak| {
                    window_cx
                        .update(|_, cx| {
                            weak.read_with(cx, |state, _| state.writing_tools_snapshot())
                                .ok()
                        })
                        .ok()
                        .flatten()
                });
            let contexts = if let Some((text, utf16_sel)) = snapshot {
                let ns_text = NSString::from_str(&text);
                let attr = NSAttributedString::from_nsstring(&ns_text);
                let full_len = ns_text.length();
                let range = if scope == NSWritingToolsCoordinatorContextScope::UserSelection
                    && utf16_sel.start < utf16_sel.end
                    && utf16_sel.end <= full_len
                {
                    NSRange::new(utf16_sel.start, utf16_sel.end - utf16_sel.start)
                } else {
                    NSRange::new(0, full_len)
                };
                let ctx = NSWritingToolsCoordinatorContext::initWithAttributedString_range(
                    NSWritingToolsCoordinatorContext::alloc(),
                    &attr,
                    range,
                );
                NSArray::from_retained_slice(&[ctx])
            } else {
                NSArray::new()
            };
            completion.call((NonNull::from(&*contexts),));
        }

        #[unsafe(method(writingToolsCoordinator:replaceRange:inContext:proposedText:reason:animationParameters:completion:))]
        fn writingToolsCoordinator_replaceRange_inContext_proposedText_reason_animationParameters_completion(
            &self,
            _coordinator: &NSWritingToolsCoordinator,
            range: NSRange,
            _context: &NSWritingToolsCoordinatorContext,
            replacement_text: &NSAttributedString,
            _reason: NSWritingToolsCoordinatorTextReplacementReason,
            _animation_parameters: Option<&NSWritingToolsCoordinatorAnimationParameters>,
            completion: &DynBlock<dyn Fn(*mut NSAttributedString)>,
        ) {
            let replacement = replacement_text.string().to_string();
            let Some(end) = range.location.checked_add(range.length) else {
                completion.call((ptr::null_mut(),));
                return;
            };
            let utf16_range = range.location..end;
            let mut window_cx = self.ivars().window_cx.clone();
            let applied = self
                .ivars()
                .active_input
                .borrow()
                .as_ref()
                .and_then(|weak| {
                    window_cx
                        .update(|_, cx| {
                            weak.update(cx, |state, cx| {
                                state.apply_writing_tools_replacement(utf16_range, &replacement, cx)
                            })
                            .ok()
                        })
                        .ok()
                        .flatten()
                })
                .unwrap_or(false);
            if applied {
                let ptr = (replacement_text as *const NSAttributedString).cast_mut();
                completion.call((ptr,));
            } else {
                completion.call((ptr::null_mut(),));
            }
        }

        #[unsafe(method(writingToolsCoordinator:selectRanges:inContext:completion:))]
        fn writingToolsCoordinator_selectRanges_inContext_completion(
            &self,
            _coordinator: &NSWritingToolsCoordinator,
            ranges: &NSArray<NSValue>,
            _context: &NSWritingToolsCoordinatorContext,
            completion: &DynBlock<dyn Fn()>,
        ) {
            if let Some(first) = ranges.firstObject() {
                let range = unsafe { first.rangeValue() };
                if let Some(end) = range.location.checked_add(range.length) {
                    let utf16_range = range.location..end;
                    let mut window_cx = self.ivars().window_cx.clone();
                    if let Some(weak) = self.ivars().active_input.borrow().as_ref() {
                        let _ = window_cx.update(|_, cx| {
                            let _ = weak.update(cx, |state, cx| {
                                state.apply_writing_tools_selection(utf16_range, cx);
                            });
                        });
                    }
                }
            }
            completion.call(());
        }

        #[unsafe(method(writingToolsCoordinator:requestsBoundingBezierPathsForRange:inContext:completion:))]
        fn writingToolsCoordinator_requestsBoundingBezierPathsForRange_inContext_completion(
            &self,
            _coordinator: &NSWritingToolsCoordinator,
            _range: NSRange,
            _context: &NSWritingToolsCoordinatorContext,
            completion: &DynBlock<dyn Fn(NonNull<NSArray<NSBezierPath>>)>,
        ) {
            let paths: Retained<NSArray<NSBezierPath>> =
                if let Some(anchor) = self.ivars().view.load() {
                    let path = NSBezierPath::bezierPathWithRect(anchor.bounds());
                    NSArray::from_retained_slice(&[path])
                } else {
                    NSArray::new()
                };
            completion.call((NonNull::from(&*paths),));
        }

        #[unsafe(method(writingToolsCoordinator:requestsUnderlinePathsForRange:inContext:completion:))]
        fn writingToolsCoordinator_requestsUnderlinePathsForRange_inContext_completion(
            &self,
            _coordinator: &NSWritingToolsCoordinator,
            _range: NSRange,
            _context: &NSWritingToolsCoordinatorContext,
            completion: &DynBlock<dyn Fn(NonNull<NSArray<NSBezierPath>>)>,
        ) {
            let empty: Retained<NSArray<NSBezierPath>> = NSArray::new();
            completion.call((NonNull::from(&*empty),));
        }

        #[unsafe(method(writingToolsCoordinator:prepareForTextAnimation:forRange:inContext:completion:))]
        fn writingToolsCoordinator_prepareForTextAnimation_forRange_inContext_completion(
            &self,
            _coordinator: &NSWritingToolsCoordinator,
            _text_animation: NSWritingToolsCoordinatorTextAnimation,
            _range: NSRange,
            _context: &NSWritingToolsCoordinatorContext,
            completion: &DynBlock<dyn Fn()>,
        ) {
            completion.call(());
        }

        #[unsafe(method(writingToolsCoordinator:requestsPreviewForTextAnimation:ofRange:inContext:completion:))]
        fn writingToolsCoordinator_requestsPreviewForTextAnimation_ofRange_inContext_completion(
            &self,
            _coordinator: &NSWritingToolsCoordinator,
            _text_animation: NSWritingToolsCoordinatorTextAnimation,
            _range: NSRange,
            _context: &NSWritingToolsCoordinatorContext,
            completion: &DynBlock<dyn Fn(*mut NSArray<NSTextPreview>)>,
        ) {
            completion.call((ptr::null_mut(),));
        }

        #[unsafe(method(writingToolsCoordinator:requestsPreviewForRect:inContext:completion:))]
        fn writingToolsCoordinator_requestsPreviewForRect_inContext_completion(
            &self,
            _coordinator: &NSWritingToolsCoordinator,
            _rect: NSRect,
            _context: &NSWritingToolsCoordinatorContext,
            completion: &DynBlock<dyn Fn(*mut NSTextPreview)>,
        ) {
            completion.call((ptr::null_mut(),));
        }

        #[unsafe(method(writingToolsCoordinator:finishTextAnimation:forRange:inContext:completion:))]
        fn writingToolsCoordinator_finishTextAnimation_forRange_inContext_completion(
            &self,
            _coordinator: &NSWritingToolsCoordinator,
            _text_animation: NSWritingToolsCoordinatorTextAnimation,
            _range: NSRange,
            _context: &NSWritingToolsCoordinatorContext,
            completion: &DynBlock<dyn Fn()>,
        ) {
            completion.call(());
        }
    }
);

impl WritingToolsDelegate {
    fn new(
        mtm: MainThreadMarker,
        window_cx: AsyncWindowContext,
        view: &Retained<NSView>,
    ) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(WritingToolsDelegateIvars {
            active_input: RefCell::new(None),
            window_cx,
            view: Weak::from_retained(view),
        });
        unsafe { msg_send![super(this), init] }
    }
}

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "CapWritingToolsAnchorView"]
    struct WritingToolsAnchorView;

    impl WritingToolsAnchorView {
        #[unsafe(method(hitTest:))]
        fn hit_test(&self, _point: NSPoint) -> *mut NSView {
            ptr::null_mut()
        }

        #[unsafe(method(selectionAnchorRect))]
        fn selection_anchor_rect(&self) -> NSRect {
            self.bounds()
        }
    }
);

impl WritingToolsAnchorView {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        unsafe { msg_send![Self::alloc(mtm), initWithFrame: NSRect::ZERO] }
    }
}

unsafe extern "C-unwind" fn gpui_selection_anchor_rect(this: &NSView, _cmd: Sel) -> NSRect {
    let key = ptr::from_ref(this) as usize;
    WRITING_TOOLS_ANCHOR_RECTS.with(|map| {
        map.borrow()
            .get(&key)
            .copied()
            .unwrap_or_else(|| this.bounds())
    })
}

// AppKit anchors Writing Tools popovers using `firstResponder.selectionAnchorRect`,
// falling back to `GPUIView.bounds` (the window edge) if unimplemented.
fn ensure_selection_anchor_rect(view: &NSView) {
    let mut cls = view.class();
    let ns_view_cls = NSView::class();
    if ptr::eq(cls, ns_view_cls) {
        return;
    }
    while let Some(super_cls) = cls.superclass() {
        if ptr::eq(super_cls, ns_view_cls) {
            break;
        }
        cls = super_cls;
    }
    if cls.instance_method(sel!(selectionAnchorRect)).is_some() {
        return;
    }
    let encoding = format!(
        "{}{}{}",
        NSRect::ENCODING,
        <*mut AnyObject>::ENCODING,
        Sel::ENCODING
    );
    let Ok(types) = std::ffi::CString::new(encoding) else {
        return;
    };
    let func: unsafe extern "C-unwind" fn(&NSView, Sel) -> NSRect = gpui_selection_anchor_rect;
    let imp: Imp = unsafe { std::mem::transmute(func) };
    let cls_mut = (cls as *const AnyClass).cast_mut();
    unsafe {
        ffi::class_addMethod(cls_mut, sel!(selectionAnchorRect), imp, types.as_ptr());
    }
}

fn set_anchor_rect(view: &NSView, rect: Option<NSRect>) -> bool {
    let key = ptr::from_ref(view) as usize;
    WRITING_TOOLS_ANCHOR_RECTS.with(|map| {
        let mut guard = map.borrow_mut();
        let changed = guard.get(&key).copied() != rect;
        if changed {
            if let Some(rect) = rect {
                guard.insert(key, rect);
            } else {
                guard.remove(&key);
            }
        }
        changed
    })
}

struct WritingToolsEntry {
    coordinator: Retained<NSWritingToolsCoordinator>,
    delegate: Retained<WritingToolsDelegate>,
    anchor: Retained<WritingToolsAnchorView>,
    view: Retained<NSView>,
}

#[derive(Default)]
struct WritingToolsCoordinators(HashMap<AnyWindowHandle, WritingToolsEntry>);
impl Global for WritingToolsCoordinators {}

// `NSPopover` caches `GPUIView.selectionAnchorRect` on presentation and only auto-tracks
// window-space moves of `positioningView`, so internal GPUI scrolls must update `positioningRect`.
fn writing_tools_popover(
    view: &NSView,
    coordinator: &NSWritingToolsCoordinator,
) -> Option<Retained<NSPopover>> {
    let ns_window = view.window()?;
    let children = ns_window.childWindows()?;
    let coord_ptr = ptr::from_ref(coordinator).cast::<AnyObject>();
    for child in &children {
        let Some(vc) = child.contentViewController() else {
            continue;
        };
        if !vc.respondsToSelector(sel!(writingToolsDelegate))
            || !vc.respondsToSelector(sel!(popover))
        {
            continue;
        }
        let delegate: Option<Retained<AnyObject>> =
            unsafe { msg_send![&*vc, writingToolsDelegate] };
        if delegate.as_deref().map(ptr::from_ref) != Some(coord_ptr) {
            continue;
        }
        let popover: Option<Retained<NSObject>> = unsafe { msg_send![&*vc, popover] };
        if let Some(popover) = popover
            && let Ok(popover) = popover.downcast::<NSPopover>()
        {
            return Some(popover);
        }
    }
    None
}

pub fn update_writing_tools_bounds(
    window: &Window,
    bounds: Bounds<Pixels>,
    content_mask: Bounds<Pixels>,
    cx: &App,
) {
    if !available!(macos = 15.2) || !cx.has_global::<WritingToolsCoordinators>() {
        return;
    }
    let handle = Window::window_handle(window);
    if let Some(entry) = cx.global::<WritingToolsCoordinators>().0.get(&handle)
        && entry.view.writingToolsCoordinator().is_some()
    {
        let visible = bounds.intersect(&content_mask);
        if visible.size.width <= gpui::px(0.0) || visible.size.height <= gpui::px(0.0) {
            let transitioned_offscreen = set_anchor_rect(&entry.view, None);
            // Coordinator state stays `Inactive` while the initial Writing Tools menu popover
            // is open, so check for an active popover as well before stopping.
            if entry.coordinator.state() != NSWritingToolsCoordinatorState::Inactive
                || (transitioned_offscreen
                    && writing_tools_popover(&entry.view, &entry.coordinator).is_some())
            {
                entry.coordinator.stopWritingTools();
            }
            return;
        }
        let rect = to_appkit_rect(&entry.view, bounds);
        let visible_rect = to_appkit_rect(&entry.view, visible);
        if entry.anchor.frame() != rect {
            entry.anchor.setFrame(rect);
        }
        if !set_anchor_rect(&entry.view, Some(visible_rect)) {
            return;
        }
        if let Some(popover) = writing_tools_popover(&entry.view, &entry.coordinator)
            && popover.isShown()
            && !popover.isDetached()
            && popover.positioningRect() != visible_rect
        {
            popover.setPositioningRect(visible_rect);
        }
    }
}

pub fn attach_writing_tools(
    window: &mut Window,
    input: WeakEntity<TextInputState>,
    bounds: Option<Bounds<Pixels>>,
    cx: &mut App,
) {
    if !available!(macos = 15.2) {
        return;
    }
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    if !NSWritingToolsCoordinator::isWritingToolsAvailable(mtm) {
        return;
    }
    let Some(view) = gpui_view(window) else {
        return;
    };
    ensure_selection_anchor_rect(&view);
    let handle = Window::window_handle(window);
    let exists = cx
        .try_global::<WritingToolsCoordinators>()
        .is_some_and(|map| map.0.contains_key(&handle));

    if !exists {
        let anchor = WritingToolsAnchorView::new(mtm);
        view.addSubview(&anchor);
        let anchor_as_view: Retained<NSView> = Retained::into_super(anchor.clone());
        let delegate = WritingToolsDelegate::new(mtm, window.to_async(cx), &anchor_as_view);
        let delegate_proto = ProtocolObject::from_ref(&*delegate);
        let coordinator = NSWritingToolsCoordinator::initWithDelegate(
            mtm.alloc::<NSWritingToolsCoordinator>(),
            Some(delegate_proto),
        );
        coordinator.setPreferredBehavior(NSWritingToolsBehavior::Limited);
        coordinator.setEffectContainerView(Some(&anchor_as_view));
        coordinator.setDecorationContainerView(Some(&anchor_as_view));
        if cx.try_global::<WritingToolsCoordinators>().is_none() {
            cx.on_window_closed(|cx, closed| {
                cx.default_global::<WritingToolsCoordinators>()
                    .0
                    .retain(|handle, entry| {
                        let open = handle.window_id() != closed;
                        if !open {
                            set_anchor_rect(&entry.view, None);
                            if entry.coordinator.state() != NSWritingToolsCoordinatorState::Inactive
                            {
                                entry.coordinator.stopWritingTools();
                            }
                            entry.anchor.setWritingToolsCoordinator(None);
                            entry.anchor.removeFromSuperview();
                            entry.view.setWritingToolsCoordinator(None);
                        }
                        open
                    });
            })
            .detach();
        }
        cx.default_global::<WritingToolsCoordinators>().0.insert(
            handle,
            WritingToolsEntry {
                coordinator,
                delegate,
                anchor,
                view: view.clone(),
            },
        );
    }

    if let Some(entry) = cx
        .default_global::<WritingToolsCoordinators>()
        .0
        .get(&handle)
    {
        if unsafe { entry.anchor.superview() }.is_none() {
            view.addSubview(&entry.anchor);
        }
        if let Some(bounds) = bounds {
            let rect = to_appkit_rect(&view, bounds);
            if entry.anchor.frame() != rect {
                entry.anchor.setFrame(rect);
            }
            set_anchor_rect(&view, Some(rect));
        } else {
            set_anchor_rect(&view, None);
        }
        entry.delegate.ivars().active_input.replace(Some(input));
        entry.anchor.setWritingToolsCoordinator(None);
        view.setWritingToolsCoordinator(Some(&entry.coordinator));
    }
}

pub fn detach_writing_tools(window: &Window, input: &WeakEntity<TextInputState>, cx: &mut App) {
    if !available!(macos = 15.2) || !cx.has_global::<WritingToolsCoordinators>() {
        return;
    }
    let handle = Window::window_handle(window);
    if let Some(entry) = cx.global::<WritingToolsCoordinators>().0.get(&handle) {
        if entry.delegate.ivars().active_input.borrow().as_ref() != Some(input) {
            return;
        }
        entry.delegate.ivars().active_input.replace(None);
        set_anchor_rect(&entry.view, None);
        if entry.coordinator.state() != NSWritingToolsCoordinatorState::Inactive {
            entry.coordinator.stopWritingTools();
        }
        entry.anchor.setWritingToolsCoordinator(None);
        entry.view.setWritingToolsCoordinator(None);
    }
}

#[cfg(test)]
mod tests {
    use super::{appkit_localized, localized_lookup_title};

    #[test]
    fn system_localized_menu_titles_are_non_empty() {
        assert!(!appkit_localized("Select All", "MenuCommands").is_empty());
        assert!(!appkit_localized("Delete", "MenuCommands").is_empty());
        assert!(!appkit_localized("Show Writing Tools", "WritingTools").is_empty());
        let lookup = localized_lookup_title("Cap");
        assert!(lookup.contains("Cap"));
    }
}
