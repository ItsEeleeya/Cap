use cap_notes::{BlockKind, LinkAt, Pos, Selection, word_range_at};
use gpui::{
    ClipboardItem, Context, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels,
    Point, ScrollWheelEvent, Window, point, px,
};

use crate::editor::{ContextMenu, Drag, DragUnit, NotesEditor, NotesEvent, RectSelection};
use crate::layout;
use crate::native::{
    ContextAction, ContextMenuExtra, ContextMenuState, CorrectionResponse, LookupTarget,
};
use crate::store::SourceTarget;

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Hit {
    pub pos: Pos,
    pub upstream: bool,
    pub checkbox: Option<usize>,
    pub link: Option<LinkAt>,
}

pub(crate) const SCROLLBAR_HIT: f32 = 12.;

impl NotesEditor {
    pub(crate) fn hit_test(&mut self, position: Point<Pixels>, window: &mut Window) -> Hit {
        let Some(geometry) = self.store.borrow().geometry else {
            return Hit::default();
        };
        let blocks = self.editor.document().blocks.len();
        if blocks == 0 {
            return Hit::default();
        }
        let (scroll, top_padding, total) = {
            let store = self.store.borrow();
            (store.scroll_y(), store.top_padding(), store.heights.total())
        };
        let y = f32::from(position.y - geometry.bounds.top()) + scroll;
        let (index, local_y) = if y < top_padding {
            (0, f32::MIN)
        } else if y - top_padding >= total {
            (blocks - 1, f32::MAX)
        } else {
            let (index, offset) = self.store.borrow().heights.find(y - top_padding);
            let gap = self
                .store
                .borrow()
                .gap_of(self.editor.document(), index, &self.theme);
            if offset < gap {
                if index > 0 && offset < gap / 2. {
                    (index - 1, f32::MAX)
                } else {
                    (index, f32::MIN)
                }
            } else {
                (index, offset - gap)
            }
        };
        let block = &self.editor.document().blocks[index];
        let m = layout::metrics(block, &self.theme);
        let text_left = geometry.column_left + m.inset;
        let x = f32::from(position.x) - text_left;
        let is_task = matches!(block.kind, BlockKind::Task { .. });
        let theme_checkbox = f32::from(self.theme.checkbox_size);
        let result = self.with_layout(index, window, |layout| {
            let text_y = local_y - m.pad_top;
            let (virtual_offset, upstream) =
                layout.hit(x, text_y.clamp(-1., layout.text_height() + 1.));
            let real = layout.to_real(virtual_offset);
            let row_index = if text_y <= 0. {
                0
            } else {
                ((text_y / m.line_height) as usize).min(layout.rows.len().saturating_sub(1))
            };
            let on_row = layout
                .rows
                .get(row_index)
                .is_some_and(|row| x >= -2. && x <= row.width + 2.)
                && text_y >= 0.
                && text_y <= layout.text_height();
            let checkbox = is_task.then(|| {
                let baseline = layout.baseline(0);
                let center = baseline - layout.cap_height / 2.;
                let left = -f32::from(self.theme.list_indent);
                let slop = 4.;
                x >= left - slop
                    && x <= left + theme_checkbox + slop
                    && (text_y - center).abs() <= theme_checkbox / 2. + slop
            });
            (real, upstream, on_row, checkbox.unwrap_or(false))
        });
        let Some((offset, upstream, on_row, on_checkbox)) = result else {
            return Hit::default();
        };
        let pos = Pos::new(index, offset);
        let link = on_row.then(|| self.editor.link_at(pos)).flatten();
        Hit {
            pos,
            upstream,
            checkbox: on_checkbox.then_some(index),
            link,
        }
    }

