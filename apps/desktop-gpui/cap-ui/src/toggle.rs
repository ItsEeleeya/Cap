use std::rc::Rc;
use std::time::Instant;

use gpui::{
    App, Bounds, ClickEvent, Corners, DispatchPhase, ElementId, FocusHandle, Hsla,
    InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseMoveEvent, MouseUpEvent,
    ParentElement, Pixels, RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window,
    canvas, div, fill, point, prelude::FluentBuilder, px,
};

use crate::keyboard_nav;
use crate::platform::glass_lens::{self, GlassLensParams, sync_glass_lens};
use crate::solarium_controls::{
    SwitchMotionState, SwitchReleaseOutcome, lens_id_for, solarium_default, switch_lens_bounds,
};
use crate::theme::{ControlTheme, blend_hsla};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToggleSize {
    Sm,
    Md,
    Lg,
    Mini,
    Solarium,
}

const CANONICAL_SWITCH_W: f32 = 63.0;
const CANONICAL_SWITCH_H: f32 = 28.0;
const CANONICAL_THUMB_W: f32 = 36.0;
const CANONICAL_THUMB_H: f32 = 24.0;
const CANONICAL_SWITCH_PAD: f32 = 2.0;

impl ToggleSize {
    fn solarium_height(self) -> f32 {
        match self {
            ToggleSize::Mini => 16.0,
            ToggleSize::Sm => 20.0,
            ToggleSize::Md => 24.0,
            ToggleSize::Lg | ToggleSize::Solarium => 28.0,
        }
    }

    fn solarium_metrics(self) -> (f32, f32, f32, f32, f32) {
        let scale = self.solarium_height() / CANONICAL_SWITCH_H;
        (
            CANONICAL_SWITCH_W * scale,
            CANONICAL_SWITCH_H * scale,
            CANONICAL_SWITCH_PAD * scale,
            CANONICAL_THUMB_W * scale,
            CANONICAL_THUMB_H * scale,
        )
    }

    fn classic_metrics(self) -> (f32, f32, f32, f32, f32) {
        match self {
            ToggleSize::Mini => (30.0, 16.0, 2.0, 12.0, 12.0),
            ToggleSize::Sm => (36.0, 20.0, 2.0, 16.0, 16.0),
            ToggleSize::Md => (44.0, 24.0, 2.0, 20.0, 20.0),
            ToggleSize::Lg | ToggleSize::Solarium => (52.0, 28.0, 2.0, 24.0, 24.0),
        }
    }
}

struct ToggleState {
    focus_handle: FocusHandle,
    motion: SwitchMotionState,
    suppress_next_click: bool,
    last_track_bounds: Option<Bounds<Pixels>>,
}

impl ToggleState {
    fn new(cx: &mut App) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            motion: SwitchMotionState::default(),
            suppress_next_click: false,
            last_track_bounds: None,
        }
    }
}

type ChangeHandler = Rc<dyn Fn(&bool, &mut Window, &mut App) + 'static>;
type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

#[derive(IntoElement)]
pub struct Toggle {
    id: ElementId,
    checked: bool,
    size: ToggleSize,
    custom_dims: Option<(f32, f32, f32, f32)>,
    zoom: f32,
    keep_active: bool,
    hold_rubber_band: bool,
    force_solarium: bool,
    dark: bool,
    off_fill: Hsla,
    on_fill: Hsla,
    thumb: Hsla,
    disabled: bool,
    label: Option<SharedString>,
    on_click: Option<ClickHandler>,
    on_change: Option<ChangeHandler>,
}

impl Toggle {
    pub fn plain(theme: &impl ControlTheme, id: impl Into<ElementId>, checked: bool) -> Self {
        Self {
            id: id.into(),
            checked,
            size: ToggleSize::Sm,
            custom_dims: None,
            zoom: 1.0,
            keep_active: false,
            hold_rubber_band: false,
            force_solarium: false,
            dark: theme.is_dark(),
            off_fill: theme.toggle_off_fill(),
            on_fill: theme.toggle_on_fill(),
            thumb: gpui::white(),
            disabled: false,
            label: None,
            on_click: None,
            on_change: None,
        }
    }

    pub fn settings(theme: &impl ControlTheme, id: impl Into<ElementId>, checked: bool) -> Self {
        Self {
            size: ToggleSize::Mini,
            off_fill: theme.toggle_settings_off_fill(),
            on_fill: theme.toggle_settings_on_fill(),
            ..Self::plain(theme, id, checked)
        }
    }

