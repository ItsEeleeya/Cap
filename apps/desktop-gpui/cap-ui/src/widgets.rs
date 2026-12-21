use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, BoxShadow, DispatchPhase, ElementId, FontWeight, Hsla,
    InteractiveElement, IntoElement, MouseButton, MouseMoveEvent, MouseUpEvent, ParentElement,
    Pixels, RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window, canvas, div,
    point, prelude::FluentBuilder, px, rgb, rgba,
};

use crate::slider::Slider;
use crate::solarium_segmented::{SegmentSizing, SolariumSegmentItem, SolariumSegmentedControl};
use crate::theme::{Appearance, Theme};
use crate::toggle::{Toggle, ToggleSize};
use crate::visual_platform::{
    CaptionSide, LayoutDirection, LinuxDesktop, RtlStyled, VisualPlatform,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ButtonVariant {
    Primary,
    Secondary,
    Subtle,
    Destructive,
}

pub struct WidgetContext {
    pub theme: Theme,
    pub platform: VisualPlatform,
    pub linux_desktop: LinuxDesktop,
    pub direction: LayoutDirection,
    pub solarium_glass: bool,
}

impl WidgetContext {
    pub fn from_window(window: &Window, cx: &App) -> Self {
        let theme = Theme::for_window(window, cx);
        Self {
            theme,
            platform: theme.platform,
            linux_desktop: crate::visual_platform::linux_desktop(cx),
            direction: crate::visual_platform::layout_direction(cx),
            solarium_glass: theme.solarium_glass,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Fluent2Tokens {
    pub control_fill_default: Hsla,
    pub control_fill_secondary: Hsla,
    pub control_fill_tertiary: Hsla,
    pub control_stroke_default: Hsla,
    pub control_elevation_lip: Hsla,
    pub control_strong_stroke_default: Hsla,
    pub card_bg_default: Hsla,
    pub text_primary: Hsla,
    pub text_secondary: Hsla,
    pub subtle_fill_secondary: Hsla,
    pub subtle_fill_tertiary: Hsla,
    pub slider_thumb_bg: Hsla,
    pub dark: bool,
}

impl Fluent2Tokens {
    pub fn for_appearance(appearance: Appearance) -> Self {
        match appearance {
            Appearance::Light => Self {
                control_fill_default: rgba(0xFFFFFFB3).into(),
                control_fill_secondary: rgba(0xF9F9F980).into(),
                control_fill_tertiary: rgba(0xF9F9F94D).into(),
                control_stroke_default: rgba(0x0000000F).into(),
                control_elevation_lip: rgba(0x00000029).into(),
                control_strong_stroke_default: rgba(0x00000072).into(),
                card_bg_default: rgba(0xFFFFFFB3).into(),
                text_primary: rgba(0x000000E4).into(),
                text_secondary: rgba(0x0000009B).into(),
                subtle_fill_secondary: rgba(0x00000009).into(),
                subtle_fill_tertiary: rgba(0x00000006).into(),
                slider_thumb_bg: gpui::white(),
                dark: false,
            },
            Appearance::Dark => Self {
                control_fill_default: rgba(0xFFFFFF0F).into(),
                control_fill_secondary: rgba(0xFFFFFF15).into(),
                control_fill_tertiary: rgba(0xFFFFFF08).into(),
                control_stroke_default: rgba(0xFFFFFF12).into(),
                control_elevation_lip: rgba(0xFFFFFF18).into(),
                control_strong_stroke_default: rgba(0xFFFFFF8B).into(),
                card_bg_default: rgba(0xFFFFFF0D).into(),
                text_primary: rgba(0xFFFFFFFF).into(),
                text_secondary: rgba(0xFFFFFFC8).into(),
                subtle_fill_secondary: rgba(0xFFFFFF0F).into(),
                subtle_fill_tertiary: rgba(0xFFFFFF0A).into(),
                slider_thumb_bg: rgb(0x454545).into(),
                dark: true,
            },
        }
    }

    fn elevation_shadow(self) -> BoxShadow {
        BoxShadow {
            color: self.control_elevation_lip,
            offset: point(px(0.), px(if self.dark { 1. } else { -1. })),
            blur_radius: px(0.),
            spread_radius: px(0.),
            inset: true,
        }
    }
}

fn drop_shadow(color: Hsla, offset_y: f32, blur: f32) -> BoxShadow {
    BoxShadow {
        color,
        offset: point(px(0.), px(offset_y)),
        blur_radius: px(blur),
        spread_radius: px(0.),
        inset: false,
    }
}

fn darken(color: Hsla, amount: f32) -> Hsla {
    Hsla {
        l: (color.l - amount).clamp(0.0, 1.0),
        ..color
    }
}

fn lighten(color: Hsla, amount: f32) -> Hsla {
    Hsla {
        l: (color.l + amount).clamp(0.0, 1.0),
        ..color
    }
}

pub fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    variant: ButtonVariant,
    ctx: &WidgetContext,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    let theme = ctx.theme;
    let label = label.into();

    if ctx.platform.is_windows() {
        let fluent = Fluent2Tokens::for_appearance(theme.appearance);
        let (bg, hover_bg, active_bg, fg, border, shadows) = match variant {
            ButtonVariant::Primary => (
                theme.accent.fill,
                theme.accent.fill_lit,
                darken(theme.accent.fill, 0.05),
                gpui::white(),
                rgba(0xFFFFFF14).into(),
                vec![fluent.elevation_shadow()],
            ),
            ButtonVariant::Secondary => (
                fluent.control_fill_default,
                fluent.control_fill_secondary,
                fluent.control_fill_tertiary,
                fluent.text_primary,
                fluent.control_stroke_default,
                vec![fluent.elevation_shadow()],
            ),
            ButtonVariant::Subtle => (
                gpui::transparent_black(),
                fluent.subtle_fill_secondary,
                fluent.subtle_fill_tertiary,
                fluent.text_primary,
                gpui::transparent_black(),
                Vec::new(),
            ),
            ButtonVariant::Destructive => (
                theme.destructive(),
                lighten(theme.destructive(), 0.05),
                darken(theme.destructive(), 0.06),
                gpui::white(),
                rgba(0xFFFFFF14).into(),
                vec![fluent.elevation_shadow()],
            ),
        };

        return div()
            .id(id)
            .h(px(32.))
            .px(px(14.))
            .rounded(px(8.))
            .border_1()
            .border_color(border)
            .bg(bg)
            .when(!shadows.is_empty(), |el| el.shadow(shadows))
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(13.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(fg)
            .cursor_pointer()
            .hover(move |s| s.bg(hover_bg))
            .active(move |s| s.bg(active_bg))
            .on_click(move |_, window, cx| on_click(window, cx))
            .child(label)
            .into_any_element();
    }

    let (radius, height, pad_x) = match ctx.platform {
        VisualPlatform::MacOs => {
            if ctx.solarium_glass {
                (px(999.), px(30.), px(14.))
            } else {
                (px(7.), px(28.), px(12.))
            }
        }
        VisualPlatform::Windows => unreachable!(),
        VisualPlatform::Linux => (px(8.), px(34.), px(14.)),
    };

    let (bg, hover_bg, active_bg, fg, border) = match variant {
        ButtonVariant::Primary => (
            theme.accent.fill,
            theme.accent.fill_lit,
            darken(theme.accent.fill, 0.05),
            gpui::white(),
            theme.accent.fill,
        ),
        ButtonVariant::Secondary => {
            let border = match ctx.platform {
                VisualPlatform::MacOs if ctx.solarium_glass => match theme.appearance {
                    Appearance::Light => rgba(0xFFFFFFCC).into(),
                    Appearance::Dark => rgba(0xFFFFFF30).into(),
                },
                VisualPlatform::Linux => theme.border_strong(),
                _ => theme.border(),
            };
            (
                theme.control_bg(),
                theme.control_hover_bg(),
                darken(theme.control_bg(), 0.04),
                theme.text(),
                border,
            )
        }
        ButtonVariant::Subtle => (
            gpui::transparent_black(),
            theme.control_hover_bg(),
            theme.track_bg(),
            theme.text(),
            gpui::transparent_black(),
        ),
        ButtonVariant::Destructive => (
            theme.destructive(),
            lighten(theme.destructive(), 0.05),
            darken(theme.destructive(), 0.06),
            gpui::white(),
            theme.destructive(),
        ),
    };

    let shadow =
        if ctx.platform.is_macos() && ctx.solarium_glass && variant != ButtonVariant::Subtle {
            vec![drop_shadow(
                match theme.appearance {
                    Appearance::Light => rgba(0x00000014).into(),
                    Appearance::Dark => rgba(0x00000048).into(),
                },
                1.,
                4.,
            )]
        } else {
            Vec::new()
        };

    div()
        .id(id)
        .h(height)
        .px(pad_x)
        .rounded(radius)
        .border_1()
        .border_color(border)
        .bg(bg)
        .when(!shadow.is_empty(), |el| el.shadow(shadow))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(fg)
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg))
        .active(move |s| s.bg(active_bg))
        .on_click(move |_, window, cx| on_click(window, cx))
        .child(label)
        .into_any_element()
}

#[derive(Default)]
struct WinUiToggleState {
    hovered: bool,
    pressed: bool,
}

type ToggleHandler = Rc<dyn Fn(bool, &mut Window, &mut App) + 'static>;
type SliderChangeHandler = Rc<dyn Fn(f32, &mut Window, &mut App) + 'static>;

#[derive(IntoElement)]
struct WinUiToggle {
    id: ElementId,
    checked: bool,
    theme: Theme,
    direction: LayoutDirection,
    on_toggle: ToggleHandler,
}

impl RenderOnce for WinUiToggle {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let fluent = Fluent2Tokens::for_appearance(self.theme.appearance);
        let state = window.use_keyed_state(self.id.clone(), cx, |_, _| WinUiToggleState::default());
        let (hovered, pressed) = {
            let s = state.read(cx);
            (s.hovered, s.pressed)
        };
        let owner_view = window.current_view();
        let thumb_end = if self.direction.is_rtl() {
            !self.checked
        } else {
            self.checked
        };

        let (track_bg, track_border) = if self.checked {
            let bg = if pressed {
                darken(self.theme.accent.fill, 0.05)
            } else if hovered {
                self.theme.accent.fill_lit
            } else {
                self.theme.accent.fill
            };
            (bg, bg)
        } else {
            let bg = if pressed {
                fluent.control_fill_tertiary
            } else if hovered {
                fluent.control_fill_secondary
            } else {
                gpui::transparent_black()
            };
            (bg, fluent.control_strong_stroke_default)
        };

        let (knob_w, knob_h) = if pressed {
            (px(17.), px(14.))
        } else if hovered {
            (px(14.), px(14.))
        } else {
            (px(12.), px(12.))
        };

        let knob_bg = if self.checked {
            gpui::white()
        } else {
            fluent.text_secondary
        };

        let hover_state = state.clone();
        let down_state = state.clone();
        let up_state = state.clone();
        let up_out_state = state;
        let checked = self.checked;
        let on_toggle = self.on_toggle;

        div()
            .id(self.id)
            .w(px(40.))
            .h(px(20.))
            .px(px(3.))
            .rounded_full()
            .bg(track_bg)
            .border_1()
            .border_color(track_border)
            .flex()
            .items_center()
            .when(thumb_end, |el| el.justify_end())
            .when(!thumb_end, |el| el.justify_start())
            .cursor_pointer()
            .on_hover(move |is_hovered, _, cx| {
                hover_state.update(cx, |s, cx| {
                    s.hovered = *is_hovered;
                    cx.notify();
                });
                cx.notify(owner_view);
            })
            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                down_state.update(cx, |s, cx| {
                    s.pressed = true;
                    cx.notify();
                });
                cx.notify(owner_view);
            })
            .on_mouse_up(MouseButton::Left, move |_, _, cx| {
                up_state.update(cx, |s, cx| {
                    s.pressed = false;
                    cx.notify();
                });
                cx.notify(owner_view);
            })
            .on_mouse_up_out(MouseButton::Left, move |_, _, cx| {
                up_out_state.update(cx, |s, cx| {
                    s.pressed = false;
                    cx.notify();
                });
                cx.notify(owner_view);
            })
            .on_click(move |_, window, cx| on_toggle(!checked, window, cx))
            .child(div().w(knob_w).h(knob_h).rounded_full().bg(knob_bg))
    }
}

