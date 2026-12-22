//! `Slider` -- the Kobalte `Slider` wrapper in `routes/editor/ui.tsx`, and the
//! footer's raw `<input type="range">` pills in `teleprompter.tsx`.
//!
//! Two things make a gpui slider work, and both are here rather than at each
//! call site:
//!
//! - **The track's rect comes back from prepaint.** Every slider in this app
//!   lives in a resizable pane, so its width is unknown at build time. A
//!   zero-sized [`gpui::canvas`] laid over the track writes its own painted
//!   bounds into a shared [`SliderTrack`] cell, which the pointer maths then
//!   reads.
//! - **A drag that leaves the track keeps tracking.** DOM pointer capture has
//!   no gpui equivalent, so the window paints a full-bleed transparent layer
//!   while the button is held ([`Slider::drag_layer`]) and the move handler
//!   lives there instead of on the 48px pill.

use std::{cell::Cell, rc::Rc, time::Instant};

use gpui::{
    AnyElement, App, Bounds, Corners, DispatchPhase, Edges, ElementId, FocusHandle, Hsla,
    InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ParentElement, PathBuilder, Pixels, Point, RenderOnce, SharedString,
    StatefulInteractiveElement, Styled, Window, canvas, div, fill as quad_fill, point,
    prelude::FluentBuilder, px, rgb, size,
};

use crate::keyboard_nav;
use crate::physics::{remap_accelerated_bar_edge, solarium_slider_thumb_tint};
use crate::platform::glass_lens::{self, GlassLensParams, sync_glass_lens};
use crate::solarium_controls::{
    SliderMotionState, lens_id_for, slider_body_transform, slider_body_transform_vertical,
    slider_lens_bounds, solarium_default,
};
use crate::theme::{ControlTheme, thumb_shadow};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SliderOrientation {
    #[default]
    Horizontal,
    Vertical,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TrackEdge {
    Min,
    Mid,
    Max,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum DragHapticState {
    #[default]
    None,
    Tick(i32),
    Edge(TrackEdge),
}

struct SliderState {
    focus_handle: FocusHandle,
    motion: SliderMotionState,
    drag_haptic: DragHapticState,
    internal_track: SliderTrack,
}

impl SliderState {
    fn new(cx: &mut App) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            motion: SliderMotionState::default(),
            drag_haptic: DragHapticState::None,
            internal_track: SliderTrack::default(),
        }
    }
}

fn release_slider(state: &gpui::Entity<SliderState>, owner_view: gpui::EntityId, cx: &mut App) {
    let tuning = glass_lens::tuning(cx);
    state.update(cx, |s, cx| {
        s.drag_haptic = DragHapticState::None;
        s.motion.release(&tuning);
        cx.notify();
    });
    cx.notify(owner_view);
}

/// The shared cell a slider's track writes its prepaint bounds into.
///
/// Windows own one per slider and hand out clones; the cell is `Copy`-cheap
/// and never escapes the main thread.
pub type SliderTrack = Rc<Cell<Option<Bounds<Pixels>>>>;

/// Where along its track a pointer at `x` landed, clamped to `[0, 1]`.
///
/// Returns `None` for a track that has not been laid out yet (or has collapsed
/// to zero width), which is what stops a click during the first frame from
/// snapping a value to its minimum.
pub fn fraction_from_x(x: Pixels, track: Bounds<Pixels>) -> Option<f32> {
    let width = f32::from(track.size.width);
    if width <= 0. {
        return None;
    }
    Some(((f32::from(x) - f32::from(track.origin.x)) / width).clamp(0., 1.))
}

/// `minValue + fraction * (maxValue - minValue)`.
pub fn value_from_fraction(fraction: f32, minimum: f32, maximum: f32) -> f32 {
    minimum + fraction * (maximum - minimum)
}

/// Kobalte's `step`: values are quantised from `minValue`, not from zero, then
/// clamped back into the range (rounding at the top can overshoot when the span
/// is not a whole number of steps).
///
/// The quotient is pre-quantised to six decimal places before it is rounded,
/// and the division runs in `f64`. Without that, a step of `0.1` -- which is
/// not representable in binary -- puts an exact half-step *below* the boundary:
/// `(2.75 - 1.0) / 0.1f32` is `17.4999997`, so the value that should snap up to
/// 2.8 snaps down to 2.7 instead. The settings window's own formula
/// (`(v * 10).round() / 10`) never had that problem because ×10 is exact; this
/// one has to earn it. `slider_snapping_matches_the_formulas_it_replaced`
/// checks the whole range of both sliders that used to roll their own.
pub fn snap_to_step(value: f32, minimum: f32, maximum: f32, step: f32) -> f32 {
    if step <= 0. {
        return value.clamp(minimum, maximum);
    }
    let quotient = (f64::from(value) - f64::from(minimum)) / f64::from(step);
    let quotient = (quotient * 1e6).round() / 1e6;
    ((f64::from(minimum) + quotient.round() * f64::from(step)) as f32).clamp(minimum, maximum)
}

/// The press that begins a drag. Same shape as [`crate::ui::ClickHandler`]:
/// `cx.listener(..)` builds one directly.
type DragStartHandler = Box<dyn Fn(&MouseDownEvent, &mut Window, &mut App) + 'static>;
type FractionChangeHandler = Rc<dyn Fn(&f32, &mut Window, &mut App) + 'static>;

#[derive(IntoElement)]
pub struct Slider {
    id: ElementId,
    fraction: f32,
    track_cell: Option<SliderTrack>,
    /// The row's own box -- `h-4` over a thinner track, so the thumb has room.
    row_height: Pixels,
    row_width: Option<Pixels>,
    fill_row: bool,
    track_height: Pixels,
    track_bg: Hsla,
    /// `bg-blue-9`, when the slider draws a filled portion at all. The
    /// teleprompter's pills do not.
    fill: Option<Hsla>,
    thumb: Option<ThumbStyle>,
    dark: Option<bool>,
    orientation: SliderOrientation,
    hold_lifted: bool,
    hold_rubber_band: bool,
    force_solarium: bool,
    zoom: f32,
    keyboard_step: f32,
    ticks: Option<usize>,
    leading_icon: Option<AnyElement>,
    trailing_icon: Option<AnyElement>,
    aria_label: Option<SharedString>,
    on_drag_start: Option<DragStartHandler>,
    on_change: Option<FractionChangeHandler>,
}

