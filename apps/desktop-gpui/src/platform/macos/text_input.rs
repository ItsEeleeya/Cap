#![allow(non_snake_case)]

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ops::Range;
use std::ptr::{self, NonNull};
use std::rc::Rc;
use std::sync::{Mutex, Once};

use block2::{DynBlock, RcBlock, StackBlock};
use gpui::{
    AnyWindowHandle, App, AsyncWindowContext, Bounds, EntityId, Global, Hsla, Pixels, Point, Rgba,
    Window,
};
use objc2::rc::{Retained, Weak};
use objc2::runtime::{AnyObject, Bool, Imp, NSObject, ProtocolObject, Sel};
use objc2::{
    AnyThread, ClassType, DefinedClass, Encode, MainThreadOnly, available, class, define_class,
    ffi, msg_send, sel,
};
use objc2_app_kit::{
    NSAppearanceCustomization, NSApplication, NSBezierPath, NSColor, NSColorSpace,
    NSCorrectionIndicatorType, NSCorrectionResponse, NSEvent, NSEventMask, NSEventModifierFlags,
    NSFont, NSFontAttributeName, NSFontWeight, NSFontWeightBlack, NSFontWeightBold,
    NSFontWeightHeavy, NSFontWeightLight, NSFontWeightMedium, NSFontWeightRegular,
    NSFontWeightSemibold, NSFontWeightThin, NSFontWeightUltraLight, NSImage, NSMenu, NSMenuItem,
    NSMenuItemValidation, NSPasteboard, NSPasteboardType, NSPasteboardTypeString, NSPopover,
    NSSharingServicePicker, NSSpeechSynthesizer, NSSpellChecker, NSTextInsertionIndicator,
    NSTextInsertionIndicatorAutomaticModeOptions, NSTextInsertionIndicatorDisplayMode,
    NSTextPreview, NSTextView, NSView, NSWindowOrderingMode, NSWritingToolsBehavior,
    NSWritingToolsCoordinator, NSWritingToolsCoordinatorAnimationParameters,
    NSWritingToolsCoordinatorContext, NSWritingToolsCoordinatorContextScope,
    NSWritingToolsCoordinatorDelegate, NSWritingToolsCoordinatorState,
    NSWritingToolsCoordinatorTextAnimation, NSWritingToolsCoordinatorTextReplacementReason,
};
use objc2_foundation::{
    MainThreadMarker, NSArray, NSAttributedString, NSAttributedStringKey, NSBundle, NSDictionary,
    NSNotFound, NSObjectProtocol, NSOperationQueue, NSOrthography, NSPoint, NSRange, NSRect,
    NSRectEdge, NSSize, NSString, NSTextCheckingResult, NSTextCheckingType, NSUndoManager, NSValue,
    ns_string,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use super::{
    ContextAction, ContextMenuState, CorrectionResponse, LookupTarget, NativeTextTarget,
    SpellingTarget, TextCheckingOptions, TextCheckingToggle, TextReplacement,
};
use crate::ui::text_input::{offset_from_utf16, offset_to_utf16};

const WT_ACTION_SHOW: isize = 0;
const WT_ACTION_PROOFREAD: isize = 1;
const WT_ACTION_REWRITE: isize = 2;

static SPELL_LOCK: Mutex<()> = Mutex::new(());

thread_local! {
    static SPEECH_SYNTHESIZER: RefCell<Option<Retained<NSSpeechSynthesizer>>> = const { RefCell::new(None) };
    static WRITING_TOOLS_ANCHOR_RECTS: RefCell<HashMap<usize, NSRect>> = RefCell::new(HashMap::new());
}

fn defer_main(f: impl FnOnce() + 'static) {
    let slot = RefCell::new(Some(f));
    let block = RcBlock::new(move || {
        if let Some(f) = slot.borrow_mut().take() {
            f();
        }
    });
    unsafe { NSOperationQueue::mainQueue().addOperationWithBlock(&block) };
}

fn gpui_view(window: &Window) -> Option<Retained<NSView>> {
    MainThreadMarker::new()?;
    let handle = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        HasWindowHandle::window_handle(window)
    }))
    .ok()?
    .ok()?;
    let RawWindowHandle::AppKit(appkit) = handle.as_raw() else {
        return None;
    };
    unsafe { Retained::retain(appkit.ns_view.as_ptr().cast::<NSView>()) }
}

fn to_appkit_rect(view: &NSView, b: Bounds<Pixels>) -> NSRect {
    let (x, y, w, h) = (
        b.origin.x.to_f64(),
        b.origin.y.to_f64(),
        b.size.width.to_f64(),
        b.size.height.to_f64(),
    );
    let y = if view.isFlipped() {
        y
    } else {
        view.bounds().size.height - y - h
    };
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}

fn to_appkit_point(view: &NSView, p: Point<Pixels>) -> NSPoint {
    let y = p.y.to_f64();
    NSPoint::new(
        p.x.to_f64(),
        if view.isFlipped() {
            y
        } else {
            view.bounds().size.height - y
        },
    )
}

fn resolve_nscolor(window: &Window, pick: fn() -> Retained<NSColor>) -> Option<Hsla> {
    let view = gpui_view(window)?;
    let appearance = NSAppearanceCustomization::effectiveAppearance(&*view);
    let result: Cell<Option<Hsla>> = Cell::new(None);
    let block = StackBlock::new(|| {
        if let Some(c) = pick().colorUsingColorSpace(&NSColorSpace::sRGBColorSpace()) {
            result.set(Some(Hsla::from(Rgba {
                r: c.redComponent() as f32,
                g: c.greenComponent() as f32,
                b: c.blueComponent() as f32,
                a: c.alphaComponent() as f32,
            })));
        }
    });
    appearance.performAsCurrentDrawingAppearance(&block);
    result.get()
}

pub fn system_selection_color(window: &Window) -> Option<Hsla> {
    resolve_nscolor(
        window,
        if window.is_window_active() {
            NSColor::selectedTextBackgroundColor
        } else {
            NSColor::unemphasizedSelectedTextBackgroundColor
        },
    )
}

pub fn system_accent_color(window: &Window) -> Option<Hsla> {
    resolve_nscolor(window, NSColor::controlAccentColor)
}

struct CaretState {
    indicator: Retained<NSTextInsertionIndicator>,
    last_frame: Option<NSRect>,
    visible: bool,
    synced_with_transaction: bool,
}

struct WritingToolsState {
    coordinator: Retained<NSWritingToolsCoordinator>,
    delegate: Retained<WritingToolsDelegate>,
    anchor: Retained<WritingToolsAnchorView>,
}

struct WindowHost {
    view: Retained<NSView>,
    caret: Option<CaretState>,
    services: Option<Retained<ServicesMenuView>>,
    writing_tools: Option<WritingToolsState>,
    multiline_rects: Rc<RefCell<HashMap<EntityId, NSRect>>>,
    alt_cursor_monitor: Option<Retained<AnyObject>>,
}

impl WindowHost {
    fn teardown(&self) {
        if let Some(monitor) = &self.alt_cursor_monitor {
            unsafe { NSEvent::removeMonitor(monitor) };
        }
        if let Some(caret) = &self.caret {
            caret.indicator.removeFromSuperview();
        }
        if let Some(services) = &self.services {
            services.removeFromSuperview();
        }
        if let Some(wt) = &self.writing_tools {
            set_anchor_rect(&self.view, None);
            if wt.coordinator.state() != NSWritingToolsCoordinatorState::Inactive {
                wt.coordinator.stopWritingTools();
            }
            wt.anchor.setWritingToolsCoordinator(None);
            wt.anchor.removeFromSuperview();
            self.view.setWritingToolsCoordinator(None);
        }
    }
}

#[derive(Default)]
struct WindowHosts(HashMap<AnyWindowHandle, WindowHost>);
impl Global for WindowHosts {}