pub fn switch(
    id: impl Into<ElementId>,
    checked: bool,
    ctx: &WidgetContext,
    on_toggle: impl Fn(bool, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let theme = ctx.theme;
    let is_rtl = ctx.direction.is_rtl();
    let thumb_end = if is_rtl { !checked } else { checked };

    match ctx.platform {
        VisualPlatform::MacOs => Toggle::plain(&theme, id, checked)
            .solarium(ctx.solarium_glass)
            .size(if ctx.solarium_glass {
                ToggleSize::Solarium
            } else {
                ToggleSize::Md
            })
            .dark(theme.appearance.is_dark())
            .on_fill(theme.accent.fill)
            .off_fill(theme.track_bg())
            .on_change(move |next, window, cx| on_toggle(*next, window, cx))
            .into_any_element(),
        VisualPlatform::Windows => WinUiToggle {
            id: id.into(),
            checked,
            theme,
            direction: ctx.direction,
            on_toggle: Rc::new(on_toggle),
        }
        .into_any_element(),
        VisualPlatform::Linux => {
            let track_bg = if checked {
                theme.accent.fill
            } else {
                theme.track_bg()
            };
            let hover_bg = if checked {
                theme.accent.fill_lit
            } else {
                theme.control_hover_bg()
            };
            let active_bg = if checked {
                darken(theme.accent.fill, 0.05)
            } else {
                darken(theme.track_bg(), 0.04)
            };
            div()
                .id(id)
                .w(px(48.))
                .h(px(24.))
                .px(px(3.))
                .rounded_full()
                .bg(track_bg)
                .border_1()
                .border_color(if checked {
                    theme.accent.fill
                } else {
                    theme.border_strong()
                })
                .flex()
                .items_center()
                .when(thumb_end, |el| el.justify_end())
                .when(!thumb_end, |el| el.justify_start())
                .cursor_pointer()
                .hover(move |s| s.bg(hover_bg))
                .active(move |s| s.bg(active_bg))
                .on_click(move |_, window, cx| on_toggle(!checked, window, cx))
                .child(
                    div()
                        .size(px(18.))
                        .rounded_full()
                        .bg(gpui::white())
                        .border_1()
                        .border_color(rgba(0x0000001C))
                        .shadow(vec![drop_shadow(rgba(0x0000002E).into(), 1., 2.)]),
                )
                .into_any_element()
        }
    }
}

#[derive(Default)]
struct DraggableSliderState {
    dragging: bool,
    hovered: bool,
    track_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DraggableSliderKind {
    Windows,
    Linux,
}

#[derive(IntoElement)]
struct DraggableSlider {
    id: ElementId,
    value: f32,
    theme: Theme,
    direction: LayoutDirection,
    kind: DraggableSliderKind,
    on_change: SliderChangeHandler,
}

fn slider_value_from_x(x: Pixels, bounds: Bounds<Pixels>, is_rtl: bool) -> f32 {
    let width = f32::from(bounds.size.width).max(1.0);
    let rel_x = (f32::from(x - bounds.origin.x) / width).clamp(0.0, 1.0);
    if is_rtl { 1.0 - rel_x } else { rel_x }
}

impl RenderOnce for DraggableSlider {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = self.theme;
        let clamped = self.value.clamp(0.0, 1.0);
        let is_rtl = self.direction.is_rtl();
        let visual_ratio = if is_rtl { 1.0 - clamped } else { clamped };
        let state =
            window.use_keyed_state(self.id.clone(), cx, |_, _| DraggableSliderState::default());
        let (dragging, hovered, track_bounds) = {
            let s = state.read(cx);
            (s.dragging, s.hovered, s.track_bounds.clone())
        };
        let owner_view = window.current_view();

        let (track_h, track_bg, thumb): (Pixels, Hsla, AnyElement) = match self.kind {
            DraggableSliderKind::Windows => {
                let fluent = Fluent2Tokens::for_appearance(theme.appearance);
                let inner_size = if dragging {
                    px(8.)
                } else if hovered {
                    px(14.)
                } else {
                    px(10.)
                };
                let thumb = div()
                    .size(px(20.))
                    .rounded_full()
                    .bg(fluent.slider_thumb_bg)
                    .border_1()
                    .border_color(fluent.control_stroke_default)
                    .shadow(vec![
                        fluent.elevation_shadow(),
                        drop_shadow(rgba(0x00000028).into(), 1., 3.),
                    ])
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(div().size(inner_size).rounded_full().bg(theme.accent.fill))
                    .into_any_element();
                (px(4.), fluent.control_strong_stroke_default, thumb)
            }
            DraggableSliderKind::Linux => {
                let border = if dragging || hovered {
                    theme.accent.fill
                } else {
                    theme.border_strong()
                };
                let thumb = div()
                    .size(px(20.))
                    .rounded_full()
                    .bg(gpui::white())
                    .border_1()
                    .border_color(border)
                    .shadow(vec![drop_shadow(rgba(0x00000026).into(), 1., 3.)])
                    .into_any_element();
                (px(6.), theme.track_bg(), thumb)
            }
        };

        let capture_bounds = track_bounds.clone();
        let down_bounds = track_bounds;
        let down_state = state.clone();
        let hover_state = state.clone();
        let up_state = state.clone();
        let up_out_state = state.clone();
        let paint_state = state;

        let down_on_change = self.on_change.clone();
        let paint_on_change = self.on_change;

        div()
            .id(self.id)
            .relative()
            .w_full()
            .h(px(26.))
            .flex()
            .items_center()
            .cursor_pointer()
            .on_hover(move |is_hovered, _, cx| {
                hover_state.update(cx, |s, cx| {
                    s.hovered = *is_hovered;
                    cx.notify();
                });
                cx.notify(owner_view);
            })
            .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                down_state.update(cx, |s, cx| {
                    s.dragging = true;
                    cx.notify();
                });
                if let Some(bounds) = down_bounds.get() {
                    let next = slider_value_from_x(event.position.x, bounds, is_rtl);
                    down_on_change(next, window, cx);
                }
                cx.notify(owner_view);
            })
            .on_mouse_up(MouseButton::Left, move |_, _, cx| {
                if up_state.read(cx).dragging {
                    up_state.update(cx, |s, cx| {
                        s.dragging = false;
                        cx.notify();
                    });
                    cx.notify(owner_view);
                }
            })
            .on_mouse_up_out(MouseButton::Left, move |_, _, cx| {
                if up_out_state.read(cx).dragging {
                    up_out_state.update(cx, |s, cx| {
                        s.dragging = false;
                        cx.notify();
                    });
                    cx.notify(owner_view);
                }
            })
            .child(
                canvas(
                    move |bounds, _, _| {
                        capture_bounds.set(Some(bounds));
                        bounds
                    },
                    move |bounds, _, window, _cx| {
                        if dragging {
                            let move_state = paint_state.clone();
                            let move_on_change = paint_on_change.clone();
                            window.on_mouse_event(
                                move |event: &MouseMoveEvent, phase, window, cx| {
                                    if phase != DispatchPhase::Capture
                                        || !move_state.read(cx).dragging
                                    {
                                        return;
                                    }
                                    if event.pressed_button == Some(MouseButton::Left) {
                                        let next =
                                            slider_value_from_x(event.position.x, bounds, is_rtl);
                                        move_on_change(next, window, cx);
                                    } else {
                                        move_state.update(cx, |s, cx| {
                                            s.dragging = false;
                                            cx.notify();
                                        });
                                    }
                                    cx.notify(owner_view);
                                },
                            );

                            let release_state = paint_state.clone();
                            window.on_mouse_event(
                                move |event: &MouseUpEvent, phase, _window, cx| {
                                    if phase == DispatchPhase::Capture
                                        && event.button == MouseButton::Left
                                        && release_state.read(cx).dragging
                                    {
                                        release_state.update(cx, |s, cx| {
                                            s.dragging = false;
                                            cx.notify();
                                        });
                                        cx.notify(owner_view);
                                    }
                                },
                            );
                        }
                    },
                )
                .absolute()
                .inset_0(),
            )
            .child(
                div()
                    .relative()
                    .w_full()
                    .h(track_h)
                    .rounded_full()
                    .bg(track_bg)
                    .overflow_hidden()
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .bottom_0()
                            .when(!is_rtl, |el| el.left_0())
                            .when(is_rtl, |el| el.right_0())
                            .w(gpui::relative(clamped))
                            .rounded_full()
                            .bg(theme.accent.fill),
                    ),
            )
            .child(
                div()
                    .absolute()
                    .left(gpui::relative(visual_ratio))
                    .ml(px(-10.))
                    .child(thumb),
            )
    }
}

