use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Instant;

use gpui::{
    AnyElement, App, Bounds, BoxShadow, DispatchPhase, ElementId, FontWeight, Hsla,
    InteractiveElement, IntoElement, MouseButton, MouseMoveEvent, MouseUpEvent, ParentElement,
    Pixels, RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window, canvas, div,
    point, prelude::FluentBuilder, px, rgb, rgba,
};

use crate::slider::Slider;
use crate::solarium_segmented::{SegmentSizing, SolariumSegmentItem, SolariumSegmentedControl};
use crate::theme::{Appearance, Theme, blend_hsla};
use crate::toggle::{Toggle, ToggleSize};
use crate::visual_platform::{
    CaptionSide, LayoutDirection, LinuxDesktop, RtlStyled, VisualPlatform,
};

#[inline]
pub fn continuous<T: Styled>(el: T) -> T {
    #[cfg(feature = "gpui-continuous-corners")]
    {
        el.corner_curve(gpui::CornerCurve::Continuous)
    }
    #[cfg(not(feature = "gpui-continuous-corners"))]
    {
        el
    }
}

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

#[derive(Debug, Clone, Copy)]
pub struct CosmicTokens {
    pub base: Hsla,
    pub primary_container: Hsla,
    pub control: Hsla,
    pub hover: Hsla,
    pub active: Hsla,
    pub divider: Hsla,
    pub toggle_off_track: Hsla,
    pub slider_rail: Hsla,
    pub text: Hsla,
    pub text_muted: Hsla,
    pub dark: bool,
}