fn ensure_window_host<'a>(window: &Window, cx: &'a mut App) -> Option<&'a mut WindowHost> {
    let handle = Window::window_handle(window);
    if cx.try_global::<WindowHosts>().is_none() {
        cx.set_global(WindowHosts::default());
        cx.on_window_closed(|cx, closed| {
            cx.default_global::<WindowHosts>().0.retain(|h, host| {
                let open = h.window_id() != closed;
                if !open {
                    host.teardown();
                }
                open
            });
        })
        .detach();
    }
    let hosts = &mut cx.global_mut::<WindowHosts>().0;
    if !hosts.contains_key(&handle) {
        hosts.insert(
            handle,
            WindowHost {
                view: gpui_view(window)?,
                caret: None,
                services: None,
                writing_tools: None,
                multiline_rects: Rc::new(RefCell::new(HashMap::new())),
                alt_cursor_monitor: None,
            },
        );
    }
    hosts.get_mut(&handle)
}

pub fn register_multiline_text_bounds(
    window: &Window,
    id: EntityId,
    bounds: Bounds<Pixels>,
    cx: &mut App,
) {
    let Some(host) = ensure_window_host(window, cx) else {
        return;
    };
    let rect = to_appkit_rect(&host.view, bounds);
    host.multiline_rects.borrow_mut().insert(id, rect);
    if host.alt_cursor_monitor.is_none() {
        let view_weak = Weak::from_retained(&host.view);
        let rects = host.multiline_rects.clone();
        let handler = RcBlock::new(move |event: NonNull<NSEvent>| -> *mut NSEvent {
            let ev = unsafe { event.as_ref() };
            if let Some(view) = view_weak.load()
                && let Some(ns_win) = view.window()
                && ns_win.isKeyWindow()
            {
                let loc = ns_win.mouseLocationOutsideOfEventStream();
                let pt = view.convertPoint_fromView(loc, None);
                let inside = rects.borrow().values().any(|r| {
                    pt.x >= r.origin.x
                        && pt.x <= r.origin.x + r.size.width
                        && pt.y >= r.origin.y
                        && pt.y <= r.origin.y + r.size.height
                });
                if inside {
                    let flags = ev.modifierFlags();
                    let alt_only = flags.contains(NSEventModifierFlags::Option)
                        && !flags.contains(NSEventModifierFlags::Shift)
                        && !flags.contains(NSEventModifierFlags::Command)
                        && !flags.contains(NSEventModifierFlags::Control);
                    unsafe {
                        let cursor: *mut AnyObject = if alt_only {
                            msg_send![class!(NSCursor), crosshairCursor]
                        } else {
                            msg_send![class!(NSCursor), IBeamCursor]
                        };
                        if !cursor.is_null() {
                            let _: () = msg_send![cursor, set];
                        }
                    }
                }
            }
            event.as_ptr()
        });
        host.alt_cursor_monitor = unsafe {
            NSEvent::addLocalMonitorForEventsMatchingMask_handler(
                NSEventMask::FlagsChanged,
                &handler,
            )
        };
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
    let Some(mtm) = MainThreadMarker::new() else {
        return false;
    };
    let Some(host) = ensure_window_host(window, cx) else {
        return false;
    };
    let view = host.view.clone();
    let caret = host.caret.get_or_insert_with(|| {
        let ind = NSTextInsertionIndicator::initWithFrame(
            mtm.alloc::<NSTextInsertionIndicator>(),
            NSRect::ZERO,
        );
        ind.setDisplayMode(NSTextInsertionIndicatorDisplayMode::Hidden);
        ind.setAutomaticModeOptions(NSTextInsertionIndicatorAutomaticModeOptions::ShowEffectsView);
        ind.setColor(None);
        // Place dictation glow inside GPUI's view just below the caret so the opaque Metal view doesn't occlude it.
        let weak_ind: Weak<NSTextInsertionIndicator> = Weak::from_retained(&ind);
        let inserter = RcBlock::new(move |effects_view: NonNull<NSView>| {
            if let Some(ind) = weak_ind.load()
                && let Some(superview) = unsafe { ind.superview() }
            {
                superview.addSubview_positioned_relativeTo(
                    unsafe { effects_view.as_ref() },
                    NSWindowOrderingMode::Below,
                    Some(&ind),
                );
            }
        });
        ind.setEffectsViewInserter(Some(&inserter));
        view.addSubview(&ind);
        CaretState {
            indicator: ind,
            last_frame: None,
            visible: false,
            synced_with_transaction: false,
        }
    });

    if unsafe { caret.indicator.superview() }.is_none() {
        view.addSubview(&caret.indicator);
    }
    let frame = to_appkit_rect(
        &view,
        Bounds::new(
            gpui::point(caret_bounds.origin.x - gpui::px(1.0), caret_bounds.origin.y),
            gpui::size(gpui::px(2.0), caret_bounds.size.height),
        ),
    );
    let moved = caret.last_frame != Some(frame);
    if moved {
        caret.indicator.setFrame(frame);
        caret.last_frame = Some(frame);
    }
    let became_visible = !caret.visible;
    if became_visible {
        caret
            .indicator
            .setDisplayMode(NSTextInsertionIndicatorDisplayMode::Automatic);
        caret.visible = true;
    }
    let wants_sync = moved || became_visible;
    if wants_sync != caret.synced_with_transaction {
        window.set_presents_with_transaction(wants_sync);
        caret.synced_with_transaction = wants_sync;
    }
    true
}

pub fn hide_native_caret(window: &Window, cx: &mut App) {
    if !available!(macos = 14.0) || !cx.has_global::<WindowHosts>() {
        return;
    }
    let handle = Window::window_handle(window);
    if let Some(caret) = cx
        .global_mut::<WindowHosts>()
        .0
        .get_mut(&handle)
        .and_then(|h| h.caret.as_mut())
    {
        if caret.visible {
            caret
                .indicator
                .setDisplayMode(NSTextInsertionIndicatorDisplayMode::Hidden);
            caret.visible = false;
        }
        if caret.synced_with_transaction {
            window.set_presents_with_transaction(false);
            caret.synced_with_transaction = false;
        }
    }
}

pub fn default_text_checking_options() -> TextCheckingOptions {
    TextCheckingOptions {
        spell_check: true,
        auto_correct: NSSpellChecker::isAutomaticSpellingCorrectionEnabled(),
        smart_quotes: NSSpellChecker::isAutomaticQuoteSubstitutionEnabled(),
        smart_dashes: NSSpellChecker::isAutomaticDashSubstitutionEnabled(),
        text_replacement: NSSpellChecker::isAutomaticTextReplacementEnabled(),
    }
}

fn ns_range_to_utf8(text: &str, range: NSRange) -> Option<Range<usize>> {
    if range.location == NSNotFound as usize || range.length == 0 {
        return None;
    }
    let end_utf16 = range.location.checked_add(range.length)?;
    let start = offset_from_utf16(text, range.location);
    let end = offset_from_utf16(text, end_utf16);
    (start < end && end <= text.len()).then_some(start..end)
}

fn utf8_range_to_ns(text: &str, range: Range<usize>) -> NSRange {
    let start = offset_to_utf16(text, range.start);
    let end = offset_to_utf16(text, range.end);
    NSRange::new(start, end.saturating_sub(start))
}

fn resolve_language(
    checker: &NSSpellChecker,
    word_range: NSRange,
    ns_text: &NSString,
    orthography: Option<&NSOrthography>,
) -> Retained<NSString> {
    let usable = |lang: Option<Retained<NSString>>| {
        lang.filter(|l| l.length() > 0 && !l.isEqualToString(ns_string!("und")))
    };
    usable(checker.languageForWordRange_inString_orthography(word_range, ns_text, orthography))
        .or_else(|| usable(orthography.map(NSOrthography::dominantLanguage)))
        .or_else(|| checker.userPreferredLanguages().firstObject())
        .unwrap_or_else(|| checker.language())
}

fn preceding_word_range(text: &str, end: usize) -> Option<Range<usize>> {
    let end = end.min(text.len());
    let mut start = end;
    let mut has_alpha = false;
    while let Some((idx, ch)) = text[..start].char_indices().next_back() {
        if ch.is_alphabetic() {
            has_alpha = true;
            start = idx;
        } else if ch == '\'' || ch == '’' {
            start = idx;
        } else if ch.is_alphanumeric() || ch == '_' {
            return None;
        } else {
            break;
        }
    }
    (has_alpha && start < end).then_some(start..end)
}

fn replacement_if_changed(
    text: &str,
    range: Range<usize>,
    replacement: String,
    is_autocorrect: bool,
) -> Option<TextReplacement> {
    let original = &text[range.clone()];
    (replacement != original).then(|| TextReplacement {
        range,
        replacement,
        original: original.to_string(),
        is_autocorrect,
    })
}

pub struct SpellDocument {
    tag: Cell<Option<isize>>,
}

impl Default for SpellDocument {
    fn default() -> Self {
        Self::new()
    }
}

impl SpellDocument {
    pub fn new() -> Self {
        Self {
            tag: Cell::new(None),
        }
    }

    fn with_checker<R>(&self, f: impl FnOnce(&NSSpellChecker, isize) -> R) -> R {
        let _guard = SPELL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tag = match self.tag.get() {
            Some(tag) => tag,
            None => {
                let tag = NSSpellChecker::uniqueSpellDocumentTag();
                self.tag.set(Some(tag));
                tag
            }
        };
        f(&NSSpellChecker::sharedSpellChecker(), tag)
    }

    fn check_string(
        checker: &NSSpellChecker,
        tag: isize,
        ns_text: &NSString,
        range: NSRange,
        types: u64,
        orthography: Option<&mut Option<Retained<NSOrthography>>>,
    ) -> Retained<NSArray<NSTextCheckingResult>> {
        unsafe {
            checker.checkString_range_types_options_inSpellDocumentWithTag_orthography_wordCount(
                ns_text,
                range,
                types,
                None,
                tag,
                orthography,
                ptr::null_mut(),
            )
        }
    }

    pub fn misspelled_ranges(&self, text: &str) -> Vec<Range<usize>> {
        if text.is_empty() {
            return Vec::new();
        }
        self.with_checker(|checker, tag| {
            let ns_text = NSString::from_str(text);
            let results = Self::check_string(
                checker,
                tag,
                &ns_text,
                NSRange::new(0, ns_text.length()),
                NSTextCheckingType::Spelling.0 | NSTextCheckingType::Orthography.0,
                None,
            );
            results
                .iter()
                .filter(|r| r.resultType() == NSTextCheckingType::Spelling)
                .filter_map(|r| ns_range_to_utf8(text, r.range()))
                .collect()
        })
    }

    pub fn check_replacement(
        &self,
        text: &str,
        check_range: Range<usize>,
        trigger_offset: usize,
        trigger: &str,
        options: TextCheckingOptions,
    ) -> Option<TextReplacement> {
        if text.is_empty() || !options.any_substitution() {
            return None;
        }
        let is_quote_or_dash = matches!(trigger, "\"" | "'" | "-");
        let mut types = NSTextCheckingType::Orthography.0;
        if options.smart_quotes {
            types |= NSTextCheckingType::Quote.0;
        }
        if options.smart_dashes {
            types |= NSTextCheckingType::Dash.0;
        }
        if !is_quote_or_dash {
            if options.text_replacement {
                types |= NSTextCheckingType::Replacement.0;
            }
            if options.auto_correct {
                types |= NSTextCheckingType::Correction.0 | NSTextCheckingType::Spelling.0;
            }
        }
        let slice_start = check_range.start.min(text.len());
        let slice_end = check_range.end.min(text.len());
        if types == NSTextCheckingType::Orthography.0 || slice_start >= slice_end {
            return None;
        }

        self.with_checker(|checker, tag| {
            let ns_text = NSString::from_str(text);
            let mut orthography = None;
            let results = Self::check_string(
                checker,
                tag,
                &ns_text,
                utf8_range_to_ns(text, slice_start..slice_end),
                types,
                Some(&mut orthography),
            );
            let boundary_end = trigger_offset.min(slice_end);
            let word_end = boundary_end.saturating_sub(trigger.len());

            for idx in (0..results.count()).rev() {
                let result = results.objectAtIndex(idx);
                let ty = result.resultType();
                let Some(range) = ns_range_to_utf8(text, result.range()) else {
                    continue;
                };
                let Some(rep) = result.replacementString() else {
                    continue;
                };
                let matches_pos =
                    if ty == NSTextCheckingType::Quote || ty == NSTextCheckingType::Dash {
                        range.end == boundary_end
                    } else if ty == NSTextCheckingType::Replacement
                        || ty == NSTextCheckingType::Correction
                    {
                        range.end == word_end
                    } else {
                        false
                    };
                if matches_pos
                    && let Some(tr) = replacement_if_changed(
                        text,
                        range,
                        rep.to_string(),
                        ty == NSTextCheckingType::Correction,
                    )
                {
                    return Some(tr);
                }
            }

            if options.auto_correct
                && !is_quote_or_dash
                && let Some(range) = preceding_word_range(text, word_end)
                && range.start >= slice_start
            {
                let word_ns = utf8_range_to_ns(text, range.clone());
                let lang = resolve_language(checker, word_ns, &ns_text, orthography.as_deref());
                if !checker.preventsAutocorrectionBeforeString_language(
                    &NSString::from_str(trigger),
                    Some(&lang),
                ) && let Some(corr) = checker
                    .correctionForWordRange_inString_language_inSpellDocumentWithTag(
                        word_ns, &ns_text, &lang, tag,
                    )
                {
                    return replacement_if_changed(text, range, corr.to_string(), true);
                }
            }
            None
        })
    }

    pub fn spelling_target(&self, text: &str, word_range: Range<usize>) -> Option<SpellingTarget> {
        if word_range.is_empty() || word_range.end > text.len() {
            return None;
        }
        let word = &text[word_range.clone()];
        if !word.chars().any(char::is_alphabetic) {
            return None;
        }
        self.with_checker(|checker, tag| {
            let learned = checker.hasLearnedWord(&NSString::from_str(word));
            let ns_text = NSString::from_str(text);
            let ns_word_range = utf8_range_to_ns(text, word_range.clone());
            let mut orthography = None;
            let results = Self::check_string(
                checker,
                tag,
                &ns_text,
                NSRange::new(0, ns_text.length()),
                NSTextCheckingType::Spelling.0 | NSTextCheckingType::Orthography.0,
                Some(&mut orthography),
            );
            let misspelled = results.iter().any(|r| {
                r.resultType() == NSTextCheckingType::Spelling && r.range() == ns_word_range
            });
            if !misspelled && !learned {
                return None;
            }
            let guesses = if misspelled {
                let lang =
                    resolve_language(checker, ns_word_range, &ns_text, orthography.as_deref());
                checker
                    .guessesForWordRange_inString_language_inSpellDocumentWithTag(
                        ns_word_range,
                        &ns_text,
                        Some(&lang),
                        tag,
                    )
                    .map(|arr| arr.iter().take(6).map(|s| s.to_string()).collect())
                    .unwrap_or_default()
            } else {
                Vec::new()
            };
            Some(SpellingTarget {
                range: word_range,
                word: word.to_string(),
                guesses,
                misspelled,
                learned,
            })
        })
    }

    pub fn ignore_word(&self, word: &str) {
        if !word.is_empty() {
            self.with_checker(|c, tag| {
                c.ignoreWord_inSpellDocumentWithTag(&NSString::from_str(word), tag);
            });
        }
    }

    pub fn learn_word(&self, word: &str) {
        if !word.is_empty() {
            self.with_checker(|c, _| c.learnWord(&NSString::from_str(word)));
        }
    }

    pub fn unlearn_word(&self, word: &str) {
        if !word.is_empty() {
            self.with_checker(|c, _| c.unlearnWord(&NSString::from_str(word)));
        }
    }

    pub fn record_response(&self, response: CorrectionResponse, correction: &str, original: &str) {
        let ns_response = match response {
            CorrectionResponse::Accepted => NSCorrectionResponse::Accepted,
            CorrectionResponse::Rejected => NSCorrectionResponse::Rejected,
            CorrectionResponse::Ignored => NSCorrectionResponse::Ignored,
            CorrectionResponse::Reverted => NSCorrectionResponse::Reverted,
        };
        self.with_checker(|c, tag| {
            c.recordResponse_toCorrection_forWord_language_inSpellDocumentWithTag(
                ns_response,
                &NSString::from_str(correction),
                &NSString::from_str(original),
                None,
                tag,
            );
        });
    }
}

impl Drop for SpellDocument {
    fn drop(&mut self) {
        if let Some(tag) = self.tag.get()
            && NSSpellChecker::sharedSpellCheckerExists()
        {
            let _guard = SPELL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            NSSpellChecker::sharedSpellChecker().closeSpellDocumentWithTag(tag);
        }
    }
}

pub fn show_correction_indicator(
    window: &mut Window,
    word_bounds: Bounds<Pixels>,
    original: String,
    on_revert: impl FnOnce(&mut Window, &mut App) + 'static,
    cx: &mut App,
) {
    let Some(view) = gpui_view(window) else {
        return;
    };
    if original.is_empty() {
        return;
    }
    let window_cx = window.to_async(cx);
    defer_main(move || {
        let rect = to_appkit_rect(&view, word_bounds);
        let ns_original = NSString::from_str(&original);
        let alternatives: Retained<NSArray<NSString>> = NSArray::new();
        let on_revert = RefCell::new(Some(on_revert));
        let completion = RcBlock::new(move |accepted: *mut NSString| {
            if !accepted.is_null()
                && let Some(revert) = on_revert.borrow_mut().take()
            {
                let mut window_cx = window_cx.clone();
                let _ = window_cx.update(|window, cx| revert(window, cx));
            }
        });
        NSSpellChecker::sharedSpellChecker()
            .showCorrectionIndicatorOfType_primaryString_alternativeStrings_forStringInRect_view_completionHandler(
                NSCorrectionIndicatorType::Reversion,
                &ns_original,
                &alternatives,
                rect,
                &view,
                Some(&completion),
            );
    });
}

pub fn dismiss_correction_indicator(window: &Window) {
    if NSSpellChecker::sharedSpellCheckerExists()
        && let Some(view) = gpui_view(window)
    {
        NSSpellChecker::sharedSpellChecker().dismissCorrectionIndicatorForView(&view);
    }
}

#[derive(Clone, Debug)]
enum MenuChoice {
    Action(ContextAction),
    Lookup,
    Share,
    StartSpeaking,
    StopSpeaking,
    WritingTools(isize),
}

struct MenuTargetIvars {
    choices: RefCell<Vec<MenuChoice>>,
    selected: RefCell<Option<MenuChoice>>,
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
            if let Ok(index) = usize::try_from(sender.tag())
                && let Some(choice) = self.ivars().choices.borrow().get(index).cloned()
            {
                self.ivars().selected.replace(Some(choice));
            }
        }
    }
);