pub fn slider(
    id: impl Into<ElementId>,
    value: f32,
    ctx: &WidgetContext,
    on_change: impl Fn(f32, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let theme = ctx.theme;

    match ctx.platform {
        VisualPlatform::MacOs => {
            let mut s = Slider::simple(id, value)
                .flex()
                .row_height(px(26.))
                .track(px(5.), theme.track_bg())
                .fill(theme.accent.fill)
                .dark(theme.appearance.is_dark())
                .solarium(ctx.solarium_glass)
                .on_change(move |next, window, cx| on_change(*next, window, cx));
            s = if ctx.solarium_glass {
                s.pill_thumb(px(24.), px(19.), gpui::white(), None)
                    .thumb_shadow()
            } else {
                s.thumb(px(18.), gpui::white(), Some(rgba(0x00000022).into()))
                    .thumb_shadow()
            };
            s.into_any_element()
        }
        VisualPlatform::Windows => DraggableSlider {
            id: id.into(),
            value,
            theme,
            direction: ctx.direction,
            kind: DraggableSliderKind::Windows,
            on_change: Rc::new(on_change),
        }
        .into_any_element(),
        VisualPlatform::Linux => DraggableSlider {
            id: id.into(),
            value,
            theme,
            direction: ctx.direction,
            kind: DraggableSliderKind::Linux,
            on_change: Rc::new(on_change),
        }
        .into_any_element(),
    }
}

pub fn segmented_control(
    id_prefix: &'static str,
    options: &[&'static str],
    selected: usize,
    ctx: &WidgetContext,
    on_select: impl Fn(usize, &mut Window, &mut App) + Clone + 'static,
) -> AnyElement {
    let theme = ctx.theme;
    let dir = ctx.direction;

    match ctx.platform {
        VisualPlatform::MacOs => {
            let items: Vec<SolariumSegmentItem> = options
                .iter()
                .map(|label| SolariumSegmentItem::label(*label))
                .collect();
            SolariumSegmentedControl::new(id_prefix, items, selected)
                .sizing(SegmentSizing::FitContent)
                .dark(theme.appearance.is_dark())
                .active_color(theme.accent.fill)
                .on_select(move |idx, window, cx| on_select(idx, window, cx))
                .into_any_element()
        }
        VisualPlatform::Windows => {
            let fluent = Fluent2Tokens::for_appearance(theme.appearance);
            div()
                .flex()
                .flex_row_dir(dir)
                .gap(px(4.))
                .p(px(3.))
                .rounded(px(8.))
                .bg(fluent.control_fill_default)
                .border_1()
                .border_color(fluent.control_stroke_default)
                .children(options.iter().enumerate().map(|(idx, label)| {
                    let is_selected = idx == selected;
                    let on_select = on_select.clone();
                    let hover_bg = fluent.subtle_fill_secondary;
                    div()
                        .id((id_prefix, idx))
                        .relative()
                        .px(px(12.))
                        .h(px(28.))
                        .rounded(px(6.))
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .text_size(px(12.))
                        .font_weight(if is_selected {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .cursor_pointer()
                        .bg(if is_selected {
                            fluent.control_fill_secondary
                        } else {
                            gpui::transparent_black()
                        })
                        .text_color(if is_selected {
                            fluent.text_primary
                        } else {
                            fluent.text_secondary
                        })
                        .when(!is_selected, |el| el.hover(move |s| s.bg(hover_bg)))
                        .on_click(move |_, window, cx| on_select(idx, window, cx))
                        .child(*label)
                        .when(is_selected, |el| {
                            el.child(
                                div()
                                    .absolute()
                                    .bottom_0()
                                    .h(px(3.))
                                    .w(px(18.))
                                    .rounded_full()
                                    .bg(theme.accent.fill),
                            )
                        })
                }))
                .into_any_element()
        }
        VisualPlatform::Linux => {
            let outer_radius = match ctx.linux_desktop {
                LinuxDesktop::Cosmic => px(999.),
                _ => px(8.),
            };
            let inner_radius = match ctx.linux_desktop {
                LinuxDesktop::Cosmic => px(999.),
                _ => px(6.),
            };
            div()
                .flex()
                .flex_row_dir(dir)
                .gap(px(2.))
                .p(px(3.))
                .rounded(outer_radius)
                .bg(theme.track_bg())
                .border_1()
                .border_color(theme.border_strong())
                .children(options.iter().enumerate().map(|(idx, label)| {
                    let is_selected = idx == selected;
                    let on_select = on_select.clone();
                    let hover_bg = theme.control_hover_bg();
                    div()
                        .id((id_prefix, idx))
                        .px(px(12.))
                        .h(px(28.))
                        .rounded(inner_radius)
                        .flex()
                        .items_center()
                        .text_size(px(12.))
                        .font_weight(if is_selected {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::MEDIUM
                        })
                        .cursor_pointer()
                        .bg(if is_selected {
                            theme.accent.soft_wash
                        } else {
                            gpui::transparent_black()
                        })
                        .border_1()
                        .border_color(if is_selected {
                            theme.accent.focus_ring
                        } else {
                            gpui::transparent_black()
                        })
                        .text_color(if is_selected {
                            theme.accent.ink
                        } else {
                            theme.text_muted()
                        })
                        .when(!is_selected, |el| el.hover(move |s| s.bg(hover_bg)))
                        .on_click(move |_, window, cx| on_select(idx, window, cx))
                        .child(*label)
                }))
                .into_any_element()
        }
    }
}

pub fn card(ctx: &WidgetContext, content: impl IntoElement) -> AnyElement {
    let theme = ctx.theme;
    let (radius, bg, border) = match ctx.platform {
        VisualPlatform::MacOs if ctx.solarium_glass => (
            px(14.),
            theme.card_bg(),
            match theme.appearance {
                Appearance::Light => rgba(0xFFFFFFB8).into(),
                Appearance::Dark => rgba(0xFFFFFF26).into(),
            },
        ),
        VisualPlatform::MacOs => (px(10.), theme.card_bg(), theme.border()),
        VisualPlatform::Windows => {
            let fluent = Fluent2Tokens::for_appearance(theme.appearance);
            (
                px(12.),
                fluent.card_bg_default,
                fluent.control_stroke_default,
            )
        }
        VisualPlatform::Linux => (px(12.), theme.card_bg(), theme.border_strong()),
    };

    div()
        .w_full()
        .p(px(14.))
        .rounded(radius)
        .bg(bg)
        .border_1()
        .border_color(border)
        .when(ctx.platform.is_macos() && ctx.solarium_glass, |el| {
            el.shadow(vec![drop_shadow(
                match theme.appearance {
                    Appearance::Light => rgba(0x0000000E).into(),
                    Appearance::Dark => rgba(0x00000038).into(),
                },
                4.,
                16.,
            )])
        })
        .child(content)
        .into_any_element()
}

pub fn window_caption_chrome(title: &'static str, ctx: &WidgetContext) -> AnyElement {
    let theme = ctx.theme;
    let side = ctx.platform.caption_side(ctx.direction);

    let controls: AnyElement = match ctx.platform {
        VisualPlatform::MacOs => div()
            .flex()
            .flex_row_dir(ctx.direction)
            .items_center()
            .gap(px(8.))
            .px(px(12.))
            .child(
                div()
                    .size(px(12.))
                    .rounded_full()
                    .bg(rgb(0xFF5F57))
                    .border_1()
                    .border_color(rgba(0x00000022)),
            )
            .child(
                div()
                    .size(px(12.))
                    .rounded_full()
                    .bg(rgb(0xFEBC2E))
                    .border_1()
                    .border_color(rgba(0x00000022)),
            )
            .child(
                div()
                    .size(px(12.))
                    .rounded_full()
                    .bg(rgb(0x28C840))
                    .border_1()
                    .border_color(rgba(0x00000022)),
            )
            .into_any_element(),
        VisualPlatform::Windows => {
            let fluent = Fluent2Tokens::for_appearance(theme.appearance);
            let hover_neutral = fluent.subtle_fill_secondary;
            div()
                .flex()
                .flex_row_dir(ctx.direction)
                .items_center()
                .child(
                    div()
                        .w(px(46.))
                        .h(px(32.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(11.))
                        .text_color(fluent.text_primary)
                        .hover(move |s| s.bg(hover_neutral))
                        .child("─"),
                )
                .child(
                    div()
                        .w(px(46.))
                        .h(px(32.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(11.))
                        .text_color(fluent.text_primary)
                        .hover(move |s| s.bg(hover_neutral))
                        .child("□"),
                )
                .child(
                    div()
                        .w(px(46.))
                        .h(px(32.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(11.))
                        .text_color(fluent.text_primary)
                        .hover(|s| s.bg(rgb(0xC42B1C)).text_color(gpui::white()))
                        .child("✕"),
                )
                .into_any_element()
        }
        VisualPlatform::Linux => {
            let round = !matches!(ctx.linux_desktop, LinuxDesktop::Breeze);
            let hover_bg = theme.control_hover_bg();
            let make_btn = |glyph: &'static str| {
                div()
                    .size(px(24.))
                    .when(round, |el| el.rounded_full().bg(theme.track_bg()))
                    .when(!round, |el| el.rounded(px(4.)))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(10.))
                    .text_color(theme.text())
                    .hover(move |s| s.bg(hover_bg))
                    .child(glyph)
            };
            div()
                .flex()
                .flex_row_dir(ctx.direction)
                .items_center()
                .gap(px(6.))
                .px(px(10.))
                .child(make_btn("─"))
                .child(make_btn("□"))
                .child(make_btn("✕"))
                .into_any_element()
        }
    };

    let title_el = div()
        .px(px(12.))
        .text_size(px(12.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.text())
        .child(title);

    let bar = div()
        .w_full()
        .h(px(36.))
        .rounded(px(8.))
        .overflow_hidden()
        .bg(theme.card_bg())
        .border_1()
        .border_color(theme.border())
        .flex()
        .flex_row()
        .items_center()
        .justify_between();

    match side {
        CaptionSide::Leading => bar
            .child(controls)
            .child(title_el)
            .child(div().w(px(60.)))
            .into_any_element(),
        CaptionSide::Trailing => bar.child(title_el).child(controls).into_any_element(),
    }
}

pub fn focus_ring_preview(label: &'static str, ctx: &WidgetContext) -> AnyElement {
    let theme = ctx.theme;
    match ctx.platform {
        VisualPlatform::MacOs => div()
            .p(px(3.))
            .rounded(if ctx.solarium_glass { px(999.) } else { px(9.) })
            .bg(theme.accent.focus_ring)
            .child(
                div()
                    .px(px(14.))
                    .h(px(28.))
                    .rounded(if ctx.solarium_glass { px(999.) } else { px(6.) })
                    .bg(theme.control_bg())
                    .flex()
                    .items_center()
                    .text_size(px(12.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme.text())
                    .child(label),
            )
            .into_any_element(),
        VisualPlatform::Windows => {
            let fluent = Fluent2Tokens::for_appearance(theme.appearance);
            let outer_ring = match theme.appearance {
                Appearance::Light => rgb(0x18181B),
                Appearance::Dark => rgb(0xFFFFFF),
            };
            let inner_ring = match theme.appearance {
                Appearance::Light => rgb(0xFFFFFF),
                Appearance::Dark => rgb(0x18181B),
            };
            div()
                .p(px(2.))
                .rounded(px(10.))
                .bg(outer_ring)
                .child(
                    div().p(px(1.)).rounded(px(9.)).bg(inner_ring).child(
                        div()
                            .px(px(14.))
                            .h(px(30.))
                            .rounded(px(8.))
                            .bg(fluent.control_fill_default)
                            .flex()
                            .items_center()
                            .text_size(px(12.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(fluent.text_primary)
                            .child(label),
                    ),
                )
                .into_any_element()
        }
        VisualPlatform::Linux => div()
            .p(px(2.))
            .rounded(px(10.))
            .border_2()
            .border_color(theme.accent.fill)
            .child(
                div()
                    .px(px(14.))
                    .h(px(28.))
                    .rounded(px(8.))
                    .bg(theme.control_bg())
                    .flex()
                    .items_center()
                    .text_size(px(12.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme.text())
                    .child(label),
            )
            .into_any_element(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::size;

    #[test]
    fn slider_value_respects_ltr_and_rtl() {
        let bounds = Bounds::new(point(px(100.), px(0.)), size(px(200.), px(26.)));
        assert!((slider_value_from_x(px(150.), bounds, false) - 0.25).abs() < 1e-5);
        assert!((slider_value_from_x(px(150.), bounds, true) - 0.75).abs() < 1e-5);
        assert_eq!(slider_value_from_x(px(0.), bounds, false), 0.0);
        assert_eq!(slider_value_from_x(px(500.), bounds, false), 1.0);
    }

    #[test]
    fn fluent2_tokens_match_light_and_dark_specs() {
        let light = Fluent2Tokens::for_appearance(Appearance::Light);
        let dark = Fluent2Tokens::for_appearance(Appearance::Dark);
        assert!(!light.dark);
        assert!(dark.dark);
        assert_eq!(light.control_fill_default, rgba(0xFFFFFFB3).into());
        assert_eq!(dark.control_fill_default, rgba(0xFFFFFF0F).into());
        assert_eq!(light.card_bg_default, rgba(0xFFFFFFB3).into());
        assert_eq!(dark.card_bg_default, rgba(0xFFFFFF0D).into());
    }
}