impl CosmicTokens {
    pub fn for_appearance(appearance: Appearance) -> Self {
        match appearance {
            Appearance::Light => Self {
                base: rgb(0xF5F5F5).into(),
                primary_container: rgb(0xFFFFFF).into(),
                control: rgb(0xE8E8E8).into(),
                hover: rgb(0xDCDCDC).into(),
                active: rgb(0xD0D0D0).into(),
                divider: rgba(0x0000001F).into(),
                toggle_off_track: rgb(0xB0B0B0).into(),
                slider_rail: rgb(0xD0D0D0).into(),
                text: rgb(0x1B1B1B).into(),
                text_muted: rgb(0x5C5C5C).into(),
                dark: false,
            },
            Appearance::Dark => Self {
                base: rgb(0x1B1B1B).into(),
                primary_container: rgb(0x242424).into(),
                control: rgb(0x2E2E2E).into(),
                hover: rgb(0x3B3B3B).into(),
                active: rgb(0x474747).into(),
                divider: rgba(0xFFFFFF1F).into(),
                toggle_off_track: rgb(0x5C5C5C).into(),
                slider_rail: rgb(0x474747).into(),
                text: rgb(0xF4F4F5).into(),
                text_muted: rgb(0xB8B8B8).into(),
                dark: true,
            },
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

fn top_inset_highlight(color: Hsla) -> BoxShadow {
    BoxShadow {
        color,
        offset: point(px(0.), px(1.)),
        blur_radius: px(0.),
        spread_radius: px(0.),
        inset: true,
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

fn with_alpha(color: Hsla, alpha: f32) -> Hsla {
    Hsla {
        a: alpha.clamp(0.0, 1.0),
        ..color
    }
}

fn exp_smooth(current: f32, target: f32, dt_secs: f32, speed: f32, eps: f32) -> (f32, bool) {
    if (current - target).abs() <= eps {
        return (target, false);
    }
    let alpha = 1.0 - (-speed * dt_secs.clamp(0.0, 0.05)).exp();
    let next = current + (target - current) * alpha;
    if (next - target).abs() <= eps {
        (target, false)
    } else {
        (next, true)
    }
}

pub fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    variant: ButtonVariant,
    ctx: &WidgetContext,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    render_button(
        id.into(),
        label.into(),
        variant,
        ctx,
        false,
        Some(Rc::new(on_click)),
    )
}

pub fn button_disabled(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    variant: ButtonVariant,
    ctx: &WidgetContext,
) -> AnyElement {
    render_button(id.into(), label.into(), variant, ctx, true, None)
}

type ClickCallback = Rc<dyn Fn(&mut Window, &mut App) + 'static>;

fn render_button(
    id: ElementId,
    label: SharedString,
    variant: ButtonVariant,
    ctx: &WidgetContext,
    disabled: bool,
    on_click: Option<ClickCallback>,
) -> AnyElement {
    let theme = ctx.theme;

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
            .when(disabled, |el| el.opacity(0.45))
            .when(!disabled, |el| {
                el.cursor_pointer()
                    .hover(move |s| s.bg(hover_bg))
                    .active(move |s| s.bg(active_bg))
                    .when_some(on_click, |el, cb| {
                        el.on_click(move |_, window, cx| cb(window, cx))
                    })
            })
            .child(label)
            .into_any_element();
    }

    if ctx.platform.is_linux() {
        let cosmic = CosmicTokens::for_appearance(theme.appearance);
        let (radius, pad_x, bg, hover_bg, active_bg, fg, border) = match variant {
            ButtonVariant::Primary => (
                px(999.),
                px(16.),
                theme.accent.fill,
                theme.accent.fill_lit,
                darken(theme.accent.fill, 0.06),
                gpui::white(),
                gpui::transparent_black(),
            ),
            ButtonVariant::Secondary => (
                px(999.),
                px(16.),
                cosmic.control,
                cosmic.hover,
                cosmic.active,
                cosmic.text,
                cosmic.divider,
            ),
            ButtonVariant::Subtle => (
                px(8.),
                px(12.),
                gpui::transparent_black(),
                cosmic.hover,
                cosmic.active,
                cosmic.text,
                gpui::transparent_black(),
            ),
            ButtonVariant::Destructive => (
                px(999.),
                px(16.),
                theme.destructive(),
                lighten(theme.destructive(), 0.05),
                darken(theme.destructive(), 0.06),
                gpui::white(),
                gpui::transparent_black(),
            ),
        };

        return div()
            .id(id)
            .h(px(32.))
            .px(pad_x)
            .rounded(radius)
            .border_1()
            .border_color(border)
            .bg(bg)
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(13.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(fg)
            .when(disabled, |el| el.opacity(0.45))
            .when(!disabled, |el| {
                el.cursor_pointer()
                    .hover(move |s| s.bg(hover_bg))
                    .active(move |s| s.bg(active_bg))
                    .when_some(on_click, |el, cb| {
                        el.on_click(move |_, window, cx| cb(window, cx))
                    })
            })
            .child(label)
            .into_any_element();
    }

    let (radius, height, pad_x) = if ctx.solarium_glass {
        (px(999.), px(30.), px(14.))
    } else {
        (px(6.), px(26.), px(12.))
    };

    let (bg, hover_bg, active_bg, fg, border, shadows) = if ctx.solarium_glass {
        let (bg, hover_bg, active_bg, fg, border) = match variant {
            ButtonVariant::Primary => (
                theme.accent.fill,
                theme.accent.fill_lit,
                darken(theme.accent.fill, 0.06),
                gpui::white(),
                theme.accent.fill,
            ),
            ButtonVariant::Secondary => (
                theme.control_bg(),
                theme.control_hover_bg(),
                darken(theme.control_bg(), 0.04),
                theme.text(),
                match theme.appearance {
                    Appearance::Light => rgba(0xFFFFFFCC).into(),
                    Appearance::Dark => rgba(0xFFFFFF30).into(),
                },
            ),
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
        let shadows = if variant != ButtonVariant::Subtle {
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
        (bg, hover_bg, active_bg, fg, border, shadows)
    } else {
        let drop = drop_shadow(
            match theme.appearance {
                Appearance::Light => rgba(0x0000001F).into(),
                Appearance::Dark => rgba(0x00000061).into(),
            },
            1.,
            1.,
        );
        match variant {
            ButtonVariant::Primary => (
                theme.accent.fill,
                darken(theme.accent.fill, 0.03),
                darken(theme.accent.fill, 0.08),
                gpui::white(),
                darken(theme.accent.fill, 0.08),
                vec![
                    top_inset_highlight(match theme.appearance {
                        Appearance::Light => rgba(0xFFFFFF47).into(),
                        Appearance::Dark => rgba(0xFFFFFF29).into(),
                    }),
                    drop,
                ],
            ),
            ButtonVariant::Secondary => (
                match theme.appearance {
                    Appearance::Light => rgba(0xFFFFFFFA).into(),
                    Appearance::Dark => rgba(0xFFFFFF18).into(),
                },
                match theme.appearance {
                    Appearance::Light => rgb(0xF4F4F6).into(),
                    Appearance::Dark => rgba(0xFFFFFF22).into(),
                },
                match theme.appearance {
                    Appearance::Light => rgb(0xE8E8ED).into(),
                    Appearance::Dark => rgba(0xFFFFFF2E).into(),
                },
                theme.text(),
                match theme.appearance {
                    Appearance::Light => rgba(0x0000001F).into(),
                    Appearance::Dark => rgba(0xFFFFFF1C).into(),
                },
                vec![
                    top_inset_highlight(match theme.appearance {
                        Appearance::Light => rgba(0xFFFFFFA6).into(),
                        Appearance::Dark => rgba(0xFFFFFF1A).into(),
                    }),
                    drop,
                ],
            ),
            ButtonVariant::Subtle => (
                gpui::transparent_black(),
                theme.control_hover_bg(),
                theme.track_bg(),
                theme.text(),
                gpui::transparent_black(),
                Vec::new(),
            ),
            ButtonVariant::Destructive => (
                theme.destructive(),
                darken(theme.destructive(), 0.03),
                darken(theme.destructive(), 0.08),
                gpui::white(),
                darken(theme.destructive(), 0.08),
                vec![
                    top_inset_highlight(match theme.appearance {
                        Appearance::Light => rgba(0xFFFFFF47).into(),
                        Appearance::Dark => rgba(0xFFFFFF29).into(),
                    }),
                    drop,
                ],
            ),
        }
    };

    continuous(
        div()
            .id(id)
            .h(height)
            .px(pad_x)
            .rounded(radius)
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
            .when(disabled, |el| el.opacity(0.45))
            .when(!disabled, |el| {
                el.cursor_pointer()
                    .hover(move |s| s.bg(hover_bg))
                    .active(move |s| s.bg(active_bg))
                    .when_some(on_click, |el, cb| {
                        el.on_click(move |_, window, cx| cb(window, cx))
                    })
            })
            .child(label),
    )
    .into_any_element()
}

struct WinUiToggleState {
    hovered: bool,
    pressed: bool,
    dragging: bool,
    drag_start_x: f32,
    drag_start_t: f32,
    drag_t: f32,
    visual_t: f32,
    knob_w: f32,
    knob_h: f32,
    initialized: bool,
    last_tick: Instant,
}

impl Default for WinUiToggleState {
    fn default() -> Self {
        Self {
            hovered: false,
            pressed: false,
            dragging: false,
            drag_start_x: 0.0,
            drag_start_t: 0.0,
            drag_t: 0.0,
            visual_t: 0.0,
            knob_w: 12.0,
            knob_h: 12.0,
            initialized: false,
            last_tick: Instant::now(),
        }
    }
}

type ToggleHandler = Rc<dyn Fn(bool, &mut Window, &mut App) + 'static>;
type SliderChangeHandler = Rc<dyn Fn(f32, &mut Window, &mut App) + 'static>;
type SegmentSelectHandler = Rc<dyn Fn(usize, &mut Window, &mut App) + 'static>;

#[derive(IntoElement)]
struct WinUiToggle {
    id: ElementId,
    checked: bool,
    disabled: bool,
    theme: Theme,
    direction: LayoutDirection,
    on_toggle: ToggleHandler,
}

impl RenderOnce for WinUiToggle {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let fluent = Fluent2Tokens::for_appearance(self.theme.appearance);
        let state = window.use_keyed_state(self.id.clone(), cx, |_, _| WinUiToggleState::default());
        let is_rtl = self.direction.is_rtl();
        let checked = self.checked;
        let disabled = self.disabled;
        let now = Instant::now();

        let (hovered, pressed, dragging, visual_t, knob_w, knob_h, needs_frame) =
            state.update(cx, |s, _| {
                if !s.initialized {
                    s.visual_t = if checked { 1.0 } else { 0.0 };
                    s.drag_t = s.visual_t;
                    s.knob_w = 12.0;
                    s.knob_h = 12.0;
                    s.initialized = true;
                    s.last_tick = now;
                }
                let dt = now.saturating_duration_since(s.last_tick).as_secs_f32();
                s.last_tick = now;

                let target_t = if s.dragging {
                    s.drag_t
                } else if checked {
                    1.0
                } else {
                    0.0
                };
                let (target_w, target_h) = if !disabled && (s.pressed || s.dragging) {
                    (17.0, 14.0)
                } else if !disabled && s.hovered {
                    (14.0, 14.0)
                } else {
                    (12.0, 12.0)
                };

                let (next_t, anim_t) = if s.dragging {
                    (s.drag_t, false)
                } else {
                    exp_smooth(s.visual_t, target_t, dt, 22.0, 0.002)
                };
                let (next_w, anim_w) = exp_smooth(s.knob_w, target_w, dt, 26.0, 0.02);
                let (next_h, anim_h) = exp_smooth(s.knob_h, target_h, dt, 26.0, 0.02);
                s.visual_t = next_t;
                s.knob_w = next_w;
                s.knob_h = next_h;

                (
                    s.hovered,
                    s.pressed,
                    s.dragging,
                    s.visual_t,
                    s.knob_w,
                    s.knob_h,
                    anim_t || anim_w || anim_h,
                )
            });

        if needs_frame {
            window.request_animation_frame();
        }

        let owner_view = window.current_view();
        let on_bg = if pressed || dragging {
            darken(self.theme.accent.fill, 0.05)
        } else if hovered {
            self.theme.accent.fill_lit
        } else {
            self.theme.accent.fill
        };
        let off_bg = if pressed || dragging {
            fluent.control_fill_tertiary
        } else if hovered {
            fluent.control_fill_secondary
        } else {
            gpui::transparent_black()
        };
        let track_bg = blend_hsla(off_bg, on_bg, visual_t);
        let track_border = blend_hsla(fluent.control_strong_stroke_default, on_bg, visual_t);
        let knob_bg = blend_hsla(fluent.text_secondary, gpui::white(), visual_t);

        let pos_ratio = if is_rtl { 1.0 - visual_t } else { visual_t };
        let knob_left = 3.0 + (32.0 - knob_w).max(0.0) * pos_ratio;
        let knob_top = (18.0 - knob_h) * 0.5;

        let hover_state = state.clone();
        let down_state = state.clone();
        let paint_state = state;
        let on_toggle = self.on_toggle;

        div()
            .id(self.id)
            .relative()
            .w(px(40.))
            .h(px(20.))
            .rounded_full()
            .bg(track_bg)
            .border_1()
            .border_color(track_border)
            .when(disabled, |el| el.opacity(0.45))
            .when(!disabled, |el| {
                el.cursor_pointer()
                    .on_hover(move |is_hovered, _, cx| {
                        hover_state.update(cx, |s, cx| {
                            s.hovered = *is_hovered;
                            s.last_tick = Instant::now();
                            cx.notify();
                        });
                        cx.notify(owner_view);
                    })
                    .on_mouse_down(MouseButton::Left, move |event, _, cx| {
                        let start_x = f32::from(event.position.x);
                        down_state.update(cx, |s, cx| {
                            s.pressed = true;
                            s.dragging = false;
                            s.drag_start_x = start_x;
                            s.drag_start_t = if checked { 1.0 } else { 0.0 };
                            s.drag_t = s.drag_start_t;
                            s.last_tick = Instant::now();
                            cx.notify();
                        });
                        cx.notify(owner_view);
                    })
            })
            .child(
                canvas(
                    |bounds, _, _| bounds,
                    move |bounds, _, window, _cx| {
                        if !disabled && pressed {
                            let move_state = paint_state.clone();
                            let move_toggle = on_toggle.clone();
                            window.on_mouse_event(
                                move |event: &MouseMoveEvent, phase, window, cx| {
                                    if phase != DispatchPhase::Capture
                                        || !move_state.read(cx).pressed
                                    {
                                        return;
                                    }
                                    if event.pressed_button == Some(MouseButton::Left) {
                                        let dx = f32::from(event.position.x)
                                            - move_state.read(cx).drag_start_x;
                                        let travel =
                                            (f32::from(bounds.size.width) - 8.0 - 17.0).max(1.0);
                                        move_state.update(cx, |s, cx| {
                                            if !s.dragging && dx.abs() > 3.0 {
                                                s.dragging = true;
                                            }
                                            if s.dragging {
                                                let signed_dx = if is_rtl { -dx } else { dx };
                                                s.drag_t = (s.drag_start_t + signed_dx / travel)
                                                    .clamp(0.0, 1.0);
                                            }
                                            s.last_tick = Instant::now();
                                            cx.notify();
                                        });
                                        cx.notify(owner_view);
                                    } else {
                                        let next = move_state.update(cx, |s, cx| {
                                            let was_dragging = s.dragging;
                                            let target = if was_dragging {
                                                s.drag_t >= 0.5
                                            } else {
                                                !checked
                                            };
                                            s.pressed = false;
                                            s.dragging = false;
                                            s.last_tick = Instant::now();
                                            cx.notify();
                                            (was_dragging, target)
                                        });
                                        if !next.0 || next.1 != checked {
                                            move_toggle(next.1, window, cx);
                                        }
                                        cx.notify(owner_view);
                                    }
                                },
                            );

                            let up_state = paint_state.clone();
                            let up_toggle = on_toggle.clone();
                            window.on_mouse_event(
                                move |event: &MouseUpEvent, phase, window, cx| {
                                    if phase != DispatchPhase::Capture
                                        || event.button != MouseButton::Left
                                        || !up_state.read(cx).pressed
                                    {
                                        return;
                                    }
                                    let (was_dragging, target) = up_state.update(cx, |s, cx| {
                                        let was_dragging = s.dragging;
                                        let target = if was_dragging {
                                            s.drag_t >= 0.5
                                        } else {
                                            !checked
                                        };
                                        s.pressed = false;
                                        s.dragging = false;
                                        s.last_tick = Instant::now();
                                        cx.notify();
                                        (was_dragging, target)
                                    });
                                    if !was_dragging || target != checked {
                                        up_toggle(target, window, cx);
                                    }
                                    cx.notify(owner_view);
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
                    .absolute()
                    .left(px(knob_left))
                    .top(px(knob_top))
                    .w(px(knob_w))
                    .h(px(knob_h))
                    .rounded_full()
                    .bg(knob_bg),
            )
    }
}

struct CosmicToggleState {
    hovered: bool,
    pressed: bool,
    dragging: bool,
    drag_start_x: f32,
    drag_start_t: f32,
    drag_t: f32,
    visual_t: f32,
    initialized: bool,
    last_tick: Instant,
}

impl Default for CosmicToggleState {
    fn default() -> Self {
        Self {
            hovered: false,
            pressed: false,
            dragging: false,
            drag_start_x: 0.0,
            drag_start_t: 0.0,
            drag_t: 0.0,
            visual_t: 0.0,
            initialized: false,
            last_tick: Instant::now(),
        }
    }
}

#[derive(IntoElement)]
struct CosmicToggle {
    id: ElementId,
    checked: bool,
    disabled: bool,
    theme: Theme,
    direction: LayoutDirection,
    on_toggle: ToggleHandler,
}

impl RenderOnce for CosmicToggle {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let cosmic = CosmicTokens::for_appearance(self.theme.appearance);
        let state =
            window.use_keyed_state(self.id.clone(), cx, |_, _| CosmicToggleState::default());
        let is_rtl = self.direction.is_rtl();
        let checked = self.checked;
        let disabled = self.disabled;
        let now = Instant::now();

        let (hovered, pressed, dragging, visual_t, needs_frame) = state.update(cx, |s, _| {
            if !s.initialized {
                s.visual_t = if checked { 1.0 } else { 0.0 };
                s.drag_t = s.visual_t;
                s.initialized = true;
                s.last_tick = now;
            }
            let dt = now.saturating_duration_since(s.last_tick).as_secs_f32();
            s.last_tick = now;

            let target_t = if s.dragging {
                s.drag_t
            } else if checked {
                1.0
            } else {
                0.0
            };
            let (next_t, anim_t) = if s.dragging {
                (s.drag_t, false)
            } else {
                exp_smooth(s.visual_t, target_t, dt, 22.0, 0.002)
            };
            s.visual_t = next_t;
            (s.hovered, s.pressed, s.dragging, s.visual_t, anim_t)
        });

        if needs_frame {
            window.request_animation_frame();
        }

        let owner_view = window.current_view();
        let off_track = if pressed || dragging {
            darken(cosmic.toggle_off_track, 0.04)
        } else if hovered {
            lighten(cosmic.toggle_off_track, 0.05)
        } else {
            cosmic.toggle_off_track
        };
        let on_track = if pressed || dragging {
            darken(self.theme.accent.fill, 0.05)
        } else if hovered {
            self.theme.accent.fill_lit
        } else {
            self.theme.accent.fill
        };
        let track_bg = blend_hsla(off_track, on_track, visual_t);

        let pos_ratio = if is_rtl { 1.0 - visual_t } else { visual_t };
        let thumb_left = 2.0 + 24.0 * pos_ratio;

        let hover_state = state.clone();
        let down_state = state.clone();
        let paint_state = state;
        let on_toggle = self.on_toggle;

        div()
            .id(self.id)
            .relative()
            .w(px(48.))
            .h(px(24.))
            .rounded_full()
            .bg(track_bg)
            .when(disabled, |el| el.opacity(0.45))
            .when(!disabled, |el| {
                el.cursor_pointer()
                    .on_hover(move |is_hovered, _, cx| {
                        hover_state.update(cx, |s, cx| {
                            s.hovered = *is_hovered;
                            cx.notify();
                        });
                        cx.notify(owner_view);
                    })
                    .on_mouse_down(MouseButton::Left, move |event, _, cx| {
                        let start_x = f32::from(event.position.x);
                        down_state.update(cx, |s, cx| {
                            s.pressed = true;
                            s.dragging = false;
                            s.drag_start_x = start_x;
                            s.drag_start_t = if checked { 1.0 } else { 0.0 };
                            s.drag_t = s.drag_start_t;
                            s.last_tick = Instant::now();
                            cx.notify();
                        });
                        cx.notify(owner_view);
                    })
            })
            .child(
                canvas(
                    |bounds, _, _| bounds,
                    move |bounds, _, window, _cx| {
                        if !disabled && pressed {
                            let move_state = paint_state.clone();
                            let move_toggle = on_toggle.clone();
                            window.on_mouse_event(
                                move |event: &MouseMoveEvent, phase, window, cx| {
                                    if phase != DispatchPhase::Capture
                                        || !move_state.read(cx).pressed
                                    {
                                        return;
                                    }
                                    if event.pressed_button == Some(MouseButton::Left) {
                                        let dx = f32::from(event.position.x)
                                            - move_state.read(cx).drag_start_x;
                                        let travel = (f32::from(bounds.size.width) - 24.0).max(1.0);
                                        move_state.update(cx, |s, cx| {
                                            if !s.dragging && dx.abs() > 3.0 {
                                                s.dragging = true;
                                            }
                                            if s.dragging {
                                                let signed_dx = if is_rtl { -dx } else { dx };
                                                s.drag_t = (s.drag_start_t + signed_dx / travel)
                                                    .clamp(0.0, 1.0);
                                            }
                                            s.last_tick = Instant::now();
                                            cx.notify();
                                        });
                                        cx.notify(owner_view);
                                    } else {
                                        let (was_dragging, target) =
                                            move_state.update(cx, |s, cx| {
                                                let was_dragging = s.dragging;
                                                let target = if was_dragging {
                                                    s.drag_t >= 0.5
                                                } else {
                                                    !checked
                                                };
                                                s.pressed = false;
                                                s.dragging = false;
                                                s.last_tick = Instant::now();
                                                cx.notify();
                                                (was_dragging, target)
                                            });
                                        if !was_dragging || target != checked {
                                            move_toggle(target, window, cx);
                                        }
                                        cx.notify(owner_view);
                                    }
                                },
                            );

                            let up_state = paint_state.clone();
                            let up_toggle = on_toggle.clone();
                            window.on_mouse_event(
                                move |event: &MouseUpEvent, phase, window, cx| {
                                    if phase != DispatchPhase::Capture
                                        || event.button != MouseButton::Left
                                        || !up_state.read(cx).pressed
                                    {
                                        return;
                                    }
                                    let (was_dragging, target) = up_state.update(cx, |s, cx| {
                                        let was_dragging = s.dragging;
                                        let target = if was_dragging {
                                            s.drag_t >= 0.5
                                        } else {
                                            !checked
                                        };
                                        s.pressed = false;
                                        s.dragging = false;
                                        s.last_tick = Instant::now();
                                        cx.notify();
                                        (was_dragging, target)
                                    });
                                    if !was_dragging || target != checked {
                                        up_toggle(target, window, cx);
                                    }
                                    cx.notify(owner_view);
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
                    .absolute()
                    .left(px(thumb_left))
                    .top(px(2.))
                    .size(px(20.))
                    .rounded_full()
                    .bg(gpui::white())
                    .shadow(vec![drop_shadow(rgba(0x00000028).into(), 1., 2.)]),
            )
    }
}

pub fn switch(
    id: impl Into<ElementId>,
    checked: bool,
    ctx: &WidgetContext,
    on_toggle: impl Fn(bool, &mut Window, &mut App) + 'static,
) -> AnyElement {
    render_switch(id.into(), checked, ctx, false, Rc::new(on_toggle))
}

pub fn switch_disabled(id: impl Into<ElementId>, checked: bool, ctx: &WidgetContext) -> AnyElement {
    render_switch(id.into(), checked, ctx, true, Rc::new(|_, _, _| {}))
}

fn render_switch(
    id: ElementId,
    checked: bool,
    ctx: &WidgetContext,
    disabled: bool,
    on_toggle: ToggleHandler,
) -> AnyElement {
    let theme = ctx.theme;

    match ctx.platform {
        VisualPlatform::MacOs => Toggle::plain(&theme, id, checked)
            .solarium(true)
            .size(ToggleSize::Solarium)
            .dark(theme.appearance.is_dark())
            .on_fill(theme.accent.fill)
            .off_fill(theme.track_bg())
            .disabled(&theme, disabled)
            .on_change(move |next, window, cx| on_toggle(*next, window, cx))
            .into_any_element(),
        VisualPlatform::Windows => WinUiToggle {
            id,
            checked,
            disabled,
            theme,
            direction: ctx.direction,
            on_toggle,
        }
        .into_any_element(),
        VisualPlatform::Linux => CosmicToggle {
            id,
            checked,
            disabled,
            theme,
            direction: ctx.direction,
            on_toggle,
        }
        .into_any_element(),
    }
}

struct DraggableSliderState {
    dragging: bool,
    hovered: bool,
    inner_size: f32,
    halo_alpha: f32,
    initialized: bool,
    last_tick: Instant,
    track_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
}

impl Default for DraggableSliderState {
    fn default() -> Self {
        Self {
            dragging: false,
            hovered: false,
            inner_size: 10.0,
            halo_alpha: 0.0,
            initialized: false,
            last_tick: Instant::now(),
            track_bounds: Rc::new(Cell::new(None)),
        }
    }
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
    disabled: bool,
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
        let disabled = self.disabled;
        let visual_ratio = if is_rtl { 1.0 - clamped } else { clamped };
        let state =
            window.use_keyed_state(self.id.clone(), cx, |_, _| DraggableSliderState::default());
        let now = Instant::now();

        let (dragging, inner_size, halo_alpha, track_bounds, needs_frame) =
            state.update(cx, |s, _| {
                if !s.initialized {
                    s.inner_size = 10.0;
                    s.halo_alpha = 0.0;
                    s.initialized = true;
                    s.last_tick = now;
                }
                let dt = now.saturating_duration_since(s.last_tick).as_secs_f32();
                s.last_tick = now;

                let target_inner = if !disabled && s.dragging {
                    8.0
                } else if !disabled && s.hovered {
                    14.0
                } else {
                    10.0
                };
                let target_halo = if !disabled && s.dragging {
                    0.26
                } else if !disabled && s.hovered {
                    0.16
                } else {
                    0.0
                };

                let (next_inner, anim_inner) =
                    exp_smooth(s.inner_size, target_inner, dt, 24.0, 0.02);
                let (next_halo, anim_halo) = exp_smooth(s.halo_alpha, target_halo, dt, 22.0, 0.002);
                s.inner_size = next_inner;
                s.halo_alpha = next_halo;

                let needs_frame = match self.kind {
                    DraggableSliderKind::Windows => anim_inner,
                    DraggableSliderKind::Linux => anim_halo,
                };
                (
                    s.dragging,
                    s.inner_size,
                    s.halo_alpha,
                    s.track_bounds.clone(),
                    needs_frame,
                )
            });

        if needs_frame {
            window.request_animation_frame();
        }

        let owner_view = window.current_view();

        let (track_h, track_bg, thumb_half, thumb): (Pixels, Hsla, Pixels, AnyElement) =
            match self.kind {
                DraggableSliderKind::Windows => {
                    let fluent = Fluent2Tokens::for_appearance(theme.appearance);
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
                        .child(
                            div()
                                .size(px(inner_size))
                                .rounded_full()
                                .bg(theme.accent.fill),
                        )
                        .into_any_element();
                    (px(4.), fluent.control_strong_stroke_default, px(10.), thumb)
                }
                DraggableSliderKind::Linux => {
                    let cosmic = CosmicTokens::for_appearance(theme.appearance);
                    let thumb = div()
                        .size(px(28.))
                        .rounded_full()
                        .bg(with_alpha(theme.accent.fill, halo_alpha))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            div()
                                .size(px(20.))
                                .rounded_full()
                                .bg(theme.accent.fill)
                                .shadow(vec![drop_shadow(rgba(0x00000028).into(), 1., 2.)]),
                        )
                        .into_any_element();
                    (px(4.), cosmic.slider_rail, px(14.), thumb)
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
            .h(px(28.))
            .flex()
            .items_center()
            .when(disabled, |el| el.opacity(0.45))
            .when(!disabled, |el| {
                el.cursor_pointer()
                    .on_hover(move |is_hovered, _, cx| {
                        hover_state.update(cx, |s, cx| {
                            s.hovered = *is_hovered;
                            s.last_tick = Instant::now();
                            cx.notify();
                        });
                        cx.notify(owner_view);
                    })
                    .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                        down_state.update(cx, |s, cx| {
                            s.dragging = true;
                            s.last_tick = Instant::now();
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
                                s.last_tick = Instant::now();
                                cx.notify();
                            });
                            cx.notify(owner_view);
                        }
                    })
                    .on_mouse_up_out(MouseButton::Left, move |_, _, cx| {
                        if up_out_state.read(cx).dragging {
                            up_out_state.update(cx, |s, cx| {
                                s.dragging = false;
                                s.last_tick = Instant::now();
                                cx.notify();
                            });
                            cx.notify(owner_view);
                        }
                    })
            })
            .child(
                canvas(
                    move |bounds, _, _| {
                        capture_bounds.set(Some(bounds));
                        bounds
                    },
                    move |bounds, _, window, _cx| {
                        if !disabled && dragging {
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
                                            s.last_tick = Instant::now();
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
                                            s.last_tick = Instant::now();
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
                    .ml(-thumb_half)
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
    render_slider(id.into(), value, ctx, false, Rc::new(on_change))
}

pub fn slider_disabled(id: impl Into<ElementId>, value: f32, ctx: &WidgetContext) -> AnyElement {
    render_slider(id.into(), value, ctx, true, Rc::new(|_, _, _| {}))
}

fn render_slider(
    id: ElementId,
    value: f32,
    ctx: &WidgetContext,
    disabled: bool,
    on_change: SliderChangeHandler,
) -> AnyElement {
    let theme = ctx.theme;

    match ctx.platform {
        VisualPlatform::MacOs => {
            let s = Slider::simple(id, value)
                .flex()
                .row_height(px(26.))
                .track(px(5.), theme.track_bg())
                .fill(theme.accent.fill)
                .dark(theme.appearance.is_dark())
                .solarium(true)
                .pill_thumb(px(24.), px(19.), gpui::white(), None)
                .thumb_shadow();
            if disabled {
                div().w_full().opacity(0.45).child(s).into_any_element()
            } else {
                s.on_change(move |next, window, cx| on_change(*next, window, cx))
                    .into_any_element()
            }
        }
        VisualPlatform::Windows => DraggableSlider {
            id,
            value,
            disabled,
            theme,
            direction: ctx.direction,
            kind: DraggableSliderKind::Windows,
            on_change,
        }
        .into_any_element(),
        VisualPlatform::Linux => DraggableSlider {
            id,
            value,
            disabled,
            theme,
            direction: ctx.direction,
            kind: DraggableSliderKind::Linux,
            on_change,
        }
        .into_any_element(),
    }
}

struct AnimatedSegmentedState {
    indicator_x: f32,
    indicator_w: f32,
    initialized: bool,
    last_tick: Instant,
    container_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    segment_bounds: Rc<RefCell<Vec<Option<Bounds<Pixels>>>>>,
}

impl AnimatedSegmentedState {
    fn new(len: usize) -> Self {
        Self {
            indicator_x: 0.0,
            indicator_w: 0.0,
            initialized: false,
            last_tick: Instant::now(),
            container_bounds: Rc::new(Cell::new(None)),
            segment_bounds: Rc::new(RefCell::new(vec![None; len])),
        }
    }
}

#[derive(IntoElement)]
struct WinUiSegmented {
    id_prefix: &'static str,
    options: Vec<&'static str>,
    selected: usize,
    theme: Theme,
    direction: LayoutDirection,
    on_select: SegmentSelectHandler,
}

impl RenderOnce for WinUiSegmented {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let fluent = Fluent2Tokens::for_appearance(self.theme.appearance);
        let len = self.options.len();
        let state = window.use_keyed_state(
            SharedString::from(format!("winui-seg-{}", self.id_prefix)),
            cx,
            |_, _| AnimatedSegmentedState::new(len),
        );
        let now = Instant::now();
        let selected = self.selected.min(len.saturating_sub(1));

        let (container_bounds, segment_bounds, indicator_x, show_indicator, needs_frame) = state
            .update(cx, |s, _| {
                if s.segment_bounds.borrow().len() != len {
                    *s.segment_bounds.borrow_mut() = vec![None; len];
                }
                let dt = now.saturating_duration_since(s.last_tick).as_secs_f32();
                s.last_tick = now;

                let target = s.container_bounds.get().and_then(|cb| {
                    s.segment_bounds
                        .borrow()
                        .get(selected)
                        .and_then(|b| *b)
                        .map(|sb| {
                            f32::from(sb.origin.x - cb.origin.x)
                                + (f32::from(sb.size.width) - 18.0) * 0.5
                        })
                });

                let (show, needs) = if let Some(target_x) = target {
                    if !s.initialized {
                        s.indicator_x = target_x;
                        s.initialized = true;
                        (true, false)
                    } else {
                        let (next_x, anim) = exp_smooth(s.indicator_x, target_x, dt, 22.0, 0.08);
                        s.indicator_x = next_x;
                        (true, anim)
                    }
                } else {
                    (false, true)
                };

                (
                    s.container_bounds.clone(),
                    s.segment_bounds.clone(),
                    s.indicator_x,
                    show,
                    needs,
                )
            });

        if needs_frame {
            window.request_animation_frame();
        }

        let dir = self.direction;
        let on_select = self.on_select;
        let id_prefix = self.id_prefix;

        div()
            .relative()
            .flex()
            .flex_row_dir(dir)
            .gap(px(4.))
            .p(px(3.))
            .rounded(px(8.))
            .bg(fluent.control_fill_default)
            .border_1()
            .border_color(fluent.control_stroke_default)
            .child(
                canvas(
                    move |bounds, _, _| {
                        container_bounds.set(Some(bounds));
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
            .children(self.options.into_iter().enumerate().map(|(idx, label)| {
                let is_selected = idx == selected;
                let on_select = on_select.clone();
                let hover_bg = fluent.subtle_fill_secondary;
                let seg_bounds = segment_bounds.clone();
                div()
                    .id((id_prefix, idx))
                    .relative()
                    .px(px(12.))
                    .h(px(28.))
                    .rounded(px(6.))
                    .flex()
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
                    .child(
                        canvas(
                            move |bounds, _, _| {
                                if let Some(slot) = seg_bounds.borrow_mut().get_mut(idx) {
                                    *slot = Some(bounds);
                                }
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .inset_0(),
                    )
                    .child(label)
            }))
            .when(show_indicator, |el| {
                el.child(
                    div()
                        .absolute()
                        .bottom(px(3.))
                        .left(px(indicator_x))
                        .h(px(3.))
                        .w(px(18.))
                        .rounded_full()
                        .bg(self.theme.accent.fill),
                )
            })
    }
}

#[derive(IntoElement)]
struct CosmicSegmented {
    id_prefix: &'static str,
    options: Vec<&'static str>,
    selected: usize,
    theme: Theme,
    direction: LayoutDirection,
    on_select: SegmentSelectHandler,
}

impl RenderOnce for CosmicSegmented {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let cosmic = CosmicTokens::for_appearance(self.theme.appearance);
        let len = self.options.len();
        let state = window.use_keyed_state(
            SharedString::from(format!("cosmic-seg-{}", self.id_prefix)),
            cx,
            |_, _| AnimatedSegmentedState::new(len),
        );
        let now = Instant::now();
        let selected = self.selected.min(len.saturating_sub(1));

        let (container_bounds, segment_bounds, ind_x, ind_w, show_indicator, needs_frame) = state
            .update(cx, |s, _| {
                if s.segment_bounds.borrow().len() != len {
                    *s.segment_bounds.borrow_mut() = vec![None; len];
                }
                let dt = now.saturating_duration_since(s.last_tick).as_secs_f32();
                s.last_tick = now;

                let target = s.container_bounds.get().and_then(|cb| {
                    s.segment_bounds
                        .borrow()
                        .get(selected)
                        .and_then(|b| *b)
                        .map(|sb| {
                            (
                                f32::from(sb.origin.x - cb.origin.x),
                                f32::from(sb.size.width),
                            )
                        })
                });

                let (show, needs) = if let Some((target_x, target_w)) = target {
                    if !s.initialized {
                        s.indicator_x = target_x;
                        s.indicator_w = target_w;
                        s.initialized = true;
                        (true, false)
                    } else {
                        let (next_x, anim_x) = exp_smooth(s.indicator_x, target_x, dt, 22.0, 0.08);
                        let (next_w, anim_w) = exp_smooth(s.indicator_w, target_w, dt, 22.0, 0.08);
                        s.indicator_x = next_x;
                        s.indicator_w = next_w;
                        (true, anim_x || anim_w)
                    }
                } else {
                    (false, true)
                };

                (
                    s.container_bounds.clone(),
                    s.segment_bounds.clone(),
                    s.indicator_x,
                    s.indicator_w,
                    show,
                    needs,
                )
            });

        if needs_frame {
            window.request_animation_frame();
        }

        let dir = self.direction;
        let on_select = self.on_select;
        let id_prefix = self.id_prefix;

        div()
            .relative()
            .flex()
            .flex_row_dir(dir)
            .gap(px(2.))
            .p(px(3.))
            .rounded(px(16.))
            .bg(cosmic.control)
            .border_1()
            .border_color(cosmic.divider)
            .child(
                canvas(
                    move |bounds, _, _| {
                        container_bounds.set(Some(bounds));
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
            .when(show_indicator, |el| {
                el.child(
                    div()
                        .absolute()
                        .top(px(3.))
                        .bottom(px(3.))
                        .left(px(ind_x))
                        .w(px(ind_w))
                        .rounded(px(13.))
                        .bg(self.theme.accent.soft_wash),
                )
            })
            .children(self.options.into_iter().enumerate().map(|(idx, label)| {
                let is_selected = idx == selected;
                let on_select = on_select.clone();
                let hover_bg = cosmic.hover;
                let seg_bounds = segment_bounds.clone();
                div()
                    .id((id_prefix, idx))
                    .relative()
                    .px(px(14.))
                    .h(px(28.))
                    .rounded(px(13.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(12.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .cursor_pointer()
                    .text_color(if is_selected {
                        self.theme.accent.ink
                    } else {
                        cosmic.text_muted
                    })
                    .when(!is_selected, |el| el.hover(move |s| s.bg(hover_bg)))
                    .on_click(move |_, window, cx| on_select(idx, window, cx))
                    .child(
                        canvas(
                            move |bounds, _, _| {
                                if let Some(slot) = seg_bounds.borrow_mut().get_mut(idx) {
                                    *slot = Some(bounds);
                                }
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .inset_0(),
                    )
                    .child(label)
            }))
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
        VisualPlatform::Windows => WinUiSegmented {
            id_prefix,
            options: options.to_vec(),
            selected,
            theme,
            direction: dir,
            on_select: Rc::new(on_select),
        }
        .into_any_element(),
        VisualPlatform::Linux => CosmicSegmented {
            id_prefix,
            options: options.to_vec(),
            selected,
            theme,
            direction: dir,
            on_select: Rc::new(on_select),
        }
        .into_any_element(),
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
        VisualPlatform::Linux => {
            let cosmic = CosmicTokens::for_appearance(theme.appearance);
            (px(16.), cosmic.primary_container, cosmic.divider)
        }
    };

    div()
        .w_full()
        .p(px(16.))
        .rounded(radius)
        .when(ctx.platform.is_macos(), continuous)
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
            let cosmic = CosmicTokens::for_appearance(theme.appearance);
            let hover_bg = cosmic.hover;
            let text_color = cosmic.text;
            let make_btn = |glyph: &'static str| {
                div()
                    .size(px(28.))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(11.))
                    .text_color(text_color)
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover_bg))
                    .child(glyph)
            };
            div()
                .flex()
                .flex_row_dir(ctx.direction)
                .items_center()
                .gap(px(4.))
                .px(px(8.))
                .child(make_btn("─"))
                .child(make_btn("□"))
                .child(make_btn("✕"))
                .into_any_element()
        }
    };

    let (bar_radius, bar_bg, bar_border) = match ctx.platform {
        VisualPlatform::Linux => {
            let cosmic = CosmicTokens::for_appearance(theme.appearance);
            (px(12.), cosmic.primary_container, cosmic.divider)
        }
        _ => (px(8.), theme.card_bg(), theme.border()),
    };

    let title_el = div()
        .px(px(12.))
        .text_size(px(12.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.text())
        .child(title);

    let bar = div()
        .w_full()
        .h(px(38.))
        .rounded(bar_radius)
        .when(ctx.platform.is_macos(), continuous)
        .overflow_hidden()
        .bg(bar_bg)
        .border_1()
        .border_color(bar_border)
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
        VisualPlatform::MacOs => continuous(
            div()
                .p(px(3.))
                .rounded(if ctx.solarium_glass { px(999.) } else { px(9.) })
                .bg(theme.accent.focus_ring)
                .child(continuous(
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
                )),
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
        VisualPlatform::Linux => {
            let cosmic = CosmicTokens::for_appearance(theme.appearance);
            div()
                .p(px(1.))
                .rounded_full()
                .border_2()
                .border_color(theme.accent.base)
                .child(
                    div()
                        .px(px(16.))
                        .h(px(32.))
                        .rounded_full()
                        .bg(cosmic.control)
                        .border_1()
                        .border_color(cosmic.divider)
                        .flex()
                        .items_center()
                        .text_size(px(12.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(cosmic.text)
                        .child(label),
                )
                .into_any_element()
        }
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

    #[test]
    fn cosmic_tokens_match_light_and_dark_specs() {
        let light = CosmicTokens::for_appearance(Appearance::Light);
        let dark = CosmicTokens::for_appearance(Appearance::Dark);
        assert!(!light.dark);
        assert!(dark.dark);
        assert_eq!(dark.base, rgb(0x1B1B1B).into());
        assert_eq!(dark.primary_container, rgb(0x242424).into());
        assert_eq!(dark.control, rgb(0x2E2E2E).into());
        assert_eq!(light.base, rgb(0xF5F5F5).into());
        assert_eq!(light.primary_container, rgb(0xFFFFFF).into());
        assert_eq!(light.control, rgb(0xE8E8E8).into());
    }

    #[test]
    fn exp_smooth_converges_and_settles() {
        let (v, running) = exp_smooth(0.0, 1.0, 0.016, 20.0, 0.002);
        assert!(running);
        assert!(v > 0.0 && v < 1.0);
        let (settled, still_running) = exp_smooth(0.999, 1.0, 0.016, 20.0, 0.002);
        assert!(!still_running);
        assert_eq!(settled, 1.0);
    }
}