impl MenuTarget {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(MenuTargetIvars {
            choices: RefCell::new(Vec::new()),
            selected: RefCell::new(None),
        });
        unsafe { msg_send![super(this), init] }
    }

    fn register(&self, choice: MenuChoice) -> isize {
        let mut choices = self.ivars().choices.borrow_mut();
        let tag = choices.len() as isize;
        choices.push(choice);
        tag
    }
}

type DefaultItemMeta = (String, Option<Retained<NSImage>>);

fn find_default_item(menu: &NSMenu, action: Sel) -> Option<DefaultItemMeta> {
    menu.itemArray()
        .iter()
        .find(|i| i.action() == Some(action))
        .map(|i| (i.title().to_string(), i.image()))
}

fn find_default_submenu(
    menu: &NSMenu,
    child_action: Sel,
) -> Option<(DefaultItemMeta, Retained<NSMenu>)> {
    menu.itemArray().iter().find_map(|i| {
        let sub = i.submenu()?;
        find_default_item(&sub, child_action)?;
        Some(((i.title().to_string(), i.image()), sub))
    })
}

fn appkit_localized(key: &str, table: &str) -> String {
    let bundle = unsafe { NSBundle::bundleForClass(NSTextView::class()) };
    let ns_key = NSString::from_str(key);
    bundle
        .localizedStringForKey_value_table(&ns_key, Some(&ns_key), Some(&NSString::from_str(table)))
        .to_string()
}