#[derive(Debug, Clone)]
struct ThumbStyle {
    width: Pixels,
    height: Pixels,
    explicit_pill: bool,
    fill: Hsla,
    border: Option<Hsla>,
    shadow: Vec<gpui::BoxShadow>,
    /// The thumb's `top`. Defaults to centring it over the track; the settings
    /// zoom slider sits one pixel high of centre and that is transcribed, not
    /// corrected.
    top: Pixels,
}

impl Slider {
    pub fn new(id: impl Into<ElementId>, fraction: f32, track: SliderTrack) -> Self {
        Self {
            track_cell: Some(track),
            ..Self::simple(id, fraction)
        }
    }

    pub fn simple(id: impl Into<ElementId>, fraction: f32) -> Self {
        Self {
            id: id.into(),
            fraction: fraction.clamp(0., 1.),
            track_cell: None,
            row_height: px(16.),
            row_width: None,
            fill_row: false,
            track_height: px(4.),
            track_bg: gpui::transparent_black(),
            fill: None,
            thumb: None,
            dark: None,
            orientation: SliderOrientation::Horizontal,
            hold_lifted: false,
            hold_rubber_band: false,
            force_solarium: false,
            zoom: 1.0,
            keyboard_step: 0.05,
            ticks: None,
            leading_icon: None,
            trailing_icon: None,
            aria_label: None,
            on_drag_start: None,
            on_change: None,
        }
    }

    /// The row stretches to fill its parent (`flex-1 min-w-0`) rather than
    /// taking a fixed width.
    pub fn flex(mut self) -> Self {
        self.fill_row = true;
        self
    }

    pub fn row_width(mut self, width: Pixels) -> Self {
        self.row_width = Some(width);
        self
    }

    pub fn row_height(mut self, height: Pixels) -> Self {
        self.row_height = height;
        self
    }

    /// `h-[0.3rem] bg-gray-4 rounded-full`, or whatever the surface remaps the
    /// track fill to.
    pub fn track(mut self, height: Pixels, bg: Hsla) -> Self {
        self.track_height = height;
        self.track_bg = bg;
        self
    }

    /// `absolute h-full rounded-full bg-blue-9`.
    pub fn fill(mut self, color: Hsla) -> Self {
        self.fill = Some(color);
        self
    }

    pub fn accent_color(self, color: Hsla) -> Self {
        self.fill(color)
    }

    /// `bg-gray-1 dark:bg-gray-12 border border-gray-6 rounded-full size-4`.
    pub fn thumb(mut self, size: Pixels, fill: Hsla, border: Option<Hsla>) -> Self {
        let top = px(-(f32::from(size) - f32::from(self.track_height)) / 2.);
        self.thumb = Some(ThumbStyle {
            width: size,
            height: size,
            explicit_pill: false,
            fill,
            border,
            shadow: Vec::new(),
            top,
        });
        self
    }

    pub fn editor(self, theme: &impl ControlTheme, knob: Pixels, disabled: bool) -> Self {
        let fill = if disabled {
            theme.slider_disabled_fill()
        } else {
            theme.slider_accent_fill()
        };
        let mut slider = self
            .track(px(4.), theme.slider_track_fill())
            .fill(fill)
            .thumb(knob, gpui::white(), None);
        if let Some(thumb) = slider.thumb.as_mut() {
            thumb.shadow = vec![
                gpui::BoxShadow {
                    color: gpui::hsla(0., 0., 0., 0.12),
                    offset: gpui::point(px(0.), px(0.)),
                    blur_radius: px(0.),
                    spread_radius: px(0.5),
                    inset: false,
                },
                gpui::BoxShadow {
                    color: gpui::hsla(0., 0., 0., 0.22),
                    offset: gpui::point(px(0.), px(1.)),
                    blur_radius: px(3.),
                    spread_radius: px(0.),
                    inset: false,
                },
            ];
        }
        slider
    }

    pub fn thumb_width(mut self, width: Pixels) -> Self {
        if let Some(thumb) = self.thumb.as_mut() {
            thumb.width = width;
        }
        self
    }

    pub fn pill_thumb(
        mut self,
        width: Pixels,
        height: Pixels,
        fill: Hsla,
        border: Option<Hsla>,
    ) -> Self {
        let top = px(-(f32::from(height) - f32::from(self.track_height)) / 2.);
        self.thumb = Some(ThumbStyle {
            width,
            height,
            explicit_pill: true,
            fill,
            border,
            shadow: Vec::new(),
            top,
        });
        self
    }

    pub fn dark(mut self, dark: bool) -> Self {
        self.dark = Some(dark);
        self
    }

    pub fn vertical(mut self) -> Self {
        self.orientation = SliderOrientation::Vertical;
        self
    }

    pub fn orientation(mut self, orientation: SliderOrientation) -> Self {
        self.orientation = orientation;
        self
    }