    pub fn glass(theme: &impl ControlTheme, id: impl Into<ElementId>, checked: bool) -> Self {
        Self {
            size: ToggleSize::Sm,
            off_fill: theme.toggle_glass_off_fill(),
            on_fill: theme.toggle_settings_on_fill(),
            ..Self::plain(theme, id, checked)
        }
    }

    pub fn size(mut self, size: ToggleSize) -> Self {
        self.size = size;
        self
    }

    pub fn custom_dimensions(
        mut self,
        track_w: f32,
        track_h: f32,
        thumb_w: f32,
        thumb_h: f32,
    ) -> Self {
        self.custom_dims = Some((track_w, track_h, thumb_w, thumb_h));
        self
    }

    pub fn zoom(mut self, zoom: f32) -> Self {
        self.zoom = zoom.clamp(0.5, 4.0);
        self
    }

    pub fn keep_active(mut self, keep_active: bool) -> Self {
        self.keep_active = keep_active;
        self
    }

    pub fn hold_rubber_band(mut self, hold_rubber_band: bool) -> Self {
        self.hold_rubber_band = hold_rubber_band;
        self
    }

    pub fn solarium(mut self, solarium: bool) -> Self {
        self.force_solarium = solarium;
        self
    }

    pub fn dark(mut self, dark: bool) -> Self {
        self.dark = dark;
        self
    }

    pub fn on_fill(mut self, color: Hsla) -> Self {
        self.on_fill = color;
        self
    }

    pub fn accent_color(self, color: Hsla) -> Self {
        self.on_fill(color)
    }

    pub fn off_fill(mut self, color: Hsla) -> Self {
        self.off_fill = color;
        self
    }

    pub fn disabled(mut self, theme: &impl ControlTheme, disabled: bool) -> Self {
        self.disabled = disabled;
        if disabled && !self.checked {
            self.off_fill = theme.toggle_disabled_off_fill();
        }
        self
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }

