use std::{ops::Range, rc::Rc};

use cap_notes_ui::NotesEditor;
use cap_notes_ui::native::{
    ContextAction as NotesContextAction, ContextMenuState as NotesContextMenuState,
    CorrectionResponse as NotesCorrectionResponse, LookupTarget as NotesLookupTarget,
    NotesNativeHost, SpellingTarget as NotesSpellingTarget,
    TextCheckingOptions as NotesTextCheckingOptions, TextCheckingToggle as NotesTextCheckingToggle,
    TextReplacement as NotesTextReplacement,
};
use gpui::{App, Bounds, EntityId, Hsla, Pixels, Point, WeakEntity, Window};

use crate::platform::text_input::{
    self as platform_ti, ContextAction, ContextMenuExtra, ContextMenuState, CorrectionResponse,
    LookupTarget, NativeTextTarget, SpellDocument, SpellingTarget, TextCheckingOptions,
    TextCheckingToggle,
};

struct NotesTextTarget(WeakEntity<NotesEditor>);

impl NativeTextTarget for NotesTextTarget {
    fn target_id(&self) -> EntityId {
        self.0.entity_id()
    }

    fn replace_selection_from_service(&self, text: &str, cx: &mut App) {
        let _ = self.0.update(cx, |editor, cx| {
            editor.replace_selection_from_service(text, cx);
        });
    }

    fn writing_tools_snapshot(&self, cx: &App) -> Option<(String, Range<usize>)> {
        self.0
            .read_with(cx, |editor, _| editor.writing_tools_snapshot())
            .ok()
    }

    fn apply_writing_tools_replacement(
        &self,
        utf16_range: Range<usize>,
        replacement: &str,
        cx: &mut App,
    ) -> bool {
        self.0
            .update(cx, |editor, cx| {
                editor.apply_writing_tools_replacement(utf16_range, replacement, cx)
            })
            .unwrap_or(false)
    }

    fn apply_writing_tools_selection(&self, utf16_range: Range<usize>, cx: &mut App) {
        let _ = self.0.update(cx, |editor, cx| {
            editor.apply_writing_tools_selection(utf16_range, cx);
        });
    }
}

fn to_platform_options(o: NotesTextCheckingOptions) -> TextCheckingOptions {
    TextCheckingOptions {
        spell_check: o.spell_check,
        auto_correct: o.auto_correct,
        smart_quotes: o.smart_quotes,
        smart_dashes: o.smart_dashes,
        text_replacement: o.text_replacement,
    }
}

fn from_platform_options(o: TextCheckingOptions) -> NotesTextCheckingOptions {
    NotesTextCheckingOptions {
        spell_check: o.spell_check,
        auto_correct: o.auto_correct,
        smart_quotes: o.smart_quotes,
        smart_dashes: o.smart_dashes,
        text_replacement: o.text_replacement,
    }
}

fn to_platform_response(r: NotesCorrectionResponse) -> CorrectionResponse {
    match r {
        NotesCorrectionResponse::Accepted => CorrectionResponse::Accepted,
        NotesCorrectionResponse::Rejected => CorrectionResponse::Rejected,
        NotesCorrectionResponse::Ignored => CorrectionResponse::Ignored,
        NotesCorrectionResponse::Reverted => CorrectionResponse::Reverted,
    }
}

fn from_platform_toggle(t: TextCheckingToggle) -> NotesTextCheckingToggle {
    match t {
        TextCheckingToggle::SpellCheck => NotesTextCheckingToggle::SpellCheck,
        TextCheckingToggle::AutoCorrect => NotesTextCheckingToggle::AutoCorrect,
        TextCheckingToggle::SmartQuotes => NotesTextCheckingToggle::SmartQuotes,
        TextCheckingToggle::SmartDashes => NotesTextCheckingToggle::SmartDashes,
        TextCheckingToggle::TextReplacement => NotesTextCheckingToggle::TextReplacement,
    }
}

fn from_platform_action(a: ContextAction) -> NotesContextAction {
    match a {
        ContextAction::Undo => NotesContextAction::Undo,
        ContextAction::Redo => NotesContextAction::Redo,
        ContextAction::Cut => NotesContextAction::Cut,
        ContextAction::Copy => NotesContextAction::Copy,
        ContextAction::Paste => NotesContextAction::Paste,
        ContextAction::Delete => NotesContextAction::Delete,
        ContextAction::SelectAll => NotesContextAction::SelectAll,
        ContextAction::Uppercase => NotesContextAction::Uppercase,
        ContextAction::Lowercase => NotesContextAction::Lowercase,
        ContextAction::Capitalize => NotesContextAction::Capitalize,
        ContextAction::ReplaceSpelling {
            range,
            replacement,
            original,
        } => NotesContextAction::ReplaceSpelling {
            range,
            replacement,
            original,
        },
        ContextAction::IgnoreSpelling(w) => NotesContextAction::IgnoreSpelling(w),
        ContextAction::LearnSpelling(w) => NotesContextAction::LearnSpelling(w),
        ContextAction::UnlearnSpelling(w) => NotesContextAction::UnlearnSpelling(w),
        ContextAction::ToggleChecking(t) => {
            NotesContextAction::ToggleChecking(from_platform_toggle(t))
        }
        ContextAction::Custom(id) => NotesContextAction::Custom(id),
    }
}

struct PlatformNotesHost {
    spell_doc: SpellDocument,
}

impl NotesNativeHost for PlatformNotesHost {
    fn default_checking_options(&self) -> NotesTextCheckingOptions {
        from_platform_options(platform_ti::default_text_checking_options())
    }

