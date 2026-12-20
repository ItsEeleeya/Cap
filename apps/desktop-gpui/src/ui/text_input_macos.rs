#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContextAction {
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    Delete,
    SelectAll,
    Uppercase,
    Lowercase,
    Capitalize,
}

pub struct ContextMenuState {
    pub can_undo: bool,
    pub can_redo: bool,
    pub has_selection: bool,
    pub has_clipboard_text: bool,
    pub has_text: bool,
    pub disabled: bool,
    pub lookup_word: Option<String>,
    pub selected_text: Option<String>,
    pub full_text: String,
    pub lookup_point: gpui::Point<gpui::Pixels>,
}

#[cfg(target_os = "macos")]
mod macos {
    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;
    use std::ptr::{self, NonNull};

    use block2::{DynBlock, RcBlock, StackBlock};
    use gpui::{
        AnyWindowHandle, App, AsyncWindowContext, Bounds, Global, Hsla, Pixels, Point, Rgba,
        WeakEntity, Window,
    };
    use objc2::rc::{Retained, Weak};
    use objc2::runtime::{AnyObject, NSObject, ProtocolObject};
    use objc2::{AnyThread, DefinedClass, MainThreadOnly, available, define_class, msg_send, sel};
    use objc2_app_kit::{
        NSAppearanceCustomization, NSApplication, NSBezierPath, NSColor, NSColorSpace, NSImage,
        NSMenu, NSMenuItem, NSSharingServicePicker, NSSpeechSynthesizer, NSTextInsertionIndicator,
        NSTextInsertionIndicatorAutomaticModeOptions, NSTextInsertionIndicatorDisplayMode,
        NSTextPreview, NSView, NSWindowOrderingMode, NSWorkspace, NSWritingToolsBehavior,
        NSWritingToolsCoordinator, NSWritingToolsCoordinatorAnimationParameters,
        NSWritingToolsCoordinatorContext, NSWritingToolsCoordinatorContextScope,
        NSWritingToolsCoordinatorDelegate, NSWritingToolsCoordinatorTextAnimation,
        NSWritingToolsCoordinatorTextReplacementReason,
    };
    use objc2_foundation::{
        MainThreadMarker, NSArray, NSAttributedString, NSObjectProtocol, NSPoint, NSRange, NSRect,
        NSRectEdge, NSSize, NSString, NSURL, NSValue,
    };
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    use super::{ContextAction, ContextMenuState};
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
    const TAG_SEARCH_WEB: isize = 12;
    const TAG_SHARE: isize = 13;
    const TAG_SPEAK_START: isize = 14;
    const TAG_SPEAK_STOP: isize = 15;

