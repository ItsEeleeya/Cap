use std::{ops::Range, rc::Rc};

pub trait NativeTextTarget: 'static {
    fn target_id(&self) -> gpui::EntityId;
    fn replace_selection_from_service(&self, text: &str, cx: &mut gpui::App);
    fn writing_tools_snapshot(&self, cx: &gpui::App) -> Option<(String, Range<usize>)>;
    fn apply_writing_tools_replacement(
        &self,
        utf16_range: Range<usize>,
        replacement: &str,
        cx: &mut gpui::App,
    ) -> bool;
    fn apply_writing_tools_selection(&self, utf16_range: Range<usize>, cx: &mut gpui::App);
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContextMenuExtra {
    pub label: String,
    pub id: usize,
    pub enabled: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextCheckingOptions {
    pub spell_check: bool,
    pub auto_correct: bool,
    pub smart_quotes: bool,
    pub smart_dashes: bool,
    pub text_replacement: bool,
}

impl TextCheckingOptions {
    pub const fn disabled() -> Self {
        Self {
            spell_check: false,
            auto_correct: false,
            smart_quotes: false,
            smart_dashes: false,
            text_replacement: false,
        }
    }

    pub fn toggle(&mut self, toggle: TextCheckingToggle) {
        let flag = match toggle {
            TextCheckingToggle::SpellCheck => &mut self.spell_check,
            TextCheckingToggle::AutoCorrect => &mut self.auto_correct,
            TextCheckingToggle::SmartQuotes => &mut self.smart_quotes,
            TextCheckingToggle::SmartDashes => &mut self.smart_dashes,
            TextCheckingToggle::TextReplacement => &mut self.text_replacement,
        };
        *flag = !*flag;
    }

    pub const fn any_substitution(self) -> bool {
        self.auto_correct || self.smart_quotes || self.smart_dashes || self.text_replacement
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextCheckingToggle {
    SpellCheck,
    AutoCorrect,
    SmartQuotes,
    SmartDashes,
    TextReplacement,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CorrectionResponse {
    Accepted,
    Rejected,
    Ignored,
    Reverted,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextReplacement {
    pub range: Range<usize>,
    pub replacement: String,
    pub original: String,
    pub is_autocorrect: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpellingTarget {
    pub range: Range<usize>,
    pub word: String,
    pub guesses: Vec<String>,
    pub misspelled: bool,
    pub learned: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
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
    ReplaceSpelling {
        range: Range<usize>,
        replacement: String,
        original: String,
    },
    IgnoreSpelling(String),
    LearnSpelling(String),
    UnlearnSpelling(String),
    ToggleChecking(TextCheckingToggle),
    Custom(usize),
}

pub struct LookupTarget {
    pub text: String,
    pub baseline_origin: gpui::Point<gpui::Pixels>,
    pub font_family: String,
    pub font_size: f32,
    pub font_weight: f32,
}

pub struct ContextMenuState {
    pub can_undo: bool,
    pub can_redo: bool,
    pub has_selection: bool,
    pub has_clipboard_text: bool,
    pub has_text: bool,
    pub disabled: bool,
    pub lookup: Option<LookupTarget>,
    pub spelling: Option<SpellingTarget>,
    pub checking_options: TextCheckingOptions,
    pub selected_text: Option<String>,
    pub full_text: String,
    pub target: Rc<dyn NativeTextTarget>,
    pub extra_items: Vec<ContextMenuExtra>,
}

#[cfg(target_os = "macos")]
#[path = "macos/text_input.rs"]
mod imp;

#[cfg(not(target_os = "macos"))]
mod imp {
    use std::{ops::Range, rc::Rc};

    use gpui::{App, Bounds, EntityId, Hsla, Pixels, Point, Window};

    use super::{
        ContextAction, ContextMenuState, CorrectionResponse, LookupTarget, NativeTextTarget,
        SpellingTarget, TextCheckingOptions, TextReplacement,
    };

    #[derive(Default)]
    pub struct SpellDocument;

    impl SpellDocument {
        pub fn new() -> Self {
            Self
        }

        pub fn misspelled_ranges(&self, _text: &str) -> Vec<Range<usize>> {
            Vec::new()
        }

        pub fn check_replacement(
            &self,
            _text: &str,
            _check_range: Range<usize>,
            _trigger_offset: usize,
            _trigger: &str,
            _options: TextCheckingOptions,
        ) -> Option<TextReplacement> {
            None
        }

        pub fn spelling_target(
            &self,
            _text: &str,
            _word_range: Range<usize>,
        ) -> Option<SpellingTarget> {
            None
        }

        pub fn ignore_word(&self, _word: &str) {}

        pub fn learn_word(&self, _word: &str) {}

        pub fn unlearn_word(&self, _word: &str) {}

        pub fn record_response(
            &self,
            _response: CorrectionResponse,
            _correction: &str,
            _original: &str,
        ) {
        }
    }

    pub fn default_text_checking_options() -> TextCheckingOptions {
        TextCheckingOptions::disabled()
    }

    pub fn system_accent_color(_window: &Window) -> Option<Hsla> {
        None
    }

    pub fn system_selection_color(_window: &Window) -> Option<Hsla> {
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

    pub fn show_lookup(_window: &Window, _target: LookupTarget) {}

    pub fn show_correction_indicator(
        _window: &mut Window,
        _word_bounds: Bounds<Pixels>,
        _original: String,
        _on_revert: impl FnOnce(&mut Window, &mut App) + 'static,
        _cx: &mut App,
    ) {
    }

    pub fn dismiss_correction_indicator(_window: &Window) {}

    pub fn show_text_context_menu(
        _window: &mut Window,
        _position: Point<Pixels>,
        _state: ContextMenuState,
        _on_action: impl FnOnce(ContextAction, &mut Window, &mut App) + 'static,
        _cx: &mut App,
    ) {
    }

    pub fn attach_writing_tools(
        _window: &mut Window,
        _target: Rc<dyn NativeTextTarget>,
        _bounds: Option<Bounds<Pixels>>,
        _cx: &mut App,
    ) {
    }

    pub fn detach_writing_tools(_window: &Window, _target_id: EntityId, _cx: &mut App) {}

    pub fn update_writing_tools_bounds(
        _window: &Window,
        _bounds: Bounds<Pixels>,
        _content_mask: Bounds<Pixels>,
        _cx: &App,
    ) {
    }

    pub fn register_multiline_text_bounds(
        _window: &Window,
        _id: EntityId,
        _bounds: Bounds<Pixels>,
        _cx: &mut App,
    ) {
    }
}

pub use imp::{
    SpellDocument, attach_writing_tools, default_text_checking_options, detach_writing_tools,
    dismiss_correction_indicator, hide_native_caret, register_multiline_text_bounds,
    show_correction_indicator, show_lookup, show_native_caret, show_text_context_menu,
    system_accent_color, system_selection_color, update_writing_tools_bounds,
};