fn undo_redo_titles(mtm: MainThreadMarker) -> (String, String) {
    let mgr = NSUndoManager::new(mtm);
    let pick = |raw: Retained<NSString>, fallback: &str| {
        let s = raw.to_string();
        let trimmed = s.trim();
        if trimmed.is_empty() {
            fallback.to_string()
        } else {
            trimmed.to_string()
        }
    };
    (
        pick(mgr.undoMenuTitleForUndoActionName(ns_string!("")), "Undo"),
        pick(mgr.redoMenuTitleForUndoActionName(ns_string!("")), "Redo"),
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
        .map(|b| {
            b.localizedStringForKey_value_table(key, Some(key), None)
                .to_string()
        })
        .unwrap_or_else(|| "Look Up “%@”".to_string());
    template.replacen("%@", word, 1)
}

struct SubEntry(Sel, &'static str, MenuChoice, bool, Option<bool>);

struct MenuBuilder<'a> {
    mtm: MainThreadMarker,
    menu: Retained<NSMenu>,
    target: &'a MenuTarget,
    default_menu: Option<&'a NSMenu>,
}

impl<'a> MenuBuilder<'a> {
    fn new(
        mtm: MainThreadMarker,
        title: &str,
        target: &'a MenuTarget,
        default_menu: Option<&'a NSMenu>,
    ) -> Self {
        let menu = NSMenu::initWithTitle(mtm.alloc::<NSMenu>(), &NSString::from_str(title));
        menu.setAutoenablesItems(false);
        Self {
            mtm,
            menu,
            target,
            default_menu,
        }
    }

    fn raw(&self, title: &str, action: Option<Sel>) -> Retained<NSMenuItem> {
        unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                self.mtm.alloc::<NSMenuItem>(),
                &NSString::from_str(title),
                action,
                ns_string!(""),
            )
        }
    }

    fn add_full(
        &self,
        title: &str,
        choice: Option<MenuChoice>,
        enabled: bool,
        image: Option<&NSImage>,
        checked: Option<bool>,
        bold: bool,
    ) {
        let item = self.raw(title, choice.is_some().then_some(sel!(performAction:)));
        if let Some(choice) = choice {
            unsafe { item.setTarget(Some(self.target)) };
            item.setTag(self.target.register(choice));
        }
        item.setEnabled(enabled);
        if let Some(image) = image {
            item.setImage(Some(image));
        }
        if let Some(on) = checked {
            item.setState(isize::from(on));
        }
        if bold {
            let font = NSFont::boldSystemFontOfSize(NSFont::menuFontOfSize(0.0).pointSize());
            let attrs = NSDictionary::<NSAttributedStringKey, AnyObject>::from_slices(
                &[unsafe { NSFontAttributeName }],
                &[font.as_ref() as &AnyObject],
            );
            let attr = unsafe {
                NSAttributedString::initWithString_attributes(
                    NSAttributedString::alloc(),
                    &NSString::from_str(title),
                    Some(&attrs),
                )
            };
            item.setAttributedTitle(Some(&attr));
        }
        self.menu.addItem(&item);
    }

    fn add(&self, title: &str, choice: MenuChoice, enabled: bool) {
        self.add_full(title, Some(choice), enabled, None, None, false);
    }

    fn add_bold(&self, title: &str, choice: MenuChoice) {
        self.add_full(title, Some(choice), true, None, None, true);
    }

    fn add_symbol(&self, title: &str, choice: MenuChoice, symbol: &str) {
        let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(
            &NSString::from_str(symbol),
            None,
        );
        self.add_full(title, Some(choice), true, image.as_deref(), None, false);
    }

    fn add_std(&self, sel: Sel, fallback: &str, action: ContextAction, enabled: bool) {
        let meta = self.default_menu.and_then(|m| find_default_item(m, sel));
        let title = meta
            .as_ref()
            .map(|(t, _)| t.clone())
            .unwrap_or_else(|| appkit_localized(fallback, "MenuCommands"));
        self.add_full(
            &title,
            Some(MenuChoice::Action(action)),
            enabled,
            meta.as_ref().and_then(|(_, i)| i.as_deref()),
            None,
            false,
        );
    }

    fn sep(&self) {
        self.menu.addItem(&NSMenuItem::separatorItem(self.mtm));
    }

    fn submenu(&self, probe: Sel, fallback: &str, enabled: bool, entries: &[SubEntry]) {
        let found = self
            .default_menu
            .and_then(|m| find_default_submenu(m, probe));
        let (meta, default_sub) = match found {
            Some((meta, sub)) => (Some(meta), Some(sub)),
            None => (None, None),
        };
        let title = meta.as_ref().map(|(t, _)| t.as_str()).unwrap_or(fallback);
        let parent = self.raw(title, None);
        if let Some(img) = meta.as_ref().and_then(|(_, i)| i.as_deref()) {
            parent.setImage(Some(img));
        }
        parent.setEnabled(enabled);
        let sub = MenuBuilder::new(self.mtm, title, self.target, default_sub.as_deref());
        for SubEntry(sel, fb, choice, on, checked) in entries {
            let m = default_sub
                .as_deref()
                .and_then(|s| find_default_item(s, *sel));
            let t = m.as_ref().map(|(t, _)| t.as_str()).unwrap_or(fb);
            sub.add_full(
                t,
                Some(choice.clone()),
                *on,
                m.as_ref().and_then(|(_, i)| i.as_deref()),
                *checked,
                false,
            );
        }
        self.menu.setSubmenu_forItem(Some(&sub.menu), &parent);
        self.menu.addItem(&parent);
    }
}