    pub(crate) fn mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.focus.is_focused(window) {
            window.focus(&self.focus, cx);
        }
        if self.composition.is_some() {
            self.commit_composition(window, cx);
        }
        self.menu = None;
        self.link_edit = None;
        if self.on_scrollbar(event.position) && event.button == MouseButton::Left {
            self.start_scrollbar_drag(event.position, cx);
            return;
        }
        if event.button == MouseButton::Left
            && event.click_count <= 1
            && !event.modifiers.shift
            && !event.modifiers.secondary()
        {
            let source = self
                .store
                .borrow()
                .source_hits
                .iter()
                .find(|(bounds, _, target)| {
                    *target != SourceTarget::Text && bounds.contains(&event.position)
                })
                .and_then(|(_, index, target)| {
                    let mark = self.sources.get(*index)?;
                    let block = self.document().blocks.get(mark.block)?;
                    if block.origin != cap_notes::Origin::Generated
                        || block.text.as_str() != mark.text.as_ref()
                    {
                        return None;
                    }
                    match target {
                        SourceTarget::Timestamp => Some(NotesEvent::SourceClicked(mark.key)),
                        SourceTarget::Play if mark.playable => {
                            Some(NotesEvent::SourcePlay(mark.key))
                        }
                        _ => None,
                    }
                });
            if let Some(event) = source {
                cx.emit(event);
                return;
            }
            let person = self
                .store
                .borrow()
                .pills
                .iter()
                .find(|(bounds, _)| bounds.contains(&event.position))
                .map(|(_, name)| name.clone());
            if let Some(name) = person {
                cx.emit(NotesEvent::PersonClicked {
                    name,
                    at: event.position,
                });
                return;
            }
        }
        let hit = self.hit_test(event.position, window);
        let before = self.editor.selection();
        match event.button {
            MouseButton::Left => {
                if let Some(index) = hit.checkbox {
                    if !self.read_only {
                        self.toggle_checkbox_at(index, cx);
                    }
                    return;
                }
                if let Some(link) = &hit.link
                    && (self.read_only || event.modifiers.secondary())
                {
                    cx.emit(NotesEvent::OpenLink(link.url.clone()));
                    return;
                }
                self.goal_x = None;
                let drag = match event.click_count {
                    0 | 1 => {
                        if cfg!(target_os = "macos")
                            && event.modifiers.alt
                            && !event.modifiers.shift
                            && !event.modifiers.platform
                            && !event.modifiers.control
                            && let Some(doc_pt) = self.doc_point(event.position)
                        {
                            self.editor.set_selection(Selection::caret(hit.pos));
                            self.rect_selection =
                                Some(self.compute_rect_selection(doc_pt, doc_pt, window));
                            Drag {
                                unit: DragUnit::Rect(doc_pt),
                                anchor: (hit.pos, hit.pos),
                            }
                        } else if event.modifiers.shift {
                            self.rect_selection = None;
                            self.editor.extend_to(hit.pos);
                            let anchor = self.editor.selection().anchor;
                            Drag {
                                unit: DragUnit::Char,
                                anchor: (anchor, anchor),
                            }
                        } else {
                            self.rect_selection = None;
                            self.editor.set_selection(Selection::caret(hit.pos));
                            self.upstream = hit.upstream;
                            Drag {
                                unit: DragUnit::Char,
                                anchor: (hit.pos, hit.pos),
                            }
                        }
                    }
                    2 => {
                        self.rect_selection = None;
                        self.editor.select_word_at(hit.pos);
                        let selection = self.editor.selection();
                        Drag {
                            unit: DragUnit::Word,
                            anchor: (selection.start(), selection.end()),
                        }
                    }
                    _ => {
                        self.rect_selection = None;
                        self.editor.select_block_at(hit.pos);
                        let selection = self.editor.selection();
                        Drag {
                            unit: DragUnit::Block,
                            anchor: (selection.start(), selection.end()),
                        }
                    }
                };
                self.drag = Some(drag);
                self.store.borrow_mut().drag_point = Some(event.position);
                self.after_motion(before, false, cx);
                self.store.borrow_mut().autoscroll = None;
            }
            MouseButton::Right => {
                let selection = self.editor.selection();
                let inside = !selection.is_collapsed()
                    && selection.start() <= hit.pos
                    && hit.pos <= selection.end();
                if !inside {
                    self.editor.set_selection(Selection::caret(hit.pos));
                    self.after_motion(before, false, cx);
                    self.store.borrow_mut().autoscroll = None;
                }
                self.toolbar_visible = false;
                if let Some(host) = self.native_host.clone() {
                    let bounds = self.store.borrow().geometry.map(|g| g.bounds);
                    if !self.read_only {
                        host.attach_writing_tools(window, cx.weak_entity(), bounds, cx);
                    }
                    let sel = self.editor.selection();
                    let block_idx = hit.pos.block;
                    let block = self.editor.document().blocks.get(block_idx);
                    let is_code = block.is_some_and(|b| matches!(b.kind, BlockKind::Code { .. }));
                    let block_text = block.map_or("", |b| b.text.as_str()).to_string();
                    let spelling = (!self.read_only && !is_code)
                        .then(|| {
                            let range = word_range_at(&block_text, hit.pos.offset);
                            (!range.is_empty())
                                .then(|| host.spelling_target(&block_text, range))
                                .flatten()
                        })
                        .flatten();
                    let selected_text = (!sel.is_collapsed())
                        .then(|| self.editor.selected_plain_text())
                        .filter(|s| !s.is_empty());
                    let lookup = {
                        let text = selected_text.clone().or_else(|| {
                            let range = word_range_at(&block_text, hit.pos.offset);
                            (!range.is_empty()).then(|| block_text[range].to_string())
                        });
                        text.map(|t| LookupTarget {
                            text: t,
                            baseline_origin: point(event.position.x, event.position.y),
                            font_family: self.theme.body_font.to_string(),
                            font_size: f32::from(self.theme.body_size),
                            font_weight: 400.0,
                        })
                    };
                    let has_clipboard_text = cx
                        .read_from_clipboard()
                        .and_then(|item| item.text())
                        .is_some_and(|text| !text.is_empty());
                    let has_text = self
                        .editor
                        .document()
                        .blocks
                        .iter()
                        .any(|b| !b.text.is_empty());
                    const EXTRA_PASTE_PLAIN: usize = 1;
                    const EXTRA_OPEN_LINK: usize = 2;
                    const EXTRA_COPY_LINK: usize = 3;
                    const EXTRA_REMOVE_LINK: usize = 4;
                    let mut extra_items = Vec::new();
                    if !self.read_only && has_clipboard_text {
                        extra_items.push(ContextMenuExtra {
                            label: "Paste and Match Style".to_string(),
                            id: EXTRA_PASTE_PLAIN,
                            enabled: true,
                        });
                    }
                    let link = hit.link.clone();
                    if link.is_some() {
                        extra_items.push(ContextMenuExtra {
                            label: self.labels.open_link.to_string(),
                            id: EXTRA_OPEN_LINK,
                            enabled: true,
                        });
                        extra_items.push(ContextMenuExtra {
                            label: self.labels.copy_link.to_string(),
                            id: EXTRA_COPY_LINK,
                            enabled: true,
                        });
                        if !self.read_only {
                            extra_items.push(ContextMenuExtra {
                                label: self.labels.remove_link.to_string(),
                                id: EXTRA_REMOVE_LINK,
                                enabled: true,
                            });
                        }
                    }
                    let menu_state = ContextMenuState {
                        can_undo: self.editor.can_undo(),
                        can_redo: self.editor.can_redo(),
                        has_selection: !sel.is_collapsed(),
                        has_clipboard_text,
                        has_text,
                        disabled: self.read_only,
                        lookup,
                        spelling,
                        checking_options: self.checking_options,
                        selected_text,
                        full_text: block_text,
                        editor: cx.weak_entity(),
                        extra_items,
                    };
                    let weak = cx.weak_entity();
                    let action_host = host.clone();
                    let shown = host.show_context_menu(
                        window,
                        event.position,
                        menu_state,
                        Box::new(move |action, window, cx| {
                            let _ = weak.update(cx, |this, cx| match action {
                                ContextAction::Undo => {
                                    this.on_undo(&crate::actions::Undo, window, cx);
                                }
                                ContextAction::Redo => {
                                    this.on_redo(&crate::actions::Redo, window, cx);
                                }
                                ContextAction::Cut => {
                                    if !this.read_only && this.copy_selection(cx) {
                                        this.edit(cx, |e| e.delete_selection());
                                    }
                                }
                                ContextAction::Copy => {
                                    this.copy_selection(cx);
                                }
                                ContextAction::Paste => this.paste_clipboard(false, cx),
                                ContextAction::Delete => {
                                    if !this.read_only && !this.editor.selection().is_collapsed() {
                                        this.edit(cx, |e| e.delete_selection());
                                    }
                                }
                                ContextAction::SelectAll => {
                                    let before = this.editor.selection();
                                    this.editor.select_all();
                                    this.after_motion(before, false, cx);
                                    this.store.borrow_mut().autoscroll = None;
                                }
                                ContextAction::Uppercase => {
                                    this.transform_selection(|s| s.to_uppercase(), cx);
                                }
                                ContextAction::Lowercase => {
                                    this.transform_selection(|s| s.to_lowercase(), cx);
                                }
                                ContextAction::Capitalize => {
                                    this.transform_selection(capitalize_words, cx);
                                }
                                ContextAction::ReplaceSpelling {
                                    range,
                                    replacement,
                                    original,
                                } => {
                                    if !this.read_only {
                                        action_host.record_response(
                                            CorrectionResponse::Accepted,
                                            &replacement,
                                            &original,
                                        );
                                        let before = this.editor.selection();
                                        this.editor.set_selection(Selection::new(
                                            Pos::new(block_idx, range.start),
                                            Pos::new(block_idx, range.end),
                                        ));
                                        let change = this.editor.insert_text(&replacement);
                                        this.invalidate_spell_cache();
                                        this.after_edit(change, before, true, cx);
                                    }
                                }
                                ContextAction::IgnoreSpelling(word) => {
                                    action_host.ignore_word(&word);
                                    this.invalidate_spell_cache();
                                    cx.notify();
                                }
                                ContextAction::LearnSpelling(word) => {
                                    action_host.learn_word(&word);
                                    this.invalidate_spell_cache();
                                    cx.notify();
                                }
                                ContextAction::UnlearnSpelling(word) => {
                                    action_host.unlearn_word(&word);
                                    this.invalidate_spell_cache();
                                    cx.notify();
                                }
                                ContextAction::ToggleChecking(toggle) => {
                                    this.checking_options.toggle(toggle);
                                    this.invalidate_spell_cache();
                                    cx.notify();
                                }
                                ContextAction::Custom(EXTRA_PASTE_PLAIN) => {
                                    this.paste_clipboard(true, cx);
                                }
                                ContextAction::Custom(EXTRA_OPEN_LINK) => {
                                    if let Some(link) = &link {
                                        cx.emit(NotesEvent::OpenLink(link.url.clone()));
                                    }
                                }
                                ContextAction::Custom(EXTRA_COPY_LINK) => {
                                    if let Some(link) = &link {
                                        cx.write_to_clipboard(ClipboardItem::new_string(
                                            link.url.clone(),
                                        ));
                                    }
                                }
                                ContextAction::Custom(EXTRA_REMOVE_LINK) => {
                                    if let Some(link) = &link {
                                        this.edit(cx, |editor| {
                                            editor.set_selection(Selection::new(
                                                Pos::new(link.block, link.range.start),
                                                Pos::new(link.block, link.range.end),
                                            ));
                                            editor.set_link(None)
                                        });
                                    }
                                }
                                ContextAction::Custom(_) => {}
                            });
                        }),
                        cx,
                    );
                    if shown {
                        return;
                    }
                }
                let serial = self.next_serial();
                self.menu = Some(ContextMenu {
                    position: event.position,
                    link: hit.link,
                    selected: None,
                    serial,
                });
                cx.notify();
            }
            _ => {}
        }
    }

    pub(crate) fn extend_drag(&mut self, position: Point<Pixels>, window: &mut Window) -> bool {
        let Some(drag) = self.drag else {
            return false;
        };
        let bounds = match self.store.borrow().geometry {
            Some(geometry) => geometry.bounds,
            None => return false,
        };
        let clamped = Point {
            x: position.x,
            y: position
                .y
                .clamp(bounds.top() + px(1.), bounds.bottom() - px(1.)),
        };
        if let DragUnit::Rect(anchor) = drag.unit {
            let Some(head) = self.doc_point(clamped) else {
                return false;
            };
            let next = self.compute_rect_selection(anchor, head, window);
            let changed = self.rect_selection.as_ref() != Some(&next);
            self.rect_selection = Some(next);
            return changed;
        }
        let hit = self.hit_test(clamped, window);
        let doc = self.editor.document();
        let selection = match drag.unit {
            DragUnit::Char => Selection::new(drag.anchor.0, hit.pos),
            DragUnit::Word | DragUnit::Block => {
                let text = &doc.blocks[hit.pos.block].text;
                let range = if drag.unit == DragUnit::Word {
                    word_range_at(text, hit.pos.offset)
                } else {
                    0..text.len()
                };
                let (start, end) = (
                    Pos::new(hit.pos.block, range.start),
                    Pos::new(hit.pos.block, range.end),
                );
                if start < drag.anchor.0 {
                    Selection::new(drag.anchor.1, start)
                } else {
                    Selection::new(drag.anchor.0, end.max(drag.anchor.1))
                }
            }
            DragUnit::Rect(_) => unreachable!(),
        };
        let changed = selection != self.editor.selection();
        self.editor.set_selection(selection);
        if drag.unit == DragUnit::Char && selection.is_collapsed() {
            self.upstream = hit.upstream;
        }
        changed
    }

    pub(crate) fn mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        hovered: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.store.borrow().scrollbar_drag.is_some() {
            if event.pressed_button == Some(MouseButton::Left) {
                self.drag_scrollbar(event.position, cx);
            } else {
                self.store.borrow_mut().scrollbar_drag = None;
            }
            return;
        }
        if self.drag.is_some() {
            if event.pressed_button != Some(MouseButton::Left) {
                self.finish_drag(cx);
                return;
            }
            self.store.borrow_mut().drag_point = Some(event.position);
            let before = self.editor.selection();
            if self.extend_drag(event.position, window) {
                if self.editor.selection() != before {
                    cx.emit(NotesEvent::SelectionChanged);
                }
                self.caret_epoch = std::time::Instant::now();
                cx.notify();
            } else {
                cx.notify();
            }
            return;
        }
        let over_scrollbar = hovered && self.on_scrollbar(event.position);
        self.hover_source((hovered && !over_scrollbar).then_some(event.position), cx);
        let (link, checkbox) = if hovered && !over_scrollbar {
            let hit = self.hit_test(event.position, window);
            (hit.link, hit.checkbox)
        } else {
            (None, None)
        };
        let link_changed = link != self.hover.link;
        if link_changed || checkbox != self.hover.checkbox || over_scrollbar != self.hover.scrollbar
        {
            self.hover.link = link;
            self.hover.checkbox = checkbox;
            self.hover.scrollbar = over_scrollbar;
            if link_changed {
                self.schedule_tooltip(cx);
            }
            cx.notify();
        }
    }

    /// Keep track of the sourced point under the pointer and tell the host
    /// when it changes.
    fn hover_source(&mut self, at: Option<Point<Pixels>>, cx: &mut Context<Self>) {
        let found = at.and_then(|at| {
            let store = self.store.borrow();
            let label = store
                .source_hits
                .iter()
                .find(|(bounds, _, target)| *target != SourceTarget::Text && bounds.contains(&at));
            label
                .or_else(|| store.source_hits.iter().find(|(b, _, _)| b.contains(&at)))
                .map(|(_, mark, target)| (*mark, *target != SourceTarget::Text))
        });
        let before = self.source_hover.map(|h| (h.mark, h.on_label));
        if found == before {
            return;
        }
        let key = |mark: Option<usize>| mark.and_then(|m| self.sources.get(m)).map(|s| s.key);
        let old_key = key(before.map(|(m, _)| m));
        let new_key = key(found.map(|(m, _)| m));
        let since = match (self.source_hover, found) {
            (Some(h), Some((mark, _))) if h.mark == mark => h.since,
            _ => std::time::Instant::now(),
        };
        self.source_hover = found.map(|(mark, on_label)| crate::editor::SourceHover {
            mark,
            on_label,
            since,
        });
        if old_key != new_key {
            cx.emit(NotesEvent::SourceHovered(new_key));
        }
        cx.notify();
    }

    fn finish_drag(&mut self, cx: &mut Context<Self>) {
        self.drag = None;
        self.store.borrow_mut().drag_point = None;
        if !self.editor.selection().is_collapsed() && !self.read_only {
            self.show_toolbar(cx);
        }
        cx.notify();
    }

    pub(crate) fn mouse_up(&mut self, _: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.store.borrow_mut().scrollbar_drag.take().is_some() {
            cx.notify();
            return;
        }
        if self.drag.is_some() {
            self.finish_drag(cx);
        }
    }

    pub(crate) fn scroll_wheel(
        &mut self,
        event: &ScrollWheelEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let line = px(f32::from(self.theme.body_size) * self.theme.body_line_height);
        let delta = event.delta.pixel_delta(line);
        {
            let mut store = self.store.borrow_mut();
            let y = store.scroll_y() - f32::from(delta.y);
            store.set_scroll_y(y);
            store.autoscroll = None;
        }
        let point = self.store.borrow().drag_point;
        if self.drag.is_some()
            && let Some(point) = point
        {
            self.extend_drag(point, window);
        }
        self.hover.tooltip = false;
        self.note_scroll(cx);
    }

    pub(crate) fn scrollbar_metrics(&self) -> Option<(f32, f32, f32, f32)> {
        let store = self.store.borrow();
        let geometry = store.geometry?;
        let viewport = f32::from(geometry.bounds.size.height);
        let content = store.content_height();
        if content <= viewport + 1. {
            return None;
        }
        let track_top = f32::from(geometry.bounds.top()) + 3.;
        let track = viewport - 6.;
        let thumb = (viewport / content * track).max(28.).min(track);
        let max = store.max_scroll().max(1.);
        let top = track_top + (store.scroll_y() / max).clamp(0., 1.) * (track - thumb);
        let x = f32::from(geometry.bounds.right()) - 9.;
        Some((x, top, thumb, track))
    }

    pub(crate) fn on_scrollbar(&self, position: Point<Pixels>) -> bool {
        let Some(geometry) = self.store.borrow().geometry else {
            return false;
        };
        self.scrollbar_metrics().is_some()
            && f32::from(geometry.bounds.right() - position.x) <= SCROLLBAR_HIT
    }

    fn start_scrollbar_drag(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let Some((_, top, thumb, _)) = self.scrollbar_metrics() else {
            return;
        };
        let y = f32::from(position.y);
        let grab = if y >= top && y <= top + thumb {
            y - top
        } else {
            thumb / 2.
        };
        self.store.borrow_mut().scrollbar_drag = Some(grab);
        self.drag_scrollbar(position, cx);
    }

    fn drag_scrollbar(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let Some((_, _, thumb, track)) = self.scrollbar_metrics() else {
            return;
        };
        {
            let mut store = self.store.borrow_mut();
            let Some(grab) = store.scrollbar_drag else {
                return;
            };
            let Some(geometry) = store.geometry else {
                return;
            };
            let track_top = f32::from(geometry.bounds.top()) + 3.;
            let fraction = ((f32::from(position.y) - grab - track_top) / (track - thumb).max(1.))
                .clamp(0., 1.);
            let max = store.max_scroll();
            store.set_scroll_y(fraction * max);
            store.autoscroll = None;
        }
        self.note_scroll(cx);
    }

    fn doc_point(&self, position: Point<Pixels>) -> Option<Point<f32>> {
        let store = self.store.borrow();
        let geometry = store.geometry?;
        Some(Point::new(
            f32::from(position.x) - geometry.column_left,
            f32::from(position.y - geometry.bounds.top()) + store.scroll_y() - store.top_padding(),
        ))
    }

    fn compute_rect_selection(
        &mut self,
        anchor: Point<f32>,
        head: Point<f32>,
        window: &mut Window,
    ) -> RectSelection {
        let min_x = anchor.x.min(head.x);
        let max_x = anchor.x.max(head.x);
        let min_y = anchor.y.min(head.y);
        let max_y = anchor.y.max(head.y);
        let block_count = self.editor.document().blocks.len();
        let mut slices = Vec::new();
        for idx in 0..block_count {
            let (block_top, gap, inset, pad_top) = {
                let store = self.store.borrow();
                let block = &self.editor.document().blocks[idx];
                if block.kind.is_rule() {
                    continue;
                }
                let m = layout::metrics(block, &self.theme);
                (
                    store.heights.prefix(idx),
                    store.gap_of(self.editor.document(), idx, &self.theme),
                    m.inset,
                    m.pad_top,
                )
            };
            let text_top = block_top + gap + pad_top;
            let row_slices = self.with_layout(idx, window, |layout| {
                let mut out = Vec::new();
                for (row_idx, row) in layout.rows.iter().enumerate() {
                    let row_top = text_top + row.top;
                    let row_bottom = row_top + layout.metrics.line_height;
                    if row_bottom < min_y || row_top > max_y {
                        continue;
                    }
                    let (vstart, _) = layout.hit_row(row_idx, min_x - inset);
                    let (vend, _) = layout.hit_row(row_idx, max_x - inset);
                    let start = layout.to_real(vstart);
                    let end = layout.to_real(vend);
                    let (s, e) = if start <= end {
                        (start, end)
                    } else {
                        (end, start)
                    };
                    out.push((idx, s..e));
                }
                out
            });
            if let Some(mut rows) = row_slices {
                slices.append(&mut rows);
            }
        }
        RectSelection {
            anchor,
            head,
            slices,
        }
    }
}

fn capitalize_words(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut new_word = true;
    for ch in s.chars() {
        if ch.is_alphanumeric() {
            if new_word {
                out.extend(ch.to_uppercase());
                new_word = false;
            } else {
                out.extend(ch.to_lowercase());
            }
        } else {
            out.push(ch);
            new_word = true;
        }
    }
    out
}