    pub fn on_change(mut self, handler: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Toggle {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        glass_lens::ensure_accessibility_observer(cx);
        let Toggle {
            id,
            checked,
            size,
            custom_dims,
            zoom,
            keep_active,
            hold_rubber_band,
            force_solarium,
            dark,
            off_fill,
            on_fill,
            thumb,
            disabled,
            label,
            on_click,
            on_change,
        } = self;

        let use_solarium = force_solarium || solarium_default();

        let (base_w, base_h, base_pad, base_tw, base_th) =
            if let Some((tw, th, kw, kh)) = custom_dims {
                let pad = ((th - kh) * 0.5).max(0.5);
                (tw, th, pad, kw, kh)
            } else if use_solarium {
                size.solarium_metrics()
            } else {
                size.classic_metrics()
            };
        let width = base_w * zoom;
        let height = base_h * zoom;
        let padding = base_pad * zoom;
        let thumb_w = base_tw * zoom;
        let thumb_h = base_th * zoom;
        let eff_scale = (height / CANONICAL_SWITCH_H).max(0.25);
        let travel = (width - thumb_w - padding * 2.0).max(0.0);

        let state = window.use_keyed_state(id.clone(), cx, |_, cx| ToggleState::new(cx));
        let tuning = glass_lens::tuning(cx);
        let glass_enabled = use_solarium && glass_lens::is_glass_lens_enabled(&tuning);
        let lens_id = lens_id_for(&id);
        let now = Instant::now();

        let (frame, is_pressed, focus_handle) = state.update(cx, |state, _| {
            if disabled || !use_solarium {
                state.motion.cancel(checked, &tuning, now);
            }
            let frame = state.motion.tick(
                checked,
                use_solarium && keep_active,
                use_solarium && hold_rubber_band,
                eff_scale,
                &tuning,
                now,
            );
            (frame, state.motion.pressed, state.focus_handle.clone())
        });

        let owner_view = window.current_view();
        if frame.needs_frame {
            window.request_animation_frame();
        }

        let interact_t = if use_solarium {
            if glass_enabled {
                frame.bloom
            } else if is_pressed {
                1.0
            } else {
                0.0
            }
        } else {
            0.0
        };
        let mut active_on_fill = on_fill;
        active_on_fill.l = (active_on_fill.l + 0.08 * interact_t).clamp(0.0, 0.92);
        active_on_fill.s = (active_on_fill.s + 0.06 * interact_t).clamp(0.0, 1.0);
        let track_bg = blend_hsla(off_fill, active_on_fill, frame.track_color_t);

        let bloom = if use_solarium && glass_enabled {
            frame.bloom
        } else {
            0.0
        };
        let thumb_scale = if use_solarium { frame.thumb_scale } else { 1.0 };
        let pressed_inset = padding - 0.1667 * eff_scale * bloom;
        let effective_travel = (width - thumb_w - pressed_inset * 2.0).max(0.0);
        let expand_w = thumb_h * (21.0 / 24.0) * bloom;
        let expand_h = thumb_h * (7.1667 / 24.0) * 2.0 * bloom;
        let drawn_w = (thumb_w + expand_w) * thumb_scale * frame.elastic_scale_x;
        let drawn_h = (thumb_h + expand_h) * thumb_scale * frame.elastic_scale_y;
        let rest_center_x = pressed_inset
            + effective_travel * frame.thumb_pos
            + if use_solarium {
                frame.rubber_band_px
            } else {
                0.0
            }
            + thumb_w * 0.5;
        let rest_center_y = height * 0.5;
        let thumb_left = rest_center_x - drawn_w * 0.5;
        let thumb_top = rest_center_y - drawn_h * 0.5;

        let show_on_off_labels = tuning
            .differentiate_without_color_override
            .unwrap_or_else(glass_lens::differentiate_without_color);
        let label_scale = (height / CANONICAL_SWITCH_H).max(0.4);
        let gap_center = (width - padding - thumb_w) * 0.5;
        let on_label_x = gap_center + 2.5 * label_scale;
        let off_label_x = width - (gap_center + 3.0 * label_scale);
        let label_vis = (1.0 - bloom).clamp(0.0, 1.0);
        let on_label_alpha = (frame.track_color_t * label_vis).clamp(0.0, 1.0);
        let off_label_alpha = ((1.0 - frame.track_color_t) * label_vis).clamp(0.0, 1.0);
        let on_mark_w = (2.5 * label_scale).max(2.0);
        let on_mark_h = 9.0 * label_scale;
        let off_ring_d = 8.4 * label_scale;
        let off_ring_border = (2.25 * label_scale).max(1.75);
        let off_ring_color: Hsla = if dark {
            gpui::hsla(0., 0., 1., 0.36 * off_label_alpha)
        } else {
            gpui::hsla(0., 0., 0., 0.34 * off_label_alpha)
        };

        let white_opacity = if use_solarium && glass_enabled {
            frame.white_opacity
        } else {
            1.0
        };
        let thumb_rgba = gpui::Rgba::from(thumb);
        let thumb_bg: Hsla = gpui::Rgba {
            a: thumb_rgba.a * white_opacity,
            ..thumb_rgba
        }
        .into();
        let shadow_alpha = 0.18 * (1.0 - bloom) * white_opacity;

        let prepaint_state = state.clone();
        let paint_state = state.clone();
        let paint_on_click = on_click.clone();
        let paint_on_change = on_change.clone();

        let up_root_state = state.clone();
        let up_root_on_click = on_click.clone();
        let up_root_on_change = on_change.clone();
        let up_out_state = state.clone();
        let up_out_on_click = on_click.clone();
        let up_out_on_change = on_change.clone();

        let key_on_click = on_click.clone();
        let key_on_change = on_change.clone();

        let down_state = state.clone();
        let click_state = state;

        let root = div()
            .id(id)
            .when(!disabled, |this| {
                let this = this.track_focus(&focus_handle);
                if bloom > 0.02 {
                    this
                } else {
                    keyboard_nav::ring(this)
                }
            })
            .when(keyboard_nav::active(window, cx) && !disabled, |this| {
                this.tab_index(0)
            })
            .role(gpui::Role::Switch)
            .aria_toggled(if checked {
                gpui::Toggled::True
            } else {
                gpui::Toggled::False
            })
            .when_some(label, |this, label| this.aria_label(label))
            .relative()
            .w(px(width))
            .h(px(height))
            .flex_shrink_0()
            .rounded_full();

        #[cfg(feature = "gpui-continuous-corners")]
        let root = root.corner_curve(gpui::CornerCurve::Continuous);

        root.when(disabled, |this| this.opacity(0.5))
            .bg(track_bg)
            .when(show_on_off_labels && on_label_alpha > 0.01, |this| {
                this.child(
                    div()
                        .absolute()
                        .left(px(on_label_x - on_mark_w * 0.5))
                        .top(px((height - on_mark_h) * 0.5))
                        .w(px(on_mark_w))
                        .h(px(on_mark_h))
                        .rounded_full()
                        .bg(gpui::hsla(0., 0., 1., 0.95 * on_label_alpha)),
                )
            })
            .when(show_on_off_labels && off_label_alpha > 0.01, |this| {
                this.child(
                    div()
                        .absolute()
                        .left(px(off_label_x - off_ring_d * 0.5))
                        .top(px((height - off_ring_d) * 0.5))
                        .w(px(off_ring_d))
                        .h(px(off_ring_d))
                        .rounded_full()
                        .border(px(off_ring_border))
                        .border_color(off_ring_color),
                )
            })
            .child(
                canvas(
                    move |bounds, _window, cx| {
                        prepaint_state.update(cx, |s, _| s.last_track_bounds = Some(bounds));
                        bounds
                    },
                    move |bounds, _prepaint, window, cx| {
                        let thumb_bounds = Bounds::new(
                            point(
                                bounds.origin.x + px(thumb_left),
                                bounds.origin.y + px(thumb_top),
                            ),
                            gpui::size(px(drawn_w), px(drawn_h)),
                        );
                        let thumb_radius = Corners::all(px(drawn_w.min(drawn_h) * 0.5));
                        if shadow_alpha > 0.005 {
                            let shadows = [gpui::BoxShadow {
                                color: gpui::hsla(0., 0., 0., shadow_alpha),
                                offset: point(px(0.), px(0.5 * zoom)),
                                blur_radius: px(1.5 * zoom),
                                spread_radius: px(0.),
                                inset: false,
                            }];
                            window.paint_drop_shadows(thumb_bounds, thumb_radius, &shadows);
                        }
                        if white_opacity > 0.005 {
                            let thumb_quad =
                                fill(thumb_bounds, thumb_bg).corner_radii(thumb_radius);
                            #[cfg(feature = "gpui-continuous-corners")]
                            let thumb_quad = thumb_quad.corner_curve(gpui::CornerCurve::Continuous);
                            window.paint_quad(thumb_quad);
                        }

                        let lens_bounds =
                            switch_lens_bounds(bounds, thumb_w, thumb_h, padding, frame);
                        sync_glass_lens(
                            window,
                            cx,
                            glass_enabled,
                            GlassLensParams {
                                lens_id,
                                bounds: lens_bounds,
                                progress: bloom,
                                displacement_progress: frame.displacement_progress,
                                lens_height_progress: frame.lens_height_progress,
                                settings: tuning.switch_lens,
                                dark,
                            },
                        );

                        if !disabled && use_solarium && is_pressed {
                            let move_state = paint_state.clone();
                            let move_on_click = paint_on_click.clone();
                            let move_on_change = paint_on_change.clone();
                            window.on_mouse_event(
                                move |event: &MouseMoveEvent, phase, window, cx| {
                                    if phase != DispatchPhase::Bubble {
                                        return;
                                    }
                                    if !move_state.read(cx).motion.pressed {
                                        return;
                                    }
                                    if event.pressed_button == Some(MouseButton::Left) {
                                        let tuning = glass_lens::tuning(cx);
                                        let track_start_x =
                                            f32::from(bounds.origin.x) + padding + thumb_w * 0.5;
                                        move_state.update(cx, |state, cx| {
                                            state.motion.drag_move(
                                                f32::from(event.position.x),
                                                track_start_x,
                                                travel,
                                                eff_scale,
                                                &tuning,
                                                Instant::now(),
                                            );
                                            cx.notify();
                                        });
                                        cx.notify(owner_view);
                                    } else {
                                        finish_switch_release(
                                            SwitchReleaseContext {
                                                state: &move_state,
                                                owner_view,
                                                checked,
                                                eff_scale,
                                                on_change: move_on_change.as_ref(),
                                                on_click: move_on_click.as_ref(),
                                            },
                                            window,
                                            cx,
                                        );
                                    }
                                },
                            );

                            let up_state = paint_state.clone();
                            let up_on_click = paint_on_click.clone();
                            let up_on_change = paint_on_change.clone();
                            window.on_mouse_event(
                                move |event: &MouseUpEvent, phase, window, cx| {
                                    if phase != DispatchPhase::Bubble
                                        || event.button != MouseButton::Left
                                    {
                                        return;
                                    }
                                    if !up_state.read(cx).motion.pressed {
                                        return;
                                    }
                                    finish_switch_release(
                                        SwitchReleaseContext {
                                            state: &up_state,
                                            owner_view,
                                            checked,
                                            eff_scale,
                                            on_change: up_on_change.as_ref(),
                                            on_click: up_on_click.as_ref(),
                                        },
                                        window,
                                        cx,
                                    );
                                },
                            );
                        }
                    },
                )
                .absolute()
                .size_full(),
            )
            .when(!disabled && use_solarium, |this| {
                this.on_mouse_down(MouseButton::Left, move |event, _window, cx| {
                    let pointer_x = f32::from(event.position.x);
                    down_state.update(cx, |state, cx| {
                        state.suppress_next_click = false;
                        let thumb_cx = state
                            .last_track_bounds
                            .map_or(pointer_x, |b| f32::from(b.origin.x) + rest_center_x);
                        state
                            .motion
                            .press(pointer_x, thumb_cx, thumb_w, Instant::now());
                        cx.notify();
                    });
                    cx.notify(owner_view);
                })
                .on_mouse_up(MouseButton::Left, move |_, window, cx| {
                    if up_root_state.read(cx).motion.pressed {
                        finish_switch_release(
                            SwitchReleaseContext {
                                state: &up_root_state,
                                owner_view,
                                checked,
                                eff_scale,
                                on_change: up_root_on_change.as_ref(),
                                on_click: up_root_on_click.as_ref(),
                            },
                            window,
                            cx,
                        );
                    }
                })
                .on_mouse_up_out(MouseButton::Left, move |_, window, cx| {
                    if up_out_state.read(cx).motion.pressed {
                        finish_switch_release(
                            SwitchReleaseContext {
                                state: &up_out_state,
                                owner_view,
                                checked,
                                eff_scale,
                                on_change: up_out_on_change.as_ref(),
                                on_click: up_out_on_click.as_ref(),
                            },
                            window,
                            cx,
                        );
                    }
                })
            })
            .when(
                !disabled && (on_click.is_some() || on_change.is_some()),
                |this| {
                    this.on_key_down(move |event: &KeyDownEvent, window, cx| {
                        let mods = event.keystroke.modifiers;
                        if mods.control || mods.alt || mods.platform || mods.function {
                            return;
                        }
                        let next = match event.keystroke.key.as_str() {
                            "space" | "enter" => Some(!checked),
                            "left" => checked.then_some(false),
                            "right" => (!checked).then_some(true),
                            _ => None,
                        };
                        let Some(next) = next else {
                            return;
                        };
                        window.prevent_default();
                        cx.stop_propagation();
                        if let Some(handler) = key_on_change.as_ref() {
                            handler(&next, window, cx);
                        } else if let Some(handler) = key_on_click.as_ref() {
                            handler(&ClickEvent::default(), window, cx);
                        }
                        cx.notify(owner_view);
                    })
                    .on_click(move |event, window, cx| {
                        if event.is_keyboard() {
                            return;
                        }
                        let suppressed = click_state.update(cx, |state, _| {
                            let was = state.suppress_next_click;
                            state.suppress_next_click = false;
                            was
                        });
                        if suppressed {
                            return;
                        }
                        if let Some(handler) = on_change.as_ref() {
                            handler(&!checked, window, cx);
                        } else if let Some(handler) = on_click.as_ref() {
                            handler(event, window, cx);
                        }
                    })
                },
            )
    }
}

struct SwitchReleaseContext<'a> {
    state: &'a gpui::Entity<ToggleState>,
    owner_view: gpui::EntityId,
    checked: bool,
    eff_scale: f32,
    on_change: Option<&'a ChangeHandler>,
    on_click: Option<&'a ClickHandler>,
}

fn finish_switch_release(ctx: SwitchReleaseContext<'_>, window: &mut Window, cx: &mut App) {
    let SwitchReleaseContext {
        state,
        owner_view,
        checked,
        eff_scale,
        on_change,
        on_click,
    } = ctx;
    let tuning = glass_lens::tuning(cx);
    let outcome = state.update(cx, |state, cx| {
        let was_dragging = state.motion.dragging;
        let outcome = state
            .motion
            .release(checked, eff_scale, &tuning, Instant::now());
        if was_dragging && outcome != SwitchReleaseOutcome::Tap {
            state.suppress_next_click = true;
        }
        cx.notify();
        outcome
    });
    cx.notify(owner_view);
    if let SwitchReleaseOutcome::Commit(next) = outcome {
        if let Some(handler) = on_change {
            handler(&next, window, cx);
        } else if let Some(handler) = on_click {
            handler(&ClickEvent::default(), window, cx);
        }
    }
}