struct ServicesMenuViewIvars {
    selected_text: RefCell<Option<String>>,
    editable: Cell<bool>,
    active_target: RefCell<Option<Rc<dyn NativeTextTarget>>>,
    window_cx: AsyncWindowContext,
}

fn is_string_pasteboard_type(ty: &NSPasteboardType) -> bool {
    unsafe {
        ty.isEqualToString(NSPasteboardTypeString)
            || ty.isEqualToString(ns_string!("NSStringPboardType"))
    }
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
            let send_ok = send_type
                .is_none_or(|ty| self.ivars().selected_text.borrow().is_some() && is_string_pasteboard_type(ty));
            let return_ok =
                return_type.is_none_or(|ty| self.ivars().editable.get() && is_string_pasteboard_type(ty));
            if send_ok && return_ok && (send_type.is_some() || return_type.is_some()) {
                return ptr::from_ref(self).cast_mut().cast();
            }
            if let Some(next) = unsafe { self.nextResponder() } {
                return unsafe {
                    msg_send![&*next, validRequestorForSendType: send_type, returnType: return_type]
                };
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
            if !types.iter().any(|ty| is_string_pasteboard_type(&ty)) {
                return Bool::NO;
            }
            pboard.clearContents();
            Bool::new(pboard.setString_forType(&NSString::from_str(&text), unsafe {
                NSPasteboardTypeString
            }))
        }

        #[unsafe(method(readSelectionFromPasteboard:))]
        fn read_selection_from_pasteboard(&self, pboard: &NSPasteboard) -> Bool {
            if !self.ivars().editable.get() {
                return Bool::NO;
            }
            let Some(ns_text) = pboard.stringForType(unsafe { NSPasteboardTypeString }) else {
                return Bool::NO;
            };
            let Some(target) = self.ivars().active_target.borrow().clone() else {
                return Bool::NO;
            };
            let replacement = ns_text.to_string();
            let mut window_cx = self.ivars().window_cx.clone();
            let _ = window_cx.update(|_, cx| {
                target.replace_selection_from_service(&replacement, cx);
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
            active_target: RefCell::new(None),
            window_cx,
        });
        unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] }
    }
}

fn services_menu_view(
    window: &mut Window,
    mtm: MainThreadMarker,
    cx: &mut App,
) -> Option<(Retained<NSView>, Retained<ServicesMenuView>)> {
    static REGISTER_SERVICES: Once = Once::new();
    REGISTER_SERVICES.call_once(|| {
        let types = NSArray::from_slice(&[unsafe { NSPasteboardTypeString }]);
        NSApplication::sharedApplication(mtm)
            .registerServicesMenuSendTypes_returnTypes(&types, &types);
    });
    let window_cx = window.to_async(cx);
    let host = ensure_window_host(window, cx)?;
    let view = host.view.clone();
    let services = host
        .services
        .get_or_insert_with(|| ServicesMenuView::new(mtm, window_cx))
        .clone();
    if unsafe { services.superview() }.is_none() {
        view.addSubview(&services);
    }
    Some((view, services))
}

fn is_speaking() -> bool {
    SPEECH_SYNTHESIZER.with(|s| s.borrow().as_ref().is_some_and(|s| s.isSpeaking()))
}

fn start_speaking(text: &str) {
    SPEECH_SYNTHESIZER.with(|s| {
        s.borrow_mut()
            .get_or_insert_with(NSSpeechSynthesizer::new)
            .startSpeakingString(&NSString::from_str(text));
    });
}