    pub fn hold_lifted(mut self, hold_lifted: bool) -> Self {
        self.hold_lifted = hold_lifted;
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

    pub fn zoom(mut self, zoom: f32) -> Self {
        self.zoom = zoom.clamp(0.5, 4.0);
        self
    }

    pub fn keyboard_step(mut self, step: f32) -> Self {
        self.keyboard_step = step.clamp(0.005, 0.5);
        self
    }

    pub fn ticks(mut self, steps: usize) -> Self {
        self.ticks = (steps > 0).then_some(steps);
        self
    }

    pub fn leading_icon(mut self, icon: impl IntoElement) -> Self {
        self.leading_icon = Some(icon.into_any_element());
        self
    }

    pub fn trailing_icon(mut self, icon: impl IntoElement) -> Self {
        self.trailing_icon = Some(icon.into_any_element());
        self
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.aria_label = Some(label.into());
        self
    }

    pub fn on_change(mut self, handler: impl Fn(&f32, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }

    /// A knob that has to read on a light track needs the lift the CSS one
    /// gets from `0 1px 3px rgba(0,0,0,.25)`.
    pub fn thumb_shadow(mut self) -> Self {
        if let Some(thumb) = self.thumb.as_mut() {
            thumb.shadow = thumb_shadow();
        }
        self
    }

    pub fn thumb_top(mut self, top: Pixels) -> Self {
        if let Some(thumb) = self.thumb.as_mut() {
            thumb.top = top;
        }
        self
    }

    pub fn on_drag_start(
        mut self,
        handler: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_drag_start = Some(Box::new(handler));
        self
    }

    /// The full-bleed layer that keeps a drag alive once the pointer leaves the
    /// track. Paint it as the last child of the window root while a drag is in
    /// flight; the `id` only has to be unique within that window.
    pub fn drag_layer(
        id: impl Into<ElementId>,
        on_move: impl Fn(&MouseMoveEvent, &mut Window, &mut App) + 'static,
        on_up: impl Fn(&MouseUpEvent, &mut Window, &mut App) + 'static,
    ) -> gpui::Stateful<gpui::Div> {
        Self::drag_layer_for(id, MouseButton::Left, on_move, on_up)
    }

    pub fn drag_layer_for(
        id: impl Into<ElementId>,
        button: MouseButton,
        on_move: impl Fn(&MouseMoveEvent, &mut Window, &mut App) + 'static,
        on_up: impl Fn(&MouseUpEvent, &mut Window, &mut App) + 'static,
    ) -> gpui::Stateful<gpui::Div> {
        // The release can land outside the window -- gpui element listeners
        // are hitbox-gated, so without the `_out` pair the drag would survive
        // its own mouse-up and keep tracking on re-entry.
        let on_up = std::rc::Rc::new(on_up);
        let on_up_out = on_up.clone();
        div()
            .id(id.into())
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .on_mouse_move(move |event, window, cx| {
                if event.pressed_button == Some(button) {
                    on_move(event, window, cx);
                }
            })
            .on_mouse_up(button, move |event, window, cx| on_up(event, window, cx))
            .on_mouse_up_out(button, move |event, window, cx| {
                on_up_out(event, window, cx)
            })
    }
}

impl RenderOnce for Slider {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        glass_lens::ensure_accessibility_observer(cx);
        let Slider {
            id,
            fraction,
            track_cell,
            row_height,
            row_width,
            fill_row,
            track_height,
            track_bg,
            fill,
            mut thumb,
            dark,
            orientation,
            hold_lifted,
            hold_rubber_band,
            force_solarium,
            zoom,
            keyboard_step,
            ticks,
            leading_icon,
            trailing_icon,
            aria_label,
            on_drag_start,
            on_change,
        } = self;

        let vertical = orientation == SliderOrientation::Vertical;
        let use_solarium = force_solarium || solarium_default();

        if use_solarium
            && let Some(t) = thumb.as_mut()
            && !t.explicit_pill
        {
            if vertical {
                t.height = px(f32::from(t.width) * 1.4);
            } else {
                t.width = px(f32::from(t.height) * 1.4);
            }
        }

        let dark = dark.unwrap_or_else(|| {
            matches!(
                window.appearance(),
                gpui::WindowAppearance::Dark | gpui::WindowAppearance::VibrantDark
            )
        });
        let interactive = on_change.is_some() || on_drag_start.is_some();

        let state = window.use_keyed_state(id.clone(), cx, |_, cx| SliderState::new(cx));
        let track_cell = track_cell.unwrap_or_else(|| state.read(cx).internal_track.clone());
        let tuning = glass_lens::tuning(cx);
        let glass_enabled = use_solarium && glass_lens::is_glass_lens_enabled(&tuning);
        let now = Instant::now();
        let (frame, is_pressed, focus_handle) = state.update(cx, |state, _| {
            if !use_solarium {
                state.motion.release(&tuning);
            }
            let frame = state.motion.tick(
                fraction,
                use_solarium && hold_lifted,
                use_solarium && hold_rubber_band,
                zoom,
                &tuning,
                now,
            );
            (frame, state.motion.pressed, state.focus_handle.clone())
        });
        let owner_view = window.current_view();
        if frame.needs_frame {
            window.request_animation_frame();
        }

        let lens_id = lens_id_for(&id);
        let lens_settings = tuning.slider_lens;
        let thumb_dims = thumb
            .as_ref()
            .map(|t| (f32::from(t.width), f32::from(t.height)));
        let white_opacity = if glass_enabled {
            frame.white_opacity
        } else {
            1.0
        };
        let eff_scale = if use_solarium { frame.scale } else { 1.0 };

        let prepaint_track = track_cell.clone();
        let move_state = state.clone();
        let move_on_change = on_change.clone();
        let release_state = state.clone();
        let up_root_state = state.clone();
        let up_out_state = state.clone();
        let key_on_change = on_change.clone();

        let press_state = state;
        let press_track = track_cell;

        let thumb_w_f = thumb_dims.map(|(w, _)| w).unwrap_or(0.0);
        let thumb_h_f = thumb_dims.map(|(_, h)| h).unwrap_or(0.0);
        let thumb_axis_f = if vertical { thumb_h_f } else { thumb_w_f };
        let thumb_bloomed = use_solarium && frame.thickness > 0.02;
        let thumb_focused = interactive
            && keyboard_nav::active(window, cx)
            && focus_handle.is_focused(window)
            && !thumb_bloomed;
        let tick_color = if dark {
            gpui::hsla(0., 0., 1., 0.28)
        } else {
            gpui::hsla(0., 0., 0., 0.24)
        };

        let (leading_drift, trailing_drift) = if use_solarium {
            if vertical {
                let base_h = press_track
                    .get()
                    .map(|b| f32::from(b.size.height))
                    .filter(|h| *h > 1.0)
                    .unwrap_or_else(|| f32::from(row_height));
                let (top_off, stretched_h, _, _) = slider_body_transform_vertical(base_h, frame);
                (top_off, top_off + stretched_h - base_h)
            } else {
                let base_w = press_track
                    .get()
                    .map(|b| f32::from(b.size.width))
                    .filter(|w| *w > 1.0)
                    .or_else(|| row_width.map(f32::from))
                    .unwrap_or(244.0);
                let (left_off, stretched_w, _, _) = slider_body_transform(base_w, frame);
                (left_off, left_off + stretched_w - base_w)
            }
        } else {
            (0.0, 0.0)
        };

        let track_container = if vertical {
            div().relative().h_full().w(track_height)
        } else {
            div().relative().w_full().h(track_height)
        };

        let slider_body = div()
            .id(id)
            .when(interactive, |this| this.track_focus(&focus_handle))
            .when(keyboard_nav::active(window, cx) && interactive, |this| {
                this.tab_index(0)
            })
            .when_some(aria_label, |this, label| this.aria_label(label))
            .flex()
            .when(vertical, |this| {
                this.flex_col()
                    .items_center()
                    .justify_center()
                    .w(row_width.unwrap_or(px(36.)))
                    .h(row_height)
                    .when(fill_row, |this| this.flex_1().min_h_0())
            })
            .when(!vertical, |this| {
                this.flex_row()
                    .items_center()
                    .h(row_height)
                    .when(fill_row, |this| this.flex_1().min_w_0())
                    .when_some(row_width, |this, width| this.w(width).flex_shrink_0())
            })
            .child(
                track_container.child(
                    canvas(
                        move |bounds, window, _cx| {
                            let prev = prepaint_track.replace(Some(bounds));
                            let size_changed = prev.is_none_or(|p| {
                                (f32::from(p.size.width) - f32::from(bounds.size.width)).abs() > 0.5
                                    || (f32::from(p.size.height) - f32::from(bounds.size.height))
                                        .abs()
                                        > 0.5
                            });
                            if size_changed {
                                window.request_animation_frame();
                            }
                            bounds
                        },
                        move |bounds, _prepaint, window, cx| {
                            paint_slider_visuals(
                                window,
                                &SliderPaintParams {
                                    bounds,
                                    fraction,
                                    vertical,
                                    use_solarium,
                                    dark,
                                    track_bg,
                                    fill,
                                    thumb: thumb.as_ref(),
                                    ticks,
                                    tick_color,
                                    thumb_focused,
                                    frame,
                                    eff_scale,
                                    white_opacity,
                                },
                            );

                            if interactive && is_pressed {
                                let move_state = move_state.clone();
                                let move_on_change = move_on_change.clone();
                                window.on_mouse_event(
                                    move |event: &MouseMoveEvent, phase, window, cx| {
                                        if phase != DispatchPhase::Capture
                                            || !move_state.read(cx).motion.pressed
                                        {
                                            return;
                                        }
                                        if event.pressed_button != Some(MouseButton::Left) {
                                            release_slider(&move_state, owner_view, cx);
                                            return;
                                        }
                                        let pointer_pos = if vertical {
                                            f32::from(event.position.y)
                                        } else {
                                            f32::from(event.position.x)
                                        };
                                        let touch_slop = glass_lens::tuning(cx).switch_touch_slop;
                                        let grab_offset = move_state.update(cx, |s, cx| {
                                            if vertical {
                                                s.motion.update_pointer_y(
                                                    pointer_pos,
                                                    bounds,
                                                    thumb_h_f,
                                                    zoom,
                                                    touch_slop,
                                                );
                                            } else {
                                                s.motion.update_pointer_x(
                                                    pointer_pos,
                                                    bounds,
                                                    thumb_w_f,
                                                    zoom,
                                                    touch_slop,
                                                );
                                            }
                                            cx.notify();
                                            s.motion.grab_offset
                                        });
                                        if let Some(handler) = move_on_change.as_ref()
                                            && let Some(next_frac) = inset_fraction_for_axis(
                                                pointer_pos - grab_offset,
                                                bounds,
                                                thumb_axis_f,
                                                vertical,
                                            )
                                        {
                                            let should_haptic = move_state.update(cx, |s, _| {
                                                let (next_haptic, crossed) = if let Some(steps) =
                                                    ticks
                                                {
                                                    let tick =
                                                        (next_frac * steps as f32).round() as i32;
                                                    let crossed = matches!(
                                                        s.drag_haptic,
                                                        DragHapticState::Tick(prev) if prev != tick
                                                    );
                                                    (DragHapticState::Tick(tick), crossed)
                                                } else {
                                                    let edge = if next_frac <= 1e-4 {
                                                        TrackEdge::Min
                                                    } else if next_frac >= 1.0 - 1e-4 {
                                                        TrackEdge::Max
                                                    } else {
                                                        TrackEdge::Mid
                                                    };
                                                    let crossed = edge != TrackEdge::Mid
                                                        && matches!(
                                                            s.drag_haptic,
                                                            DragHapticState::Edge(prev) if prev != edge
                                                        );
                                                    (DragHapticState::Edge(edge), crossed)
                                                };
                                                s.drag_haptic = next_haptic;
                                                crossed && s.motion.is_bloom_armed()
                                            });
                                            if should_haptic && glass_lens::tuning(cx).haptics {
                                                glass_lens::perform_alignment_haptic();
                                            }
                                            handler(&next_frac, window, cx);
                                        }
                                        cx.notify(owner_view);
                                    },
                                );

                                let release_state = release_state.clone();
                                window.on_mouse_event(
                                    move |event: &MouseUpEvent, phase, _window, cx| {
                                        if phase == DispatchPhase::Capture
                                            && event.button == MouseButton::Left
                                            && release_state.read(cx).motion.pressed
                                        {
                                            release_slider(&release_state, owner_view, cx);
                                        }
                                    },
                                );
                            }
                            if let Some((tw, th)) = thumb_dims {
                                let lens_bounds =
                                    slider_lens_bounds(bounds, fraction, tw, th, frame, vertical);
                                sync_glass_lens(
                                    window,
                                    cx,
                                    glass_enabled,
                                    GlassLensParams {
                                        lens_id,
                                        bounds: lens_bounds,
                                        progress: frame.thickness,
                                        displacement_progress: frame.displacement_progress,
                                        lens_height_progress: frame.lens_height_progress,
                                        settings: lens_settings,
                                        dark,
                                    },
                                );
                            }
                        },
                    )
                    .absolute()
                    .size_full(),
                ),
            )
            .when(interactive, |this| {
                this.on_key_down(move |event: &KeyDownEvent, window, cx| {
                    let Some(handler) = key_on_change.as_ref() else {
                        return;
                    };
                    let mods = event.keystroke.modifiers;
                    if mods.control || mods.alt || mods.platform || mods.function {
                        return;
                    }
                    let step = if mods.shift {
                        (keyboard_step * 0.2).max(0.005)
                    } else {
                        keyboard_step
                    };
                    let page_step = (keyboard_step * 2.0).max(0.1);
                    let next = match event.keystroke.key.as_str() {
                        "right" | "up" => Some((fraction + step).clamp(0.0, 1.0)),
                        "left" | "down" => Some((fraction - step).clamp(0.0, 1.0)),
                        "pageup" => Some((fraction + page_step).clamp(0.0, 1.0)),
                        "pagedown" => Some((fraction - page_step).clamp(0.0, 1.0)),
                        "home" => Some(0.0),
                        "end" => Some(1.0),
                        _ => None,
                    };
                    let Some(next) = next else {
                        return;
                    };
                    window.prevent_default();
                    cx.stop_propagation();
                    if (next - fraction).abs() > 1e-5 {
                        handler(&next, window, cx);
                        cx.notify(owner_view);
                    }
                })
                .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                    let bounds = press_track.get();
                    let pointer_pos = if vertical {
                        f32::from(event.position.y)
                    } else {
                        f32::from(event.position.x)
                    };
                    let thumb_center = bounds.map(|b| {
                        let axis_len = if vertical {
                            f32::from(b.size.height)
                        } else {
                            f32::from(b.size.width)
                        };
                        let half = (thumb_axis_f * 0.5).min(axis_len * 0.5);
                        let travel = (axis_len - half * 2.0).max(0.0);
                        if vertical {
                            f32::from(b.origin.y) + axis_len - half - travel * fraction
                        } else {
                            f32::from(b.origin.x) + half + travel * fraction
                        }
                    });
                    let hit_half = (thumb_axis_f * 0.65).max(12.0);
                    let hit_thumb =
                        thumb_center.is_some_and(|c| (pointer_pos - c).abs() <= hit_half);
                    let grab_offset = if hit_thumb {
                        thumb_center.map_or(0.0, |c| pointer_pos - c)
                    } else {
                        0.0
                    };
                    let initial_frac = if !hit_thumb
                        && let Some(bounds) = bounds
                    {
                        inset_fraction_for_axis(pointer_pos, bounds, thumb_axis_f, vertical)
                            .unwrap_or(fraction)
                    } else {
                        fraction
                    };
                    let touch_slop = glass_lens::tuning(cx).switch_touch_slop;
                    press_state.update(cx, |s, cx| {
                        s.motion.grab_offset = grab_offset;
                        s.drag_haptic = ticks.map_or(DragHapticState::None, |steps| {
                            DragHapticState::Tick((initial_frac * steps as f32).round() as i32)
                        });
                        s.motion.press(fraction, pointer_pos, hit_thumb);
                        if let Some(bounds) = bounds {
                            if vertical {
                                s.motion.update_pointer_y(
                                    pointer_pos,
                                    bounds,
                                    thumb_h_f,
                                    zoom,
                                    touch_slop,
                                );
                            } else {
                                s.motion.update_pointer_x(
                                    pointer_pos,
                                    bounds,
                                    thumb_w_f,
                                    zoom,
                                    touch_slop,
                                );
                            }
                        }
                        cx.notify();
                    });
                    if !hit_thumb
                        && let Some(handler) = on_change.as_ref()
                        && let Some(bounds) = bounds
                        && let Some(next_frac) =
                            inset_fraction_for_axis(pointer_pos, bounds, thumb_axis_f, vertical)
                    {
                        handler(&next_frac, window, cx);
                    }
                    if let Some(handler) = on_drag_start.as_ref() {
                        handler(event, window, cx);
                    }
                    cx.notify(owner_view);
                })
                .on_mouse_up(MouseButton::Left, move |_, _window, cx| {
                    if up_root_state.read(cx).motion.pressed {
                        release_slider(&up_root_state, owner_view, cx);
                    }
                })
                .on_mouse_up_out(MouseButton::Left, move |_, _window, cx| {
                    if up_out_state.read(cx).motion.pressed {
                        release_slider(&up_out_state, owner_view, cx);
                    }
                })
            });