    thread_local! {
        static SPEECH_SYNTHESIZER: RefCell<Option<Retained<NSSpeechSynthesizer>>> = const { RefCell::new(None) };
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum NativeMenuEffect {
        Lookup,
        SearchWeb,
        Share,
        StartSpeaking,
        StopSpeaking,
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
        resolve_nscolor(window, NSColor::selectedTextBackgroundColor)
    }

    pub fn system_accent_color(window: &Window) -> Option<Hsla> {
        resolve_nscolor(window, NSColor::controlAccentColor)
    }

    struct CaretIndicatorEntry {
        indicator: Retained<NSTextInsertionIndicator>,
        last_frame: Option<NSRect>,
        visible: bool,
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
            indicator.setAutomaticModeOptions(
                NSTextInsertionIndicatorAutomaticModeOptions::ShowEffectsView,
            );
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
            caret_bounds.origin,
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
        apply_caret_ca_sync(window, wants_sync, cx);
        true
    }

    pub fn hide_native_caret(window: &Window, cx: &mut App) {
        if !available!(macos = 14.0) || !cx.has_global::<CaretIndicators>() {
            return;
        }
        let handle = Window::window_handle(window);
        if let Some(entry) = cx.global_mut::<CaretIndicators>().0.get_mut(&handle)
            && entry.visible
        {
            entry
                .indicator
                .setDisplayMode(NSTextInsertionIndicatorDisplayMode::Hidden);
            entry.visible = false;
        }
        apply_caret_ca_sync(window, false, cx);
    }

    fn apply_caret_ca_sync(window: &Window, active: bool, cx: &mut App) {
        #[cfg(feature = "gpui-native-host")]
        {
            cap_native_host::set_ca_transaction_sync(
                window,
                cap_native_host::CA_SYNC_CARET,
                active,
                cx,
            );
        }
        #[cfg(not(feature = "gpui-native-host"))]
        {
            let _ = cx;
            window.set_presents_with_transaction(active);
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
                        TAG_SEARCH_WEB => Some(NativeMenuEffect::SearchWeb),
                        TAG_SHARE => Some(NativeMenuEffect::Share),
                        TAG_SPEAK_START => Some(NativeMenuEffect::StartSpeaking),
                        TAG_SPEAK_STOP => Some(NativeMenuEffect::StopSpeaking),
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

    fn make_item(
        mtm: MainThreadMarker,
        title: &str,
        tag: isize,
        enabled: bool,
        target: &MenuTarget,
        symbol: Option<&str>,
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
        if let Some(symbol_name) = symbol
            && let Some(image) = NSImage::imageWithSystemSymbolName_accessibilityDescription(
                &NSString::from_str(symbol_name),
                None,
            )
        {
            item.setImage(Some(&image));
        }
        item
    }

    fn percent_encode_query(input: &str) -> String {
        let mut out = String::with_capacity(input.len());
        for byte in input.bytes() {
            match byte {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                    out.push(byte as char);
                }
                b' ' => out.push('+'),
                other => {
                    use std::fmt::Write as _;
                    let _ = write!(out, "%{other:02X}");
                }
            }
        }
        out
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

    pub fn show_text_context_menu(
        window: &Window,
        position: Point<Pixels>,
        state: &ContextMenuState,
    ) -> Option<ContextAction> {
        let mtm = MainThreadMarker::new()?;
        let view = gpui_view(window)?;
        let target = MenuTarget::new(mtm);

        let menu = NSMenu::initWithTitle(mtm.alloc::<NSMenu>(), &NSString::from_str(""));
        menu.setAutoenablesItems(false);

        let search_text = state
            .selected_text
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| state.lookup_word.as_deref().filter(|w| !w.is_empty()));
        let lookup_word = state.lookup_word.as_deref().filter(|w| !w.is_empty());

        if let Some(word) = lookup_word {
            let title = format!("Look Up \"{word}\"");
            menu.addItem(&make_item(mtm, &title, TAG_LOOKUP, true, &target, None));
        }
        if search_text.is_some() {
            menu.addItem(&make_item(
                mtm,
                "Search With Google",
                TAG_SEARCH_WEB,
                true,
                &target,
                Some("magnifyingglass"),
            ));
        }
        if lookup_word.is_some() || search_text.is_some() {
            menu.addItem(&NSMenuItem::separatorItem(mtm));
        }

        menu.addItem(&make_item(
            mtm,
            "Cut",
            TAG_CUT,
            !state.disabled && state.has_selection,
            &target,
            None,
        ));
        menu.addItem(&make_item(
            mtm,
            "Copy",
            TAG_COPY,
            state.has_selection,
            &target,
            None,
        ));
        menu.addItem(&make_item(
            mtm,
            "Paste",
            TAG_PASTE,
            !state.disabled && state.has_clipboard_text,
            &target,
            None,
        ));
        menu.addItem(&make_item(
            mtm,
            "Delete",
            TAG_DELETE,
            !state.disabled && state.has_selection,
            &target,
            None,
        ));
        menu.addItem(&make_item(
            mtm,
            "Select All",
            TAG_SELECT_ALL,
            state.has_text,
            &target,
            None,
        ));

        if state.can_undo || state.can_redo {
            menu.addItem(&NSMenuItem::separatorItem(mtm));
            menu.addItem(&make_item(
                mtm,
                "Undo",
                TAG_UNDO,
                !state.disabled && state.can_undo,
                &target,
                None,
            ));
            menu.addItem(&make_item(
                mtm,
                "Redo",
                TAG_REDO,
                !state.disabled && state.can_redo,
                &target,
                None,
            ));
        }

        let share_text = state.selected_text.as_deref().filter(|s| !s.is_empty());
        if share_text.is_some() {
            menu.addItem(&NSMenuItem::separatorItem(mtm));
            menu.addItem(&make_item(
                mtm,
                "Share…",
                TAG_SHARE,
                true,
                &target,
                Some("square.and.arrow.up"),
            ));
        }

        menu.addItem(&NSMenuItem::separatorItem(mtm));

        let transform_item = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                mtm.alloc::<NSMenuItem>(),
                &NSString::from_str("Transformations"),
                None,
                &NSString::from_str(""),
            )
        };
        let transform_enabled = !state.disabled && state.has_selection;
        transform_item.setEnabled(transform_enabled);
        let transform_menu = NSMenu::initWithTitle(
            mtm.alloc::<NSMenu>(),
            &NSString::from_str("Transformations"),
        );
        transform_menu.setAutoenablesItems(false);
        transform_menu.addItem(&make_item(
            mtm,
            "Make Upper Case",
            TAG_UPPERCASE,
            transform_enabled,
            &target,
            None,
        ));
        transform_menu.addItem(&make_item(
            mtm,
            "Make Lower Case",
            TAG_LOWERCASE,
            transform_enabled,
            &target,
            None,
        ));
        transform_menu.addItem(&make_item(
            mtm,
            "Capitalize",
            TAG_CAPITALIZE,
            transform_enabled,
            &target,
            None,
        ));
        menu.setSubmenu_forItem(Some(&transform_menu), &transform_item);
        menu.addItem(&transform_item);

        let speech_item = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                mtm.alloc::<NSMenuItem>(),
                &NSString::from_str("Speech"),
                None,
                &NSString::from_str(""),
            )
        };
        let speech_menu =
            NSMenu::initWithTitle(mtm.alloc::<NSMenu>(), &NSString::from_str("Speech"));
        speech_menu.setAutoenablesItems(false);
        let speak_available = state.has_text;
        speech_menu.addItem(&make_item(
            mtm,
            "Start Speaking",
            TAG_SPEAK_START,
            speak_available,
            &target,
            None,
        ));
        speech_menu.addItem(&make_item(
            mtm,
            "Stop Speaking",
            TAG_SPEAK_STOP,
            is_speaking(),
            &target,
            None,
        ));
        menu.setSubmenu_forItem(Some(&speech_menu), &speech_item);
        menu.addItem(&speech_item);

        // Using `popUpContextMenu:withEvent:forView:` against the view carrying
        // `writingToolsCoordinator` lets AppKit automatically inject Writing Tools
        // (Show Writing Tools / Proofread / Rewrite), AutoFill, and Services.
        let app = NSApplication::sharedApplication(mtm);
        if let Some(event) = app.currentEvent() {
            let menu_view: Retained<NSView> = if available!(macos = 15.2) {
                view.subviews()
                    .iter()
                    .find(|subview| subview.writingToolsCoordinator().is_some())
                    .unwrap_or_else(|| view.clone())
            } else {
                view.clone()
            };
            NSMenu::popUpContextMenu_withEvent_forView(&menu, &event, &menu_view);
        } else {
            let location = to_appkit_point(&view, position);
            menu.popUpMenuPositioningItem_atLocation_inView(None, location, Some(&view));
        }

        if let Some(effect) = target.ivars().effect.get() {
            match effect {
                NativeMenuEffect::Lookup => {
                    if let Some(word) = lookup_word {
                        let attr_str = NSAttributedString::from_nsstring(&NSString::from_str(word));
                        let pt = to_appkit_point(&view, state.lookup_point);
                        view.showDefinitionForAttributedString_atPoint(Some(&attr_str), pt);
                    }
                }
                NativeMenuEffect::SearchWeb => {
                    if let Some(query) = search_text {
                        let encoded = percent_encode_query(query);
                        let url_str = format!("https://www.google.com/search?q={encoded}");
                        if let Some(url) = NSURL::URLWithString(&NSString::from_str(&url_str)) {
                            NSWorkspace::sharedWorkspace().openURL(&url);
                        }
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
                        let pt = to_appkit_point(&view, position);
                        let rect = NSRect::new(pt, NSSize::new(1.0, 1.0));
                        picker.showRelativeToRect_ofView_preferredEdge(
                            rect,
                            &view,
                            NSRectEdge::MinY,
                        );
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
                let utf16_range = range.location..(range.location + range.length);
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
                                    state.apply_writing_tools_replacement(
                                        utf16_range,
                                        &replacement,
                                        cx,
                                    )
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
                    let utf16_range = range.location..(range.location + range.length);
                    let mut window_cx = self.ivars().window_cx.clone();
                    if let Some(weak) = self.ivars().active_input.borrow().as_ref() {
                        let _ = window_cx.update(|_, cx| {
                            let _ = weak.update(cx, |state, cx| {
                                state.apply_writing_tools_selection(utf16_range, cx);
                            });
                        });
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

    struct WritingToolsEntry {
        coordinator: Retained<NSWritingToolsCoordinator>,
        delegate: Retained<WritingToolsDelegate>,
        anchor: Retained<WritingToolsAnchorView>,
        view: Retained<NSView>,
    }

    #[derive(Default)]
    struct WritingToolsCoordinators(HashMap<AnyWindowHandle, WritingToolsEntry>);
    impl Global for WritingToolsCoordinators {}

    pub fn update_writing_tools_bounds(window: &Window, bounds: Bounds<Pixels>, cx: &App) {
        if !available!(macos = 15.2) || !cx.has_global::<WritingToolsCoordinators>() {
            return;
        }
        let handle = Window::window_handle(window);
        if let Some(entry) = cx.global::<WritingToolsCoordinators>().0.get(&handle)
            && entry.anchor.writingToolsCoordinator().is_some()
        {
            entry.anchor.setFrame(to_appkit_rect(&entry.view, bounds));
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
            if cx.try_global::<WritingToolsCoordinators>().is_none() {
                cx.on_window_closed(|cx, closed| {
                    cx.default_global::<WritingToolsCoordinators>()
                        .0
                        .retain(|handle, entry| {
                            let open = handle.window_id() != closed;
                            if !open {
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
                entry.anchor.setFrame(to_appkit_rect(&view, bounds));
            }
            entry.delegate.ivars().active_input.replace(Some(input));
            entry
                .anchor
                .setWritingToolsCoordinator(Some(&entry.coordinator));
        }
    }

    pub fn detach_writing_tools(window: &Window, cx: &mut App) {
        if !available!(macos = 15.2) || !cx.has_global::<WritingToolsCoordinators>() {
            return;
        }
        let handle = Window::window_handle(window);
        if let Some(entry) = cx.global::<WritingToolsCoordinators>().0.get(&handle) {
            entry.delegate.ivars().active_input.replace(None);
            entry.anchor.setWritingToolsCoordinator(None);
            entry.view.setWritingToolsCoordinator(None);
        }
    }

    #[cfg(test)]
    pub(super) fn test_percent_encode(input: &str) -> String {
        percent_encode_query(input)
    }
}

#[cfg(not(target_os = "macos"))]
mod stub {
    use gpui::{App, Bounds, Hsla, Pixels, Point, WeakEntity, Window};

    use super::{ContextAction, ContextMenuState};
    use crate::ui::TextInputState;

    pub fn system_selection_color(_window: &Window) -> Option<Hsla> {
        None
    }

    pub fn system_accent_color(_window: &Window) -> Option<Hsla> {
        None
    }

    pub fn show_native_caret(
        _window: &mut Window,
        _caret_bounds: Bounds<Pixels>,
        _content_mask: Bounds<Pixels>,
        _cx: &mut App,
    ) -> bool {
        false
    }

    pub fn hide_native_caret(_window: &Window, _cx: &mut App) {}

    pub fn show_text_context_menu(
        _window: &Window,
        _position: Point<Pixels>,
        _state: &ContextMenuState,
    ) -> Option<ContextAction> {
        None
    }

    pub fn attach_writing_tools(
        _window: &mut Window,
        _input: WeakEntity<TextInputState>,
        _bounds: Option<Bounds<Pixels>>,
        _cx: &mut App,
    ) {
    }

    pub fn detach_writing_tools(_window: &Window, _cx: &mut App) {}

    pub fn update_writing_tools_bounds(_window: &Window, _bounds: Bounds<Pixels>, _cx: &App) {}
}

#[cfg(target_os = "macos")]
pub use macos::{
    attach_writing_tools, detach_writing_tools, hide_native_caret, show_native_caret,
    show_text_context_menu, system_accent_color, system_selection_color,
    update_writing_tools_bounds,
};
#[cfg(not(target_os = "macos"))]
pub use stub::{
    attach_writing_tools, detach_writing_tools, hide_native_caret, show_native_caret,
    show_text_context_menu, system_accent_color, system_selection_color,
    update_writing_tools_bounds,
};

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::macos::test_percent_encode;

    #[test]
    fn google_query_percent_encoding_handles_spaces_and_symbols() {
        assert_eq!(test_percent_encode("hello world"), "hello+world");
        assert_eq!(test_percent_encode("c++ & rust?"), "c%2B%2B+%26+rust%3F");
        assert_eq!(test_percent_encode("foo-bar_baz.1~"), "foo-bar_baz.1~");
    }
}