fn stop_speaking() {
    SPEECH_SYNTHESIZER.with(|s| {
        if let Some(synth) = s.borrow().as_ref() {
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

fn show_lookup_in_view(view: &NSView, target: &LookupTarget) {
    let size = target.font_size.max(1.0) as f64;
    let fam = target.font_family.as_str();
    let font = (!fam.is_empty() && fam != ".SystemUIFont" && fam != ".AppleSystemUIFont")
        .then(|| NSFont::fontWithName_size(&NSString::from_str(fam), size))
        .flatten()
        .unwrap_or_else(|| {
            NSFont::systemFontOfSize_weight(size, ns_font_weight(target.font_weight))
        });
    let attrs = NSDictionary::<NSAttributedStringKey, AnyObject>::from_slices(
        &[unsafe { NSFontAttributeName }],
        &[font.as_ref() as &AnyObject],
    );
    let attr = unsafe {
        NSAttributedString::initWithString_attributes(
            NSAttributedString::alloc(),
            &NSString::from_str(&target.text),
            Some(&attrs),
        )
    };
    view.showDefinitionForAttributedString_atPoint(
        Some(&attr),
        to_appkit_point(view, target.baseline_origin),
    );
}

pub fn show_lookup(window: &Window, target: LookupTarget) {
    let Some(view) = gpui_view(window) else {
        return;
    };
    // Defer outside GPUI's event handler so AppKit's nested Look Up runloop
    // cannot collide with GPUI's `AppCell` borrow.
    defer_main(move || show_lookup_in_view(&view, &target));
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
    let Some((view, services_view)) = services_menu_view(window, mtm, cx) else {
        return;
    };
    let ivars = services_view.ivars();
    ivars.selected_text.replace(
        state
            .selected_text
            .as_deref()
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned),
    );
    ivars.editable.set(!state.disabled);
    ivars.active_target.replace(Some(state.target.clone()));
    let event = NSApplication::sharedApplication(mtm).currentEvent();
    let mut window_cx = window.to_async(cx);
    // Defer outside GPUI's mouse handler so `NSMenu`'s modal tracking loop never runs while `AppCell` is borrowed.
    defer_main(move || {
        if let Some(action) =
            run_text_context_menu(&view, &services_view, event.as_deref(), position, &state)
        {
            let _ = window_cx.update(|window, cx| on_action(action, window, cx));
        }
    });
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
    let m = MenuBuilder::new(mtm, "", &target, default_menu.as_deref());
    let editable = !state.disabled;

    if let Some(sp) = state.spelling.as_ref().filter(|_| editable) {
        if sp.misspelled {
            if sp.guesses.is_empty() {
                m.add_full(
                    &appkit_localized("No Guesses Found", "MenuCommands"),
                    None,
                    false,
                    None,
                    None,
                    false,
                );
            } else {
                for guess in &sp.guesses {
                    m.add_bold(
                        guess,
                        MenuChoice::Action(ContextAction::ReplaceSpelling {
                            range: sp.range.clone(),
                            replacement: guess.clone(),
                            original: sp.word.clone(),
                        }),
                    );
                }
            }
            m.sep();
            m.add(
                &appkit_localized("Ignore Spelling", "MenuCommands"),
                MenuChoice::Action(ContextAction::IgnoreSpelling(sp.word.clone())),
                true,
            );
            m.add(
                &appkit_localized("Learn Spelling", "MenuCommands"),
                MenuChoice::Action(ContextAction::LearnSpelling(sp.word.clone())),
                true,
            );
            m.sep();
        } else if sp.learned {
            m.add(
                &appkit_localized("Unlearn Spelling", "MenuCommands"),
                MenuChoice::Action(ContextAction::UnlearnSpelling(sp.word.clone())),
                true,
            );
            m.sep();
        }
    }

    let lookup_target = state.lookup.as_ref().filter(|t| !t.text.is_empty());
    if let Some(lookup) = lookup_target {
        m.add(
            &localized_lookup_title(&lookup.text),
            MenuChoice::Lookup,
            true,
        );
        m.sep();
    }

    m.add_std(
        sel!(cut:),
        "Cut",
        ContextAction::Cut,
        editable && state.has_selection,
    );
    m.add_std(
        sel!(copy:),
        "Copy",
        ContextAction::Copy,
        state.has_selection,
    );
    m.add_std(
        sel!(paste:),
        "Paste",
        ContextAction::Paste,
        editable && state.has_clipboard_text,
    );
    m.add(
        &appkit_localized("Delete", "MenuCommands"),
        MenuChoice::Action(ContextAction::Delete),
        editable && state.has_selection,
    );
    m.add(
        &appkit_localized("Select All", "MenuCommands"),
        MenuChoice::Action(ContextAction::SelectAll),
        state.has_text,
    );

    if !state.extra_items.is_empty() {
        m.sep();
        for extra in &state.extra_items {
            m.add(
                &extra.label,
                MenuChoice::Action(ContextAction::Custom(extra.id)),
                extra.enabled,
            );
        }
    }

    if state.can_undo || state.can_redo {
        let (undo_t, redo_t) = undo_redo_titles(mtm);
        m.sep();
        m.add(
            &undo_t,
            MenuChoice::Action(ContextAction::Undo),
            editable && state.can_undo,
        );
        m.add(
            &redo_t,
            MenuChoice::Action(ContextAction::Redo),
            editable && state.can_redo,
        );
    }

    let share_text = state.selected_text.as_deref().filter(|s| !s.is_empty());
    if let Some(text) = share_text {
        let ns_str = NSString::from_str(text);
        let items = NSArray::from_slice(&[ns_str.as_ref() as &AnyObject]);
        let picker = unsafe {
            NSSharingServicePicker::initWithItems(mtm.alloc::<NSSharingServicePicker>(), &items)
        };
        let std_share = picker.standardShareMenuItem(mtm);
        m.sep();
        m.add_full(
            &std_share.title().to_string(),
            Some(MenuChoice::Share),
            true,
            std_share.image().as_deref(),
            None,
            false,
        );
    }

    let app = NSApplication::sharedApplication(mtm);
    if available!(macos = 15.2)
        && editable
        && view
            .writingToolsCoordinator()
            .is_some_and(|c| c.behavior() != NSWritingToolsBehavior::None)
    {
        let mut added = false;
        for (key, wt_tag, eligible, sym) in [
            (
                "Show Writing Tools",
                WT_ACTION_SHOW,
                true,
                "apple.writing.tools",
            ),
            (
                "Proofread",
                WT_ACTION_PROOFREAD,
                state.has_selection,
                "text.magnifyingglass",
            ),
            (
                "Rewrite",
                WT_ACTION_REWRITE,
                state.has_selection,
                "pencil.arrow.trianglehead.clockwise",
            ),
        ] {
            let probe = m.raw("", Some(sel!(showWritingTools:)));
            probe.setTag(wt_tag);
            if eligible && app.validateMenuItem(&probe) {
                if !added {
                    m.sep();
                    added = true;
                }
                m.add_symbol(
                    &appkit_localized(key, "WritingTools"),
                    MenuChoice::WritingTools(wt_tag),
                    sym,
                );
            }
        }
    }

    m.sep();
    let opts = state.checking_options;
    let toggle = |t| MenuChoice::Action(ContextAction::ToggleChecking(t));
    m.submenu(
        sel!(toggleContinuousSpellChecking:),
        "Spelling and Grammar",
        editable,
        &[
            SubEntry(
                sel!(toggleContinuousSpellChecking:),
                "Check Spelling While Typing",
                toggle(TextCheckingToggle::SpellCheck),
                editable,
                Some(opts.spell_check),
            ),
            SubEntry(
                sel!(toggleAutomaticSpellingCorrection:),
                "Correct Spelling Automatically",
                toggle(TextCheckingToggle::AutoCorrect),
                editable,
                Some(opts.auto_correct),
            ),
        ],
    );
    m.submenu(
        sel!(toggleAutomaticQuoteSubstitution:),
        "Substitutions",
        editable,
        &[
            SubEntry(
                sel!(toggleAutomaticQuoteSubstitution:),
                "Smart Quotes",
                toggle(TextCheckingToggle::SmartQuotes),
                editable,
                Some(opts.smart_quotes),
            ),
            SubEntry(
                sel!(toggleAutomaticDashSubstitution:),
                "Smart Dashes",
                toggle(TextCheckingToggle::SmartDashes),
                editable,
                Some(opts.smart_dashes),
            ),
            SubEntry(
                sel!(toggleAutomaticTextReplacement:),
                "Text Replacement",
                toggle(TextCheckingToggle::TextReplacement),
                editable,
                Some(opts.text_replacement),
            ),
        ],
    );
    let tf = editable && state.has_selection;
    m.submenu(
        sel!(uppercaseWord:),
        "Transformations",
        tf,
        &[
            SubEntry(
                sel!(uppercaseWord:),
                "Make Upper Case",
                MenuChoice::Action(ContextAction::Uppercase),
                tf,
                None,
            ),
            SubEntry(
                sel!(lowercaseWord:),
                "Make Lower Case",
                MenuChoice::Action(ContextAction::Lowercase),
                tf,
                None,
            ),
            SubEntry(
                sel!(capitalizeWord:),
                "Capitalize",
                MenuChoice::Action(ContextAction::Capitalize),
                tf,
                None,
            ),
        ],
    );
    m.submenu(
        sel!(startSpeaking:),
        "Speech",
        true,
        &[
            SubEntry(
                sel!(startSpeaking:),
                "Start Speaking",
                MenuChoice::StartSpeaking,
                state.has_text,
                None,
            ),
            SubEntry(
                sel!(stopSpeaking:),
                "Stop Speaking",
                MenuChoice::StopSpeaking,
                is_speaking(),
                None,
            ),
        ],
    );

    if let Some(event) = event {
        NSMenu::popUpContextMenu_withEvent_forView(&m.menu, event, services_view);
    } else {
        m.menu.popUpMenuPositioningItem_atLocation_inView(
            None,
            to_appkit_point(view, position),
            Some(view),
        );
    }

    match target.ivars().selected.borrow_mut().take()? {
        MenuChoice::Action(action) => Some(action),
        MenuChoice::Lookup => {
            if let Some(lookup) = lookup_target {
                show_lookup_in_view(view, lookup);
            }
            None
        }
        MenuChoice::Share => {
            if let Some(text) = share_text {
                let ns_str = NSString::from_str(text);
                let items = NSArray::from_slice(&[ns_str.as_ref() as &AnyObject]);
                let picker = unsafe {
                    NSSharingServicePicker::initWithItems(
                        mtm.alloc::<NSSharingServicePicker>(),
                        &items,
                    )
                };
                picker.showRelativeToRect_ofView_preferredEdge(
                    NSRect::new(to_appkit_point(view, position), NSSize::new(1.0, 1.0)),
                    view,
                    NSRectEdge::MinY,
                );
            }
            None
        }
        MenuChoice::StartSpeaking => {
            let text = share_text.unwrap_or(&state.full_text);
            if !text.is_empty() {
                start_speaking(text);
            }
            None
        }
        MenuChoice::StopSpeaking => {
            stop_speaking();
            None
        }
        MenuChoice::WritingTools(wt_tag) => {
            defer_main(move || {
                let Some(mtm) = MainThreadMarker::new() else {
                    return;
                };
                let sender = unsafe {
                    NSMenuItem::initWithTitle_action_keyEquivalent(
                        mtm.alloc::<NSMenuItem>(),
                        ns_string!(""),
                        Some(sel!(showWritingTools:)),
                        ns_string!(""),
                    )
                };
                sender.setTag(wt_tag);
                unsafe {
                    let _ = NSApplication::sharedApplication(mtm).sendAction_to_from(
                        sel!(showWritingTools:),
                        None,
                        Some(&sender),
                    );
                }
            });
            None
        }
    }
}

struct WritingToolsDelegateIvars {
    active_target: RefCell<Option<Rc<dyn NativeTextTarget>>>,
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
            _c: &NSWritingToolsCoordinator,
            scope: NSWritingToolsCoordinatorContextScope,
            completion: &DynBlock<dyn Fn(NonNull<NSArray<NSWritingToolsCoordinatorContext>>)>,
        ) {
            let contexts = self
                .with_target(|t, cx| t.writing_tools_snapshot(cx))
                .map_or_else(NSArray::new, |(text, sel)| {
                    let ns = NSString::from_str(&text);
                    let len = ns.length();
                    let range = if scope == NSWritingToolsCoordinatorContextScope::UserSelection
                        && sel.start < sel.end
                        && sel.end <= len
                    {
                        NSRange::new(sel.start, sel.end - sel.start)
                    } else {
                        NSRange::new(0, len)
                    };
                    let ctx = NSWritingToolsCoordinatorContext::initWithAttributedString_range(
                        NSWritingToolsCoordinatorContext::alloc(),
                        &NSAttributedString::from_nsstring(&ns),
                        range,
                    );
                    NSArray::from_retained_slice(&[ctx])
                });
            completion.call((NonNull::from(&*contexts),));
        }

        #[unsafe(method(writingToolsCoordinator:replaceRange:inContext:proposedText:reason:animationParameters:completion:))]
        fn writingToolsCoordinator_replaceRange_inContext_proposedText_reason_animationParameters_completion(
            &self,
            _c: &NSWritingToolsCoordinator,
            range: NSRange,
            _ctx: &NSWritingToolsCoordinatorContext,
            replacement_text: &NSAttributedString,
            _reason: NSWritingToolsCoordinatorTextReplacementReason,
            _anim: Option<&NSWritingToolsCoordinatorAnimationParameters>,
            completion: &DynBlock<dyn Fn(*mut NSAttributedString)>,
        ) {
            let applied = range
                .location
                .checked_add(range.length)
                .and_then(|end| {
                    let text = replacement_text.string().to_string();
                    self.with_target(|t, cx| {
                        Some(t.apply_writing_tools_replacement(range.location..end, &text, cx))
                    })
                })
                .unwrap_or(false);
            completion.call((if applied {
                ptr::from_ref(replacement_text).cast_mut()
            } else {
                ptr::null_mut()
            },));
        }

        #[unsafe(method(writingToolsCoordinator:selectRanges:inContext:completion:))]
        fn writingToolsCoordinator_selectRanges_inContext_completion(
            &self,
            _c: &NSWritingToolsCoordinator,
            ranges: &NSArray<NSValue>,
            _ctx: &NSWritingToolsCoordinatorContext,
            completion: &DynBlock<dyn Fn()>,
        ) {
            if let Some(first) = ranges.firstObject() {
                let r = unsafe { first.rangeValue() };
                if let Some(end) = r.location.checked_add(r.length) {
                    self.with_target(|t, cx| {
                        t.apply_writing_tools_selection(r.location..end, cx);
                        Some(())
                    });
                }
            }
            completion.call(());
        }

        #[unsafe(method(writingToolsCoordinator:requestsBoundingBezierPathsForRange:inContext:completion:))]
        fn writingToolsCoordinator_requestsBoundingBezierPathsForRange_inContext_completion(
            &self,
            _c: &NSWritingToolsCoordinator,
            _range: NSRange,
            _ctx: &NSWritingToolsCoordinatorContext,
            completion: &DynBlock<dyn Fn(NonNull<NSArray<NSBezierPath>>)>,
        ) {
            let paths = self
                .ivars()
                .view
                .load()
                .map_or_else(NSArray::new, |anchor| {
                    NSArray::from_retained_slice(&[NSBezierPath::bezierPathWithRect(
                        anchor.bounds(),
                    )])
                });
            completion.call((NonNull::from(&*paths),));
        }

        #[unsafe(method(writingToolsCoordinator:requestsUnderlinePathsForRange:inContext:completion:))]
        fn writingToolsCoordinator_requestsUnderlinePathsForRange_inContext_completion(
            &self,
            _c: &NSWritingToolsCoordinator,
            _r: NSRange,
            _ctx: &NSWritingToolsCoordinatorContext,
            completion: &DynBlock<dyn Fn(NonNull<NSArray<NSBezierPath>>)>,
        ) {
            let empty: Retained<NSArray<NSBezierPath>> = NSArray::new();
            completion.call((NonNull::from(&*empty),));
        }

        #[unsafe(method(writingToolsCoordinator:prepareForTextAnimation:forRange:inContext:completion:))]
        fn writingToolsCoordinator_prepareForTextAnimation_forRange_inContext_completion(
            &self,
            _c: &NSWritingToolsCoordinator,
            _a: NSWritingToolsCoordinatorTextAnimation,
            _r: NSRange,
            _ctx: &NSWritingToolsCoordinatorContext,
            completion: &DynBlock<dyn Fn()>,
        ) {
            completion.call(());
        }

        #[unsafe(method(writingToolsCoordinator:requestsPreviewForTextAnimation:ofRange:inContext:completion:))]
        fn writingToolsCoordinator_requestsPreviewForTextAnimation_ofRange_inContext_completion(
            &self,
            _c: &NSWritingToolsCoordinator,
            _a: NSWritingToolsCoordinatorTextAnimation,
            _r: NSRange,
            _ctx: &NSWritingToolsCoordinatorContext,
            completion: &DynBlock<dyn Fn(*mut NSArray<NSTextPreview>)>,
        ) {
            completion.call((ptr::null_mut(),));
        }

        #[unsafe(method(writingToolsCoordinator:requestsPreviewForRect:inContext:completion:))]
        fn writingToolsCoordinator_requestsPreviewForRect_inContext_completion(
            &self,
            _c: &NSWritingToolsCoordinator,
            _rect: NSRect,
            _ctx: &NSWritingToolsCoordinatorContext,
            completion: &DynBlock<dyn Fn(*mut NSTextPreview)>,
        ) {
            completion.call((ptr::null_mut(),));
        }

        #[unsafe(method(writingToolsCoordinator:finishTextAnimation:forRange:inContext:completion:))]
        fn writingToolsCoordinator_finishTextAnimation_forRange_inContext_completion(
            &self,
            _c: &NSWritingToolsCoordinator,
            _a: NSWritingToolsCoordinatorTextAnimation,
            _r: NSRange,
            _ctx: &NSWritingToolsCoordinatorContext,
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
            active_target: RefCell::new(None),
            window_cx,
            view: Weak::from_retained(view),
        });
        unsafe { msg_send![super(this), init] }
    }

    fn with_target<R>(
        &self,
        f: impl FnOnce(&Rc<dyn NativeTextTarget>, &mut App) -> Option<R>,
    ) -> Option<R> {
        let target = self.ivars().active_target.borrow().clone()?;
        self.ivars()
            .window_cx
            .clone()
            .update(|_, cx| f(&target, cx))
            .ok()
            .flatten()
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
    WRITING_TOOLS_ANCHOR_RECTS.with(|m| {
        m.borrow()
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
    let Ok(types) = std::ffi::CString::new(format!(
        "{}{}{}",
        NSRect::ENCODING,
        <*mut AnyObject>::ENCODING,
        Sel::ENCODING
    )) else {
        return;
    };
    let func: unsafe extern "C-unwind" fn(&NSView, Sel) -> NSRect = gpui_selection_anchor_rect;
    let imp: Imp = unsafe { std::mem::transmute(func) };
    unsafe {
        ffi::class_addMethod(
            ptr::from_ref(cls).cast_mut(),
            sel!(selectionAnchorRect),
            imp,
            types.as_ptr(),
        )
    };
}

fn set_anchor_rect(view: &NSView, rect: Option<NSRect>) -> bool {
    let key = ptr::from_ref(view) as usize;
    WRITING_TOOLS_ANCHOR_RECTS.with(|map| {
        let mut guard = map.borrow_mut();
        let changed = guard.get(&key).copied() != rect;
        if changed {
            match rect {
                Some(rect) => {
                    guard.insert(key, rect);
                }
                None => {
                    guard.remove(&key);
                }
            }
        }
        changed
    })
}

// `NSPopover` caches `GPUIView.selectionAnchorRect` on presentation, so internal GPUI scrolls update `positioningRect`.
fn writing_tools_popover(
    view: &NSView,
    coordinator: &NSWritingToolsCoordinator,
) -> Option<Retained<NSPopover>> {
    let coord_ptr = ptr::from_ref(coordinator).cast::<AnyObject>();
    for child in &view.window()?.childWindows()? {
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
        if let Some(Ok(popover)) = popover.map(Retained::downcast::<NSPopover>) {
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
    if !available!(macos = 15.2) || !cx.has_global::<WindowHosts>() {
        return;
    }
    let Some(host) = cx
        .global::<WindowHosts>()
        .0
        .get(&Window::window_handle(window))
    else {
        return;
    };
    let Some(wt) = host
        .writing_tools
        .as_ref()
        .filter(|_| host.view.writingToolsCoordinator().is_some())
    else {
        return;
    };
    let visible = bounds.intersect(&content_mask);
    if visible.size.width <= gpui::px(0.0) || visible.size.height <= gpui::px(0.0) {
        let offscreen = set_anchor_rect(&host.view, None);
        if wt.coordinator.state() != NSWritingToolsCoordinatorState::Inactive
            || (offscreen && writing_tools_popover(&host.view, &wt.coordinator).is_some())
        {
            wt.coordinator.stopWritingTools();
        }
        return;
    }
    let rect = to_appkit_rect(&host.view, bounds);
    let visible_rect = to_appkit_rect(&host.view, visible);
    if wt.anchor.frame() != rect {
        wt.anchor.setFrame(rect);
    }
    if !set_anchor_rect(&host.view, Some(visible_rect)) {
        return;
    }
    if let Some(popover) = writing_tools_popover(&host.view, &wt.coordinator)
        && popover.isShown()
        && !popover.isDetached()
        && popover.positioningRect() != visible_rect
    {
        popover.setPositioningRect(visible_rect);
    }
}

pub fn attach_writing_tools(
    window: &mut Window,
    target: Rc<dyn NativeTextTarget>,
    bounds: Option<Bounds<Pixels>>,
    cx: &mut App,
) {
    if !available!(macos = 15.2) {
        return;
    }
    let Some(mtm) =
        MainThreadMarker::new().filter(|&m| NSWritingToolsCoordinator::isWritingToolsAvailable(m))
    else {
        return;
    };
    let window_cx = window.to_async(cx);
    let Some(host) = ensure_window_host(window, cx) else {
        return;
    };
    let view = host.view.clone();
    ensure_selection_anchor_rect(&view);
    let wt = host.writing_tools.get_or_insert_with(|| {
        let anchor = WritingToolsAnchorView::new(mtm);
        view.addSubview(&anchor);
        let anchor_view: Retained<NSView> = Retained::into_super(anchor.clone());
        let delegate = WritingToolsDelegate::new(mtm, window_cx, &anchor_view);
        let coordinator = NSWritingToolsCoordinator::initWithDelegate(
            mtm.alloc::<NSWritingToolsCoordinator>(),
            Some(ProtocolObject::from_ref(&*delegate)),
        );
        coordinator.setPreferredBehavior(NSWritingToolsBehavior::Limited);
        coordinator.setEffectContainerView(Some(&anchor_view));
        coordinator.setDecorationContainerView(Some(&anchor_view));
        WritingToolsState {
            coordinator,
            delegate,
            anchor,
        }
    });
    if unsafe { wt.anchor.superview() }.is_none() {
        view.addSubview(&wt.anchor);
    }
    if let Some(bounds) = bounds {
        let rect = to_appkit_rect(&view, bounds);
        if wt.anchor.frame() != rect {
            wt.anchor.setFrame(rect);
        }
        set_anchor_rect(&view, Some(rect));
    } else {
        set_anchor_rect(&view, None);
    }
    wt.delegate.ivars().active_target.replace(Some(target));
    wt.anchor.setWritingToolsCoordinator(None);
    view.setWritingToolsCoordinator(Some(&wt.coordinator));
}

pub fn detach_writing_tools(window: &Window, target_id: EntityId, cx: &mut App) {
    if !available!(macos = 15.2) || !cx.has_global::<WindowHosts>() {
        return;
    }
    let Some(host) = cx
        .global::<WindowHosts>()
        .0
        .get(&Window::window_handle(window))
    else {
        return;
    };
    let Some(wt) = host.writing_tools.as_ref() else {
        return;
    };
    if wt
        .delegate
        .ivars()
        .active_target
        .borrow()
        .as_ref()
        .map(|t| t.target_id())
        != Some(target_id)
    {
        return;
    }
    wt.delegate.ivars().active_target.replace(None);
    set_anchor_rect(&host.view, None);
    if wt.coordinator.state() != NSWritingToolsCoordinatorState::Inactive {
        wt.coordinator.stopWritingTools();
    }
    wt.anchor.setWritingToolsCoordinator(None);
    host.view.setWritingToolsCoordinator(None);
}

#[cfg(test)]
mod tests {
    use super::{SpellDocument, TextCheckingOptions, appkit_localized, localized_lookup_title};

    #[test]
    fn system_localized_menu_titles_are_non_empty() {
        assert!(!appkit_localized("Select All", "MenuCommands").is_empty());
        assert!(!appkit_localized("Delete", "MenuCommands").is_empty());
        assert!(!appkit_localized("Ignore Spelling", "MenuCommands").is_empty());
        assert!(!appkit_localized("Learn Spelling", "MenuCommands").is_empty());
        assert!(!appkit_localized("Show Writing Tools", "WritingTools").is_empty());
        assert!(localized_lookup_title("Cap").contains("Cap"));
    }

    #[test]
    fn spell_document_flags_misspelled_word_and_respects_ignore() {
        let doc = SpellDocument::new();
        let text = "Hello wrold";
        assert_eq!(doc.misspelled_ranges(text), vec![6..11]);
        let target = doc.spelling_target(text, 6..11).expect("misspelled target");
        assert!(target.misspelled);
        assert!(
            target
                .guesses
                .iter()
                .any(|g| g.eq_ignore_ascii_case("world"))
        );
        doc.ignore_word("wrold");
        assert!(doc.misspelled_ranges(text).is_empty());
    }

    #[test]
    fn spell_document_autocorrects_and_substitutes_dashes_and_quotes() {
        let doc = SpellDocument::new();
        let all_on = TextCheckingOptions {
            spell_check: true,
            auto_correct: true,
            smart_quotes: true,
            smart_dashes: true,
            text_replacement: true,
        };
        let corr = doc
            .check_replacement("teh ", 0..4, 4, " ", all_on)
            .expect("autocorrect");
        assert_eq!(
            (
                corr.range,
                corr.original.as_str(),
                corr.replacement.to_lowercase().as_str(),
                corr.is_autocorrect
            ),
            (0..3, "teh", "the", true)
        );
        let dash = doc
            .check_replacement("wait--", 0..6, 6, "-", all_on)
            .expect("em-dash");
        assert_eq!((dash.range, dash.replacement.as_str()), (4..6, "—"));
        let quote = doc
            .check_replacement("\"hello", 0..1, 1, "\"", all_on)
            .expect("smart quote");
        assert_eq!(quote.range, 0..1);
        assert_ne!(quote.replacement, "\"");
    }
}