        if leading_icon.is_some() || trailing_icon.is_some() {
            div()
                .flex()
                .when(vertical, |this| this.flex_col().items_center().gap(px(8.)))
                .when(!vertical, |this| {
                    this.flex_row().items_center().gap(px(10.))
                })
                .when(fill_row && !vertical, |this| this.flex_1().min_w_0())
                .when(fill_row && vertical, |this| this.flex_1().min_h_0())
                .when_some(leading_icon, |this, icon| {
                    this.child(
                        div()
                            .relative()
                            .flex_shrink_0()
                            .when(vertical, |d| d.top(px(leading_drift)))
                            .when(!vertical, |d| d.left(px(leading_drift)))
                            .child(icon),
                    )
                })
                .child(slider_body)
                .when_some(trailing_icon, |this, icon| {
                    this.child(
                        div()
                            .relative()
                            .flex_shrink_0()
                            .when(vertical, |d| d.top(px(trailing_drift)))
                            .when(!vertical, |d| d.left(px(trailing_drift)))
                            .child(icon),
                    )
                })
                .into_any_element()
        } else {
            slider_body.into_any_element()
        }
    }
}

struct SliderPaintParams<'a> {
    bounds: Bounds<Pixels>,
    fraction: f32,
    vertical: bool,
    use_solarium: bool,
    dark: bool,
    track_bg: Hsla,
    fill: Option<Hsla>,
    thumb: Option<&'a ThumbStyle>,
    ticks: Option<usize>,
    tick_color: Hsla,
    thumb_focused: bool,
    frame: crate::solarium_controls::SliderFrame,
    eff_scale: f32,
    white_opacity: f32,
}

