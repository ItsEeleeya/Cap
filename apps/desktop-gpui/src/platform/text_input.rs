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
    pub selected_text: Option<String>,
    pub full_text: String,
    pub input: gpui::WeakEntity<crate::ui::TextInputState>,
}

#[cfg(target_os = "macos")]
#[path = "macos/text_input.rs"]
mod imp;

#[cfg(not(target_os = "macos"))]
mod imp {
    use gpui::{App, Bounds, Hsla, Pixels, Point, WeakEntity, Window};

    use super::{ContextAction, ContextMenuState, LookupTarget};
    use crate::ui::TextInputState;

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
        _input: WeakEntity<TextInputState>,
        _bounds: Option<Bounds<Pixels>>,
        _cx: &mut App,
    ) {
    }

    pub fn detach_writing_tools(
        _window: &Window,
        _input: &WeakEntity<TextInputState>,
        _cx: &mut App,
    ) {
    }

    pub fn update_writing_tools_bounds(
        _window: &Window,
        _bounds: Bounds<Pixels>,
        _content_mask: Bounds<Pixels>,
        _cx: &App,
    ) {
    }
}

pub use imp::{
    attach_writing_tools, detach_writing_tools, hide_native_caret, show_lookup, show_native_caret,
    show_text_context_menu, system_accent_color, system_selection_color,
    update_writing_tools_bounds,
};