    fn misspelled_ranges(&self, text: &str) -> Vec<Range<usize>> {
        self.spell_doc.misspelled_ranges(text)
    }

    fn check_replacement(
        &self,
        text: &str,
        check_range: Range<usize>,
        trigger_offset: usize,
        trigger: &str,
        options: NotesTextCheckingOptions,
    ) -> Option<NotesTextReplacement> {
        let rep = self.spell_doc.check_replacement(
            text,
            check_range,
            trigger_offset,
            trigger,
            to_platform_options(options),
        )?;
        Some(NotesTextReplacement {
            range: rep.range,
            replacement: rep.replacement,
            original: rep.original,
            is_autocorrect: rep.is_autocorrect,
        })
    }

    fn spelling_target(&self, text: &str, word_range: Range<usize>) -> Option<NotesSpellingTarget> {
        let target = self.spell_doc.spelling_target(text, word_range)?;
        Some(NotesSpellingTarget {
            range: target.range,
            word: target.word,
            guesses: target.guesses,
            misspelled: target.misspelled,
            learned: target.learned,
        })
    }

    fn ignore_word(&self, word: &str) {
        self.spell_doc.ignore_word(word);
    }

    fn learn_word(&self, word: &str) {
        self.spell_doc.learn_word(word);
    }

    fn unlearn_word(&self, word: &str) {
        self.spell_doc.unlearn_word(word);
    }

    fn record_response(&self, response: NotesCorrectionResponse, correction: &str, original: &str) {
        self.spell_doc
            .record_response(to_platform_response(response), correction, original);
    }

    fn system_accent_color(&self, window: &Window) -> Option<Hsla> {
        platform_ti::system_accent_color(window)
    }

    fn show_native_caret(
        &self,
        window: &mut Window,
        caret_bounds: Bounds<Pixels>,
        content_mask: Bounds<Pixels>,
        cx: &mut App,
    ) -> bool {
        platform_ti::show_native_caret(window, caret_bounds, content_mask, cx)
    }

    fn hide_native_caret(&self, window: &Window, cx: &mut App) {
        platform_ti::hide_native_caret(window, cx);
    }

    fn show_correction_indicator(
        &self,
        window: &mut Window,
        word_bounds: Bounds<Pixels>,
        original: String,
        on_revert: Box<dyn FnOnce(&mut Window, &mut App) + 'static>,
        cx: &mut App,
    ) {
        platform_ti::show_correction_indicator(window, word_bounds, original, on_revert, cx);
    }

    fn dismiss_correction_indicator(&self, window: &Window) {
        platform_ti::dismiss_correction_indicator(window);
    }

    fn show_context_menu(
        &self,
        window: &mut Window,
        position: Point<Pixels>,
        state: NotesContextMenuState,
        on_action: Box<dyn FnOnce(NotesContextAction, &mut Window, &mut App) + 'static>,
        cx: &mut App,
    ) -> bool {
        if !cfg!(target_os = "macos") {
            return false;
        }
        let lookup = state.lookup.map(|l: NotesLookupTarget| LookupTarget {
            text: l.text,
            baseline_origin: l.baseline_origin,
            font_family: l.font_family,
            font_size: l.font_size,
            font_weight: l.font_weight,
        });
        let spelling = state.spelling.map(|s| SpellingTarget {
            range: s.range,
            word: s.word,
            guesses: s.guesses,
            misspelled: s.misspelled,
            learned: s.learned,
        });
        let extra_items = state
            .extra_items
            .into_iter()
            .map(|e| ContextMenuExtra {
                label: e.label,
                id: e.id,
                enabled: e.enabled,
            })
            .collect();
        let platform_state = ContextMenuState {
            can_undo: state.can_undo,
            can_redo: state.can_redo,
            has_selection: state.has_selection,
            has_clipboard_text: state.has_clipboard_text,
            has_text: state.has_text,
            disabled: state.disabled,
            lookup,
            spelling,
            checking_options: to_platform_options(state.checking_options),
            selected_text: state.selected_text,
            full_text: state.full_text,
            target: Rc::new(NotesTextTarget(state.editor)),
            extra_items,
        };
        platform_ti::show_text_context_menu(
            window,
            position,
            platform_state,
            move |action, window, cx| on_action(from_platform_action(action), window, cx),
            cx,
        );
        true
    }

    fn attach_writing_tools(
        &self,
        window: &mut Window,
        editor: WeakEntity<NotesEditor>,
        bounds: Option<Bounds<Pixels>>,
        cx: &mut App,
    ) {
        platform_ti::attach_writing_tools(window, Rc::new(NotesTextTarget(editor)), bounds, cx);
    }

    fn detach_writing_tools(&self, window: &Window, editor_id: EntityId, cx: &mut App) {
        platform_ti::detach_writing_tools(window, editor_id, cx);
    }

    fn update_writing_tools_bounds(
        &self,
        window: &Window,
        bounds: Bounds<Pixels>,
        content_mask: Bounds<Pixels>,
        cx: &App,
    ) {
        platform_ti::update_writing_tools_bounds(window, bounds, content_mask, cx);
    }

    fn register_multiline_text_bounds(
        &self,
        window: &Window,
        id: EntityId,
        bounds: Bounds<Pixels>,
        cx: &mut App,
    ) {
        platform_ti::register_multiline_text_bounds(window, id, bounds, cx);
    }
}

pub fn notes_native_host() -> Rc<dyn NotesNativeHost> {
    Rc::new(PlatformNotesHost {
        spell_doc: SpellDocument::new(),
    })
}
