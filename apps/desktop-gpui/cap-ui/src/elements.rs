use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext as _, BoxShadow, Context, ElementId, Entity, FocusHandle,
    FontWeight, Hsla, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Render,
    SharedString, StatefulInteractiveElement, Styled, Window, div, hsla, point,
    prelude::FluentBuilder, px, rgb, rgba,
};

use crate::style::{FocusRingStyle, StyleStyled};
use crate::theme::{Appearance, ColorRole, blend_hsla};
use crate::visual_platform::RtlStyled;
use crate::widgets::WidgetContext;

fn role_hover(role: ColorRole) -> Hsla {
    blend_hsla(role.base, role.foreground, 0.12)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SemanticTone {
    #[default]
    Default,
    Primary,
    Secondary,
    Success,
    Warning,
    Danger,
}

impl SemanticTone {
    pub fn role(self, ctx: &WidgetContext) -> ColorRole {
        match self {
            Self::Default => ctx.colors.default,
            Self::Primary => ctx.colors.primary,
            Self::Secondary => ctx.colors.secondary,
            Self::Success => ctx.colors.success,
            Self::Warning => ctx.colors.warning,
            Self::Danger => ctx.colors.danger,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BadgeVariant {
    #[default]
    Soft,
    Solid,
    Outline,
}

pub fn hsla_to_hex(color: Hsla) -> String {
    let c: gpui::Rgba = color.into();
    let r = (c.r.clamp(0.0, 1.0) * 255.0).round() as u8;
    let g = (c.g.clamp(0.0, 1.0) * 255.0).round() as u8;
    let b = (c.b.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{r:02X}{g:02X}{b:02X}")
}

pub fn parse_hex_color(input: &str) -> Option<u32> {
    let trimmed = input.trim().trim_start_matches('#');
    if trimmed.len() == 6 {
        u32::from_str_radix(trimmed, 16).ok()
    } else if trimmed.len() == 3 {
        let mut expanded = String::with_capacity(6);
        for ch in trimmed.chars() {
            expanded.push(ch);
            expanded.push(ch);
        }
        u32::from_str_radix(&expanded, 16).ok()
    } else {
        None
    }
}

pub fn divider(ctx: &WidgetContext) -> AnyElement {
    div()
        .w_full()
        .h(px(ctx.style.border_width.max(1.0)))
        .bg(ctx.colors.divider)
        .into_any_element()
}

pub fn section_title(label: impl Into<SharedString>, ctx: &WidgetContext) -> AnyElement {
    div()
        .text_size(px(11.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(ctx.theme.text_muted())
        .child(label.into())
        .into_any_element()
}

pub fn panel(ctx: &WidgetContext, content: impl IntoElement) -> AnyElement {
    let style = ctx.style;
    let colors = ctx.colors;
    div()
        .w_full()
        .p_md(&style)
        .rounded_box(&style)
        .bg(colors.content_secondary)
        .border(px(style.border_width))
        .border_color(colors.divider)
        .child(content)
        .into_any_element()
}

pub fn popover_card(ctx: &WidgetContext, content: impl IntoElement) -> AnyElement {
    let style = ctx.style;
    let colors = ctx.colors;
    let dark = colors.appearance.is_dark();
    let depth = style.depth.clamp(0.25, 1.0);
    div()
        .p_md(&style)
        .rounded_box(&style)
        .bg(colors.content_elevated)
        .border(px(style.border_width))
        .border_color(colors.divider)
        .shadow(vec![BoxShadow {
            color: hsla(0., 0., 0., if dark { 0.45 * depth } else { 0.16 * depth }),
            offset: point(px(0.), px(8. * depth)),
            blur_radius: px(24. * depth),
            spread_radius: px(0.),
            inset: false,
        }])
        .child(content)
        .into_any_element()
}

pub fn badge(
    label: impl Into<SharedString>,
    tone: SemanticTone,
    variant: BadgeVariant,
    with_dot: bool,
    ctx: &WidgetContext,
) -> AnyElement {
    let style = ctx.style;
    let role = tone.role(ctx);
    let (bg, fg, border_color) = match variant {
        BadgeVariant::Soft => (role.soft, role.base, gpui::transparent_black()),
        BadgeVariant::Solid => (role.base, role.foreground, gpui::transparent_black()),
        BadgeVariant::Outline => (gpui::transparent_black(), role.base, role.base),
    };
    let dot_color = match variant {
        BadgeVariant::Solid => role.foreground,
        BadgeVariant::Soft | BadgeVariant::Outline => role.base,
    };

    div()
        .flex()
        .flex_row_dir(ctx.direction)
        .items_center()
        .gap(px(5.))
        .px(px(8.0 * style.density.scale()))
        .py(px(2.5 * style.density.scale()))
        .rounded_selector(&style)
        .bg(bg)
        .when(variant == BadgeVariant::Outline, |el| {
            el.border(px(style.border_width.max(1.0)))
                .border_color(border_color)
        })
        .when(with_dot, |el| {
            el.child(div().size(px(6.)).rounded_full().bg(dot_color))
        })
        .child(
            div()
                .text_size(px(11.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(fg)
                .child(label.into()),
        )
        .into_any_element()
}

pub fn alert(
    title: impl Into<SharedString>,
    description: impl Into<SharedString>,
    tone: SemanticTone,
    ctx: &WidgetContext,
    action: Option<AnyElement>,
) -> AnyElement {
    let style = ctx.style;
    let role = tone.role(ctx);
    let glyph = match tone {
        SemanticTone::Success => "✓",
        SemanticTone::Warning => "!",
        SemanticTone::Danger => "×",
        SemanticTone::Primary | SemanticTone::Secondary => "i",
        SemanticTone::Default => "•",
    };

    div()
        .w_full()
        .p_md(&style)
        .rounded_box(&style)
        .bg(role.soft)
        .border(px(style.border_width.max(1.0)))
        .border_color(hsla(role.base.h, role.base.s, role.base.l, 0.32))
        .flex()
        .flex_row_dir(ctx.direction)
        .items_center()
        .justify_between()
        .gap_md(&style)
        .child(
            div()
                .flex_1()
                .flex()
                .flex_row_dir(ctx.direction)
                .items_start()
                .gap_sm(&style)
                .child(
                    div()
                        .mt(px(1.))
                        .size(px(18.))
                        .rounded_full()
                        .bg(role.base)
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(10.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(role.foreground)
                        .flex_shrink_0()
                        .child(glyph),
                )
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(
                            div()
                                .text_size(px(12.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(ctx.colors.foreground)
                                .child(title.into()),
                        )
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(ctx.theme.text_muted())
                                .child(description.into()),
                        ),
                ),
        )
        .when_some(action, |el, act| el.child(act))
        .into_any_element()
}

pub fn chip_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    active: bool,
    ctx: &WidgetContext,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    let style = ctx.style;
    let colors = ctx.colors;
    let hover_bg = if active {
        role_hover(colors.primary)
    } else {
        colors.default.soft
    };

    div()
        .id(id.into())
        .px(px(9.0 * style.density.scale()))
        .py(px(4.5 * style.density.scale()))
        .rounded_sm_style(&style)
        .border(px(style.border_width.max(1.0)))
        .border_color(if active {
            colors.primary.base
        } else {
            colors.divider
        })
        .bg(if active {
            colors.primary.base
        } else {
            colors.default.base
        })
        .text_size(px(11.))
        .font_weight(if active {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
        .text_color(if active {
            colors.primary.foreground
        } else {
            colors.foreground
        })
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg))
        .on_click(move |_, window, cx| on_click(window, cx))
        .child(label.into())
        .into_any_element()
}

pub fn swatch_button(
    id: impl Into<ElementId>,
    color: Hsla,
    selected: bool,
    size_px: f32,
    ctx: &WidgetContext,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    let ring = if selected {
        ctx.colors.foreground
    } else {
        ctx.colors.divider
    };
    div()
        .id(id.into())
        .size(px(size_px))
        .rounded_full()
        .p(px(2.))
        .border(px(if selected { 2.0 } else { 1.0 }))
        .border_color(ring)
        .cursor_pointer()
        .on_click(move |_, window, cx| on_click(window, cx))
        .child(div().size_full().rounded_full().bg(color))
        .into_any_element()
}

pub fn checkbox(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    description: Option<SharedString>,
    checked: bool,
    disabled: bool,
    ctx: &WidgetContext,
    on_change: impl Fn(bool, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let style = ctx.style;
    let colors = ctx.colors;
    let box_radius = (style.radius_sm * 0.75).min(6.0);
    let hover_bg = if checked {
        role_hover(colors.primary)
    } else {
        colors.default.soft
    };

    let indicator = div()
        .size(px(16.0 * style.density.scale()))
        .rounded(px(box_radius))
        .border(px(style.border_width.max(1.0)))
        .border_color(if checked {
            colors.primary.base
        } else {
            colors.divider
        })
        .bg(if checked {
            colors.primary.base
        } else {
            colors.content_primary
        })
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .when(checked, |el| {
            el.child(
                div()
                    .text_size(px(10.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(colors.primary.foreground)
                    .child("✓"),
            )
        });

    div()
        .id(id.into())
        .flex()
        .flex_row_dir(ctx.direction)
        .items_start()
        .gap_sm(&style)
        .when(!disabled, |el| {
            el.cursor_pointer()
                .hover(move |s| s.bg(hsla(hover_bg.h, hover_bg.s, hover_bg.l, 0.08)))
                .on_click(move |_, window, cx| on_change(!checked, window, cx))
        })
        .when(disabled, |el| el.opacity(0.45))
        .rounded_sm_style(&style)
        .py(px(2.))
        .child(div().pt(px(1.)).child(indicator))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(1.))
                .child(
                    div()
                        .text_size(px(12.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors.foreground)
                        .child(label.into()),
                )
                .when_some(description, |el, desc| {
                    el.child(
                        div()
                            .text_size(px(11.))
                            .text_color(ctx.theme.text_muted())
                            .child(desc),
                    )
                }),
        )
        .into_any_element()
}

pub fn radio_item(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    description: Option<SharedString>,
    selected: bool,
    disabled: bool,
    ctx: &WidgetContext,
    on_select: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    let style = ctx.style;
    let colors = ctx.colors;
    let outer_size = 16.0 * style.density.scale();
    let dot_size = (outer_size * 0.44).max(6.0);

    let circle = div()
        .size(px(outer_size))
        .rounded_full()
        .border(px(if selected {
            1.5
        } else {
            style.border_width.max(1.0)
        }))
        .border_color(if selected {
            colors.primary.base
        } else {
            colors.divider
        })
        .bg(if selected {
            colors.primary.base
        } else {
            colors.content_primary
        })
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .when(selected, |el| {
            el.child(
                div()
                    .size(px(dot_size))
                    .rounded_full()
                    .bg(colors.primary.foreground),
            )
        });

    div()
        .id(id.into())
        .flex()
        .flex_row_dir(ctx.direction)
        .items_start()
        .gap_sm(&style)
        .when(!disabled, |el| {
            el.cursor_pointer()
                .on_click(move |_, window, cx| on_select(window, cx))
        })
        .when(disabled, |el| el.opacity(0.45))
        .py(px(2.))
        .child(div().pt(px(1.)).child(circle))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(1.))
                .child(
                    div()
                        .text_size(px(12.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors.foreground)
                        .child(label.into()),
                )
                .when_some(description, |el, desc| {
                    el.child(
                        div()
                            .text_size(px(11.))
                            .text_color(ctx.theme.text_muted())
                            .child(desc),
                    )
                }),
        )
        .into_any_element()
}

pub struct SelectSpec<'a> {
    pub id: &'static str,
    pub options: &'a [&'static str],
    pub selected: usize,
    pub open: bool,
}

pub fn select_popup(
    spec: SelectSpec<'_>,
    ctx: &WidgetContext,
    on_toggle: impl Fn(&mut Window, &mut App) + 'static,
    on_select: impl Fn(usize, &mut Window, &mut App) + Clone + 'static,
) -> AnyElement {
    let style = ctx.style;
    let colors = ctx.colors;
    let current_label = spec
        .options
        .get(spec.selected)
        .copied()
        .unwrap_or("Select…");
    let hover_bg = colors.default.soft;

    let trigger = div()
        .id((spec.id, 0usize))
        .w_full()
        .h(style.field_height())
        .px_md(&style)
        .rounded_field(&style)
        .bg(colors.content_secondary)
        .border(px(style.border_width.max(1.0)))
        .border_color(if spec.open {
            colors.primary.base
        } else {
            colors.divider
        })
        .flex()
        .flex_row_dir(ctx.direction)
        .items_center()
        .justify_between()
        .gap_sm(&style)
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg))
        .on_click(move |_, window, cx| on_toggle(window, cx))
        .child(
            div()
                .text_size(px(12.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors.foreground)
                .child(current_label),
        )
        .child(
            div()
                .text_size(px(10.))
                .text_color(ctx.theme.text_muted())
                .child(if spec.open { "▴" } else { "▾" }),
        );

    let mut wrapper = div().relative().w_full().child(trigger);

    if spec.open {
        let mut menu = div().flex().flex_col().gap(px(2.));
        for (idx, option) in spec.options.iter().enumerate() {
            let is_selected = idx == spec.selected;
            let on_select = on_select.clone();
            let item_hover = if is_selected {
                colors.primary.soft
            } else {
                colors.default.soft
            };
            menu = menu.child(
                div()
                    .id((spec.id, idx + 1))
                    .w_full()
                    .px_sm(&style)
                    .py(px(5.0 * style.density.scale()))
                    .rounded_sm_style(&style)
                    .bg(if is_selected {
                        colors.primary.soft
                    } else {
                        gpui::transparent_black()
                    })
                    .flex()
                    .flex_row_dir(ctx.direction)
                    .items_center()
                    .justify_between()
                    .cursor_pointer()
                    .hover(move |s| s.bg(item_hover))
                    .on_click(move |_, window, cx| on_select(idx, window, cx))
                    .child(
                        div()
                            .text_size(px(12.))
                            .font_weight(if is_selected {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_color(if is_selected {
                                colors.primary.base
                            } else {
                                colors.foreground
                            })
                            .child(*option),
                    )
                    .when(is_selected, |el| {
                        el.child(
                            div()
                                .text_size(px(11.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(colors.primary.base)
                                .child("✓"),
                        )
                    }),
            );
        }

        wrapper = wrapper.child(div().mt(px(4.)).w_full().child(popover_card(ctx, menu)));
    }

    wrapper.into_any_element()
}

pub fn progress_bar(
    fraction: f32,
    tone: SemanticTone,
    height_px: f32,
    ctx: &WidgetContext,
) -> AnyElement {
    let clamped = fraction.clamp(0.0, 1.0);
    let role = tone.role(ctx);
    let track = ctx.colors.default.base;

    div()
        .w_full()
        .h(px(height_px))
        .rounded_full()
        .bg(track)
        .overflow_hidden()
        .child(
            div()
                .h_full()
                .w(gpui::relative(clamped))
                .rounded_full()
                .bg(role.base),
        )
        .into_any_element()
}

pub fn field_row(
    label: impl Into<SharedString>,
    hint: Option<SharedString>,
    control: impl IntoElement,
    ctx: &WidgetContext,
) -> AnyElement {
    div()
        .w_full()
        .flex()
        .flex_row_dir(ctx.direction)
        .items_center()
        .justify_between()
        .gap_md(&ctx.style)
        .child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .gap(px(1.))
                .child(
                    div()
                        .text_size(px(12.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(ctx.colors.foreground)
                        .child(label.into()),
                )
                .when_some(hint, |el, h| {
                    el.child(
                        div()
                            .text_size(px(11.))
                            .text_color(ctx.theme.text_muted())
                            .child(h),
                    )
                }),
        )
        .child(control)
        .into_any_element()
}

type TextChangeHandler = Rc<dyn Fn(&str, &mut Window, &mut App) + 'static>;
type TextSubmitHandler = Rc<dyn Fn(&str, &mut Window, &mut App) + 'static>;

pub struct TextInput {
    focus_handle: FocusHandle,
    value: String,
    placeholder: SharedString,
    prefix: Option<SharedString>,
    monospace: bool,
    max_len: Option<usize>,
    invalid: bool,
    on_change: Option<TextChangeHandler>,
    on_submit: Option<TextSubmitHandler>,
}

impl TextInput {
    pub fn new(
        placeholder: impl Into<SharedString>,
        initial: impl Into<String>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            value: initial.into(),
            placeholder: placeholder.into(),
            prefix: None,
            monospace: false,
            max_len: None,
            invalid: false,
            on_change: None,
            on_submit: None,
        }
    }

    pub fn with_prefix(mut self, prefix: impl Into<SharedString>) -> Self {
        self.prefix = Some(prefix.into());
        self
    }

    pub fn monospace(mut self, monospace: bool) -> Self {
        self.monospace = monospace;
        self
    }

    pub fn max_len(mut self, max_len: usize) -> Self {
        self.max_len = Some(max_len);
        self
    }

    pub fn on_change(mut self, handler: impl Fn(&str, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }

    pub fn on_submit(mut self, handler: impl Fn(&str, &mut Window, &mut App) + 'static) -> Self {
        self.on_submit = Some(Rc::new(handler));
        self
    }

    pub fn value(&self) -> &str {
        &self.value
    }

    pub fn set_value(&mut self, next: impl Into<String>, cx: &mut Context<Self>) {
        self.value = next.into();
        cx.notify();
    }

    pub fn set_invalid(&mut self, invalid: bool, cx: &mut Context<Self>) {
        if self.invalid != invalid {
            self.invalid = invalid;
            cx.notify();
        }
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        window.focus(&self.focus_handle, cx);
    }

    fn handle_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.as_str();
        let mods = event.keystroke.modifiers;
        let cmd_or_ctrl = mods.platform || mods.control;

        if cmd_or_ctrl && key == "v" {
            if let Some(item) = cx.read_from_clipboard()
                && let Some(text) = item.text()
            {
                let clean: String = text.chars().filter(|c| !c.is_control()).collect();
                if !clean.is_empty() {
                    self.value.push_str(&clean);
                    if let Some(max) = self.max_len {
                        self.value = self.value.chars().take(max).collect();
                    }
                    self.emit_change(window, cx);
                }
            }
            return;
        }

        if cmd_or_ctrl && key == "a" {
            return;
        }

        match key {
            "backspace" => {
                if self.value.pop().is_some() {
                    self.emit_change(window, cx);
                }
            }
            "escape" => {
                window.blur(cx);
                cx.notify();
            }
            "enter" => {
                if let Some(cb) = self.on_submit.clone() {
                    let val = self.value.clone();
                    cb(&val, window, cx);
                }
            }
            _ => {
                if !cmd_or_ctrl
                    && !mods.alt
                    && let Some(ch) = event.keystroke.key_char.as_deref()
                {
                    let printable: String = ch.chars().filter(|c| !c.is_control()).collect();
                    if !printable.is_empty() {
                        self.value.push_str(&printable);
                        if let Some(max) = self.max_len {
                            self.value = self.value.chars().take(max).collect();
                        }
                        self.emit_change(window, cx);
                    }
                }
            }
        }
    }

    fn emit_change(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(cb) = self.on_change.clone() {
            let val = self.value.clone();
            cb(&val, window, cx);
        }
        cx.notify();
    }
}

impl Render for TextInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let wctx = WidgetContext::from_window(window, cx);
        let style = wctx.style;
        let colors = wctx.colors;
        let focused = self.focus_handle.is_focused(window);
        let border_color = if self.invalid {
            colors.danger.base
        } else if focused {
            colors.primary.base
        } else {
            colors.divider
        };

        let focus_shadow = if focused {
            let ring_color = if self.invalid {
                hsla(
                    colors.danger.base.h,
                    colors.danger.base.s,
                    colors.danger.base.l,
                    0.35,
                )
            } else {
                colors.focus
            };
            match style.focus_ring {
                FocusRingStyle::Halo => vec![BoxShadow {
                    color: ring_color,
                    offset: point(px(0.), px(0.)),
                    blur_radius: px(0.),
                    spread_radius: px(2.5),
                    inset: false,
                }],
                FocusRingStyle::DoubleContrast => vec![BoxShadow {
                    color: match colors.appearance {
                        Appearance::Light => rgb(0x18181B).into(),
                        Appearance::Dark => rgba(0xFFFFFFCC).into(),
                    },
                    offset: point(px(0.), px(0.)),
                    blur_radius: px(0.),
                    spread_radius: px(1.5),
                    inset: false,
                }],
                FocusRingStyle::Outline => vec![BoxShadow {
                    color: ring_color,
                    offset: point(px(0.), px(0.)),
                    blur_radius: px(0.),
                    spread_radius: px(1.5),
                    inset: false,
                }],
            }
        } else {
            Vec::new()
        };

        let is_empty = self.value.is_empty();
        let display: SharedString = if is_empty {
            self.placeholder.clone()
        } else {
            self.value.clone().into()
        };
        let focus_handle = self.focus_handle.clone();

        div()
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::handle_key_down))
            .on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| {
                window.focus(&focus_handle, cx);
            })
            .w_full()
            .h(style.field_height())
            .px_sm(&style)
            .rounded_field(&style)
            .bg(colors.content_secondary)
            .border(px(style.border_width.max(1.0)))
            .border_color(border_color)
            .when(!focus_shadow.is_empty(), |el| el.shadow(focus_shadow))
            .flex()
            .flex_row_dir(wctx.direction)
            .items_center()
            .gap(px(4.))
            .cursor_text()
            .when(self.monospace, |el| el.font_family("Menlo"))
            .when_some(self.prefix.clone(), |el, pfx| {
                el.child(
                    div()
                        .text_size(px(12.))
                        .text_color(wctx.theme.text_muted())
                        .child(pfx),
                )
            })
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_row()
                    .items_center()
                    .overflow_hidden()
                    .text_size(px(12.))
                    .text_color(if is_empty {
                        wctx.theme.text_muted()
                    } else {
                        colors.foreground
                    })
                    .child(display)
                    .when(focused, |el| {
                        el.child(
                            div()
                                .ml(px(1.))
                                .w(px(1.5))
                                .h(px(13.))
                                .rounded_full()
                                .bg(colors.primary.base),
                        )
                    }),
            )
    }
}

pub fn create_text_input(
    placeholder: impl Into<SharedString>,
    initial: impl Into<String>,
    cx: &mut App,
) -> Entity<TextInput> {
    let placeholder = placeholder.into();
    let initial = initial.into();
    cx.new(|cx| TextInput::new(placeholder, initial, cx))
}