fn paint_slider_visuals(window: &mut Window, p: &SliderPaintParams<'_>) {
    let SliderPaintParams {
        bounds,
        fraction,
        vertical,
        use_solarium,
        dark,
        track_bg,
        fill,
        thumb,
        ticks,
        tick_color,
        thumb_focused,
        frame,
        eff_scale,
        white_opacity,
    } = *p;
    let ox = f32::from(bounds.origin.x);
    let oy = f32::from(bounds.origin.y);
    let bw = f32::from(bounds.size.width).max(1.0);
    let bh = f32::from(bounds.size.height).max(1.0);

    let interact_t = if use_solarium {
        if frame.thickness > 0.001 {
            frame.thickness
        } else {
            ((1.0 - frame.scale).abs() * 12.0).clamp(0.0, 1.0)
        }
    } else {
        0.0
    };
    let fill = fill.map(|mut c| {
        c.l = (c.l + 0.08 * interact_t).clamp(0.0, 0.92);
        c.s = (c.s + 0.06 * interact_t).clamp(0.0, 1.0);
        c
    });

    let track_squash = if use_solarium {
        frame.track_squash_y
    } else {
        1.0
    };
    let (main_len, cross_len) = if vertical { (bh, bw) } else { (bw, bh) };
    let (body_offset, stretched_main, s_axis, s_cross) = if use_solarium {
        if vertical {
            slider_body_transform_vertical(main_len, frame)
        } else {
            slider_body_transform(main_len, frame)
        }
    } else {
        (0.0, main_len, 1.0, 1.0)
    };
    let drawn_cross = cross_len * track_squash;
    let (track_x, track_y, track_w, track_h) = if vertical {
        (
            ox + (bw - drawn_cross) * 0.5,
            oy + body_offset,
            drawn_cross,
            stretched_main,
        )
    } else {
        (
            ox + body_offset,
            oy + (bh - drawn_cross) * 0.5,
            stretched_main,
            drawn_cross,
        )
    };
    let track_rect = Bounds::new(
        point(px(track_x), px(track_y)),
        size(px(track_w), px(track_h)),
    );
    let track_r = Corners::all(px(track_w.min(track_h) * 0.5));
    window.paint_quad(quad_fill(track_rect, track_bg).corner_radii(track_r));

    let thumb_axis = thumb.map_or(0.0, |t| {
        f32::from(if vertical { t.height } else { t.width })
    });
    let half_thumb = (thumb_axis * 0.5).min(main_len * 0.5);
    let travel = (main_len - half_thumb * 2.0).max(0.0);
    let stretched_center = if vertical {
        (main_len - half_thumb - travel * fraction) * s_axis
    } else {
        (half_thumb + travel * fraction) * s_axis
    };
    let fill_len = if fraction <= 0.0 {
        0.0
    } else {
        remap_accelerated_bar_edge(fraction * stretched_main, stretched_main, thumb_axis)
    }
    .clamp(0.0, stretched_main);

    if let Some(color) = fill
        && fill_len > 0.05
    {
        paint_capsule_masked_fill(window, track_rect, fill_len, vertical, color);
    }

    if let Some(steps) = ticks {
        let dot = 3.0_f32;
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let (dx, dy) = if vertical {
                let cy = track_y + (main_len - half_thumb - travel * t) * s_axis;
                (track_x + track_w + 5.0, cy - dot * 0.5)
            } else {
                let cx = track_x + (half_thumb + travel * t) * s_axis;
                (cx - dot * 0.5, track_y + track_h + 5.0)
            };
            let rect = Bounds::new(point(px(dx), px(dy)), size(px(dot), px(dot)));
            window
                .paint_quad(quad_fill(rect, tick_color).corner_radii(Corners::all(px(dot * 0.5))));
        }
    }

    if let Some(thumb) = thumb {
        let base_w = f32::from(thumb.width);
        let base_h = f32::from(thumb.height);
        let (jelly_x, jelly_y) = if use_solarium {
            if vertical {
                (frame.jelly_scale_y, frame.jelly_scale_x)
            } else {
                (frame.jelly_scale_x, frame.jelly_scale_y)
            }
        } else {
            (1.0, 1.0)
        };
        let (sx, sy) = if vertical {
            (s_cross, s_axis)
        } else {
            (s_axis, s_cross)
        };
        let drawn_w = base_w * eff_scale * jelly_x * sx;
        let drawn_h = base_h * eff_scale * jelly_y * sy;
        let (tx, ty) = if vertical {
            (
                track_x + (track_w - drawn_w) * 0.5,
                track_y + stretched_center - drawn_h * 0.5,
            )
        } else {
            (
                track_x + stretched_center - drawn_w * 0.5,
                track_y + (track_h - drawn_h) * 0.5,
            )
        };
        let thumb_rect = Bounds::new(point(px(tx), px(ty)), size(px(drawn_w), px(drawn_h)));
        let inner_tint = fill.map(solarium_slider_thumb_tint);
        let lift = if use_solarium { frame.thickness } else { 0.0 };
        paint_slider_thumb(
            window,
            thumb_rect,
            thumb,
            white_opacity,
            lift,
            dark,
            inner_tint,
            thumb_focused,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_slider_thumb(
    window: &mut Window,
    rect: Bounds<Pixels>,
    thumb: &ThumbStyle,
    white_opacity: f32,
    lift: f32,
    dark: bool,
    inner_tint: Option<Hsla>,
    focused: bool,
) {
    let radius = Corners::all(px(f32::from(rect.size.width)
        .min(f32::from(rect.size.height))
        * 0.5));
    if white_opacity > 0.005 {
        if !thumb.shadow.is_empty() {
            let shadows: Vec<gpui::BoxShadow> = thumb
                .shadow
                .iter()
                .map(|s| {
                    let mut c = gpui::Rgba::from(s.color);
                    c.a *= white_opacity;
                    gpui::BoxShadow {
                        color: c.into(),
                        ..*s
                    }
                })
                .collect();
            window.paint_drop_shadows(rect, radius, &shadows);
        }
        let mut rgba = gpui::Rgba::from(thumb.fill);
        rgba.a *= white_opacity;
        let mut quad = quad_fill(rect, Hsla::from(rgba)).corner_radii(radius);
        #[cfg(feature = "gpui-continuous-corners")]
        {
            quad = quad.corner_curve(gpui::CornerCurve::Continuous);
        }
        if let Some(border) = thumb.border {
            let mut b = gpui::Rgba::from(border);
            b.a *= white_opacity;
            quad.border_widths = Edges::all(px(1.0));
            quad.border_color = Hsla::from(b);
        }
        window.paint_quad(quad);
    }
    if lift > 0.01 {
        let mut inner_shadows = vec![gpui::BoxShadow {
            color: gpui::hsla(0., 0., 0., 0.06 * lift),
            offset: point(px(0.), px(2.0 * lift)),
            blur_radius: px(3.0 * lift),
            spread_radius: px(0.),
            inset: true,
        }];
        if let Some(tint) = inner_tint {
            let ring_alpha = if dark { 0.40 } else { 0.15 } * lift;
            let mut ring_color = gpui::Rgba::from(tint);
            ring_color.a = ring_alpha;
            inner_shadows.push(gpui::BoxShadow {
                color: ring_color.into(),
                offset: point(px(0.), px(0.)),
                blur_radius: px(3.0),
                spread_radius: px(1.5),
                inset: true,
            });
            let mut face_tint = gpui::Rgba::from(tint);
            face_tint.a = (if dark { 0.14 } else { 0.08 }) * lift;
            window.paint_quad(quad_fill(rect, Hsla::from(face_tint)).corner_radii(radius));
        }
        window.paint_drop_shadows(rect, radius, &inner_shadows);
    }
    if focused {
        let outset = 2.0_f32;
        let ring_rect = Bounds::new(
            point(rect.origin.x - px(outset), rect.origin.y - px(outset)),
            size(
                rect.size.width + px(outset * 2.0),
                rect.size.height + px(outset * 2.0),
            ),
        );
        let ring_r = Corners::all(px(f32::from(ring_rect.size.width)
            .min(f32::from(ring_rect.size.height))
            * 0.5));
        let mut ring = quad_fill(ring_rect, gpui::transparent_black()).corner_radii(ring_r);
        ring.border_widths = Edges::all(px(2.0));
        ring.border_color = rgb(keyboard_nav::FOCUS_RING_ACCENT).into();
        window.paint_quad(ring);
    }
}

fn paint_capsule_masked_fill(
    window: &mut Window,
    track: Bounds<Pixels>,
    fill_len: f32,
    vertical: bool,
    color: Hsla,
) {
    let x0 = f32::from(track.origin.x);
    let y0 = f32::from(track.origin.y);
    let w = f32::from(track.size.width);
    let h = f32::from(track.size.height);
    let (main_len, cross_len) = if vertical { (h, w) } else { (w, h) };
    let r = (cross_len * 0.5).min(main_len * 0.5);
    if r <= 0.05 || fill_len <= 0.05 {
        return;
    }
    let fill_len = fill_len.min(main_len);
    let to_pt = |u: f32, v: f32| {
        if vertical {
            point(px(x0 + v), px(y0 + h - u))
        } else {
            point(px(x0 + u), px(y0 + v))
        }
    };
    let cross_mid = cross_len * 0.5;
    let mut builder = PathBuilder::fill();
    let segs = 12usize;

    if fill_len <= r {
        let alpha = ((r - fill_len) / r).clamp(-1.0, 1.0).acos();
        for i in 0..=segs {
            let t = i as f32 / segs as f32;
            let theta = std::f32::consts::PI - alpha + t * (2.0 * alpha);
            let pt = to_pt(r + r * theta.cos(), cross_mid + r * theta.sin());
            if i == 0 {
                builder.move_to(pt);
            } else {
                builder.line_to(pt);
            }
        }
        builder.close();
    } else {
        for i in 0..=segs {
            let t = i as f32 / segs as f32;
            let theta = std::f32::consts::FRAC_PI_2 + t * std::f32::consts::PI;
            let pt = to_pt(r + r * theta.cos(), cross_mid + r * theta.sin());
            if i == 0 {
                builder.move_to(pt);
            } else {
                builder.line_to(pt);
            }
        }
        let r_end = r.min(fill_len - r);
        let tip_c = fill_len - r_end;
        for i in 0..=segs {
            let t = i as f32 / segs as f32;
            let theta = -std::f32::consts::FRAC_PI_2 + t * std::f32::consts::PI;
            builder.line_to(to_pt(
                tip_c + r_end * theta.cos(),
                cross_mid + r * theta.sin(),
            ));
        }
        builder.close();
    }

    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}

fn inset_fraction_for_axis(
    pos: f32,
    track: Bounds<Pixels>,
    thumb_extent: f32,
    vertical: bool,
) -> Option<f32> {
    let extent = f32::from(if vertical {
        track.size.height
    } else {
        track.size.width
    });
    if extent <= 0.0 {
        return None;
    }
    let half = (thumb_extent * 0.5).min(extent * 0.5);
    let travel = (extent - half * 2.0).max(1.0);
    let frac = if vertical {
        let bottom = f32::from(track.origin.y) + extent - half;
        (bottom - pos) / travel
    } else {
        (pos - (f32::from(track.origin.x) + half)) / travel
    };
    Some(frac.clamp(0.0, 1.0))
}

/// One live slider drag, and the undo bracket around it.
///
/// The Solid `Slider` takes `history.pause()` on the **first** `onChange` of a
/// drag and calls the closure it returns on `onChangeEnd`
/// (`routes/editor/ui.tsx:81, 96-104`), so a drag's sixty intermediate values
/// collapse into one undo entry. That is a correctness contract, not styling:
/// without it every sidebar drag spams the history stack.
///
/// gpui has no `onChangeEnd` -- a drag ends on the window-wide drag layer, not
/// on the slider -- so the bracket lives here instead, keyed by whatever the
/// window uses to tell its sliders apart. The pause and resume arrive as
/// callbacks, so this module stays free of editor types.
#[derive(Debug, Default)]
pub struct SliderDrag<K> {
    active: Option<K>,
}

impl<K: Copy + PartialEq> SliderDrag<K> {
    pub fn new() -> Self {
        Self { active: None }
    }

    /// Which slider is being dragged, if any. The window reads this to decide
    /// whether to paint the drag layer and where a move applies.
    pub fn active(&self) -> Option<K> {
        self.active
    }

    pub fn is_active(&self) -> bool {
        self.active.is_some()
    }

    /// A press on `key`. `pause` runs exactly once per drag: a second press
    /// without an intervening release (a chorded pointer, a re-entrant event)
    /// must not push a second pause onto the history, or the resume would
    /// leave it paused forever.
    pub fn begin(&mut self, key: K, pause: impl FnOnce()) {
        if self.active.is_none() {
            pause();
        }
        self.active = Some(key);
    }

    /// The release. `resume` runs only if a drag was actually in flight, so a
    /// stray mouse-up cannot unbalance the pause count.
    pub fn end(&mut self, resume: impl FnOnce()) {
        if self.active.take().is_some() {
            resume();
        }
    }
}

/// A convenience for the "pointer landed here, what value is that" step every
/// call site repeats: read the track, map x to a fraction, snap to the step.
pub fn value_at(
    track: &SliderTrack,
    position: Point<Pixels>,
    minimum: f32,
    maximum: f32,
    step: f32,
) -> Option<f32> {
    let bounds = track.get()?;
    let fraction = fraction_from_x(position.x, bounds)?;
    Some(snap_to_step(
        value_from_fraction(fraction, minimum, maximum),
        minimum,
        maximum,
        step,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, size};

    fn track(origin_x: f32, width: f32) -> Bounds<Pixels> {
        Bounds {
            origin: point(px(origin_x), px(0.)),
            size: size(px(width), px(4.)),
        }
    }

    #[test]
    fn a_pointer_maps_to_a_fraction_of_the_track() {
        let bounds = track(100., 200.);
        assert_eq!(fraction_from_x(px(100.), bounds), Some(0.));
        assert_eq!(fraction_from_x(px(200.), bounds), Some(0.5));
        assert_eq!(fraction_from_x(px(300.), bounds), Some(1.));
    }

    #[test]
    fn a_pointer_outside_the_track_clamps_rather_than_extrapolating() {
        let bounds = track(100., 200.);
        assert_eq!(fraction_from_x(px(-40.), bounds), Some(0.));
        assert_eq!(fraction_from_x(px(9000.), bounds), Some(1.));
    }

    #[test]
    fn a_track_with_no_layout_yet_reports_nothing() {
        assert_eq!(fraction_from_x(px(10.), track(0., 0.)), None);
    }

    #[test]
    fn values_snap_to_their_step_from_the_minimum() {
        // The settings zoom slider: 1..4.5 step 0.1. 2.75 is an exact half
        // step and must round *up*, which is the whole reason for the f64
        // pre-quantisation.
        assert_eq!(
            snap_to_step(value_from_fraction(0., 1., 4.5), 1., 4.5, 0.1),
            1.
        );
        let mid = snap_to_step(value_from_fraction(0.5, 1., 4.5), 1., 4.5, 0.1);
        assert!((mid - 2.8).abs() < 1e-4, "{mid}");
        assert_eq!(
            snap_to_step(value_from_fraction(1., 1., 4.5), 1., 4.5, 0.1),
            4.5
        );
    }

    #[test]
    fn a_step_that_does_not_divide_the_range_still_clamps() {
        let top = snap_to_step(value_from_fraction(1., 0., 7.), 0., 7., 2.);
        assert_eq!(top, 7.);
        let near_top = snap_to_step(value_from_fraction(0.95, 0., 7.), 0., 7., 2.);
        assert_eq!(near_top, 6.);
    }

    /// The two sliders this component replaced quantised with two different
    /// formulas. Both are reproduced exactly, over their whole range.
    #[test]
    fn slider_snapping_matches_the_formulas_it_replaced() {
        for i in 0..=10_000 {
            let fraction = i as f32 / 10_000.;

            // `settings_window::set_zoom_from`: `((min + f * span) * 10).round() / 10`.
            let raw = value_from_fraction(fraction, 1., 4.5);
            let before = (raw * 10.).round() / 10.;
            let after = snap_to_step(raw, 1., 4.5, 0.1);
            assert!(
                (before - after).abs() < 1e-4,
                "zoom fraction {fraction}: {before} vs {after}"
            );

            // `teleprompter_window::stepped`, for both of its ranges.
            for (minimum, maximum, step) in [(60., 350., 5.), (45., 100., 5.)] {
                let raw = value_from_fraction(fraction, minimum, maximum);
                let before =
                    (minimum + ((raw - minimum) / step).round() * step).clamp(minimum, maximum);
                let after = snap_to_step(raw, minimum, maximum, step);
                assert_eq!(
                    before as u32, after as u32,
                    "range {minimum}..{maximum} fraction {fraction}"
                );
            }
        }
    }

    /// The undo bracket: one pause per drag, one resume, and nothing at all
    /// from an unmatched release.
    #[test]
    fn a_slider_drag_pauses_history_once_and_resumes_once() {
        use std::cell::Cell;

        let pauses = Cell::new(0);
        let resumes = Cell::new(0);
        let mut drag: SliderDrag<u8> = SliderDrag::new();

        drag.end(|| resumes.set(resumes.get() + 1));
        assert_eq!((pauses.get(), resumes.get()), (0, 0));

        drag.begin(1, || pauses.set(pauses.get() + 1));
        drag.begin(1, || pauses.set(pauses.get() + 1));
        assert_eq!(drag.active(), Some(1));
        assert_eq!((pauses.get(), resumes.get()), (1, 0));

        drag.end(|| resumes.set(resumes.get() + 1));
        assert_eq!(drag.active(), None);
        assert_eq!((pauses.get(), resumes.get()), (1, 1));

        drag.begin(2, || pauses.set(pauses.get() + 1));
        drag.end(|| resumes.set(resumes.get() + 1));
        assert_eq!((pauses.get(), resumes.get()), (2, 2));
    }

    #[test]
    fn value_at_walks_the_whole_pipeline() {
        let cell: SliderTrack = Rc::new(Cell::new(Some(track(0., 100.))));
        assert_eq!(
            value_at(&cell, point(px(50.), px(0.)), 1., 4.5, 0.1),
            Some(2.8)
        );
        let empty: SliderTrack = Rc::new(Cell::new(None));
        assert_eq!(value_at(&empty, point(px(50.), px(0.)), 1., 4.5, 0.1), None);
    }
}
