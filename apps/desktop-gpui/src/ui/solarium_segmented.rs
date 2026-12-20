#![cfg_attr(not(feature = "solarium-controls-test"), allow(dead_code))]

use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    App, AppContext as _, Bounds, DispatchPhase, ElementId, Entity, FontWeight, Hsla,
    InteractiveElement, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    ParentElement, Pixels, Point, RenderOnce, SharedString, StatefulInteractiveElement, Styled,
    Window, WindowAppearance, canvas, div, hsla, point, prelude::FluentBuilder, px, size, svg,
};

use super::solarium_controls::{Spring1D, flex_stretch_amount, lens_id_for, rubber_band_offset};
use crate::platform::glass_lens::{
    self, FloatingSegmentedItem, FloatingSegmentedParams, GlassControlsTuning, GlassReflection,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CompositionMode {
    #[default]
    Integrated,
    Floating,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SegmentedOrientation {
    #[default]
    Horizontal,
    Vertical,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SegmentSizing {
    #[default]
    Equal,
    FitContent,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SolariumSegmentItem {
    pub label: Option<SharedString>,
    pub icon: Option<SharedString>,
    pub disabled: bool,
}

impl SolariumSegmentItem {
    pub fn label(label: impl Into<SharedString>) -> Self {
        Self {
            label: Some(label.into()),
            icon: None,
            disabled: false,
        }
    }

    pub fn icon(icon: impl Into<SharedString>) -> Self {
        Self {
            label: None,
            icon: Some(icon.into()),
            disabled: false,
        }
    }

    pub fn icon_and_label(icon: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            label: Some(label.into()),
            icon: Some(icon.into()),
            disabled: false,
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

fn estimate_label_width(label: &str, font_size: f32) -> f32 {
    label
        .chars()
        .map(|c| match c {
            'i' | 'l' | 'I' | 't' | 'f' | 'r' | 'j' | '.' | ',' | '!' | ':' | ';' | ' ' => {
                0.36 * font_size
            }
            'm' | 'w' | 'M' | 'W' | 'G' | 'O' | 'Q' => 0.82 * font_size,
            c if c.is_ascii_uppercase() => 0.68 * font_size,
            _ => 0.57 * font_size,
        })
        .sum()
}

#[derive(Clone, Debug)]
pub(crate) struct SegmentLayout {
    pub(crate) inset: f32,
    pub(crate) seg_cross: f32,
    pub(crate) total_w: f32,
    pub(crate) total_h: f32,
    origins: Vec<f32>,
    sizes: Vec<f32>,
}

impl SegmentLayout {
    fn compute(
        items: &[SolariumSegmentItem],
        sizing: SegmentSizing,
        orientation: SegmentedOrientation,
        length: f32,
        thickness: f32,
        icon_size: f32,
        font_size: f32,
        tuning: &GlassControlsTuning,
    ) -> Self {
        let count = items.len().max(1);
        let inset = tuning.segmented_inset.max(0.0);
        let spacing = tuning.segmented_spacing.max(0.0);

        match sizing {
            SegmentSizing::Equal => {
                let (total_w, total_h) = match orientation {
                    SegmentedOrientation::Horizontal => (length, thickness),
                    SegmentedOrientation::Vertical => (thickness, length),
                };
                Self::equal(count, orientation, total_w, total_h, tuning)
            }
            SegmentSizing::FitContent => {
                let seg_cross = (thickness - inset * 2.0).max(1.0);
                let mut sizes = Vec::with_capacity(count);
                let mut origins = Vec::with_capacity(count);
                let mut cursor = inset;
                for item in items {
                    let seg_main = match orientation {
                        SegmentedOrientation::Horizontal => {
                            let text_w = item
                                .label
                                .as_ref()
                                .map(|l| estimate_label_width(l, font_size))
                                .unwrap_or(0.0);
                            let icon_w = if item.icon.is_some() { icon_size } else { 0.0 };
                            let gap_w = if item.icon.is_some() && item.label.is_some() {
                                6.0
                            } else {
                                0.0
                            };
                            let pad = if item.label.is_some() { 28.0 } else { 20.0 };
                            (icon_w + gap_w + text_w + pad).max(seg_cross).round()
                        }
                        SegmentedOrientation::Vertical => {
                            let content_h = if item.label.is_some() {
                                font_size * 1.4 + 16.0
                            } else {
                                icon_size + 20.0
                            };
                            content_h.max(seg_cross).round()
                        }
                    };
                    origins.push(cursor);
                    sizes.push(seg_main);
                    cursor += seg_main + spacing;
                }
                if sizes.is_empty() {
                    origins.push(inset);
                    sizes.push(seg_cross);
                    cursor = inset + seg_cross + spacing;
                }
                let total_main = (cursor - spacing + inset).max(inset * 2.0 + 1.0);
                let (total_w, total_h) = match orientation {
                    SegmentedOrientation::Horizontal => (total_main, thickness),
                    SegmentedOrientation::Vertical => (thickness, total_main),
                };
                Self {
                    inset,
                    seg_cross,
                    total_w,
                    total_h,
                    origins,
                    sizes,
                }
            }
        }
    }

    fn equal(
        count: usize,
        orientation: SegmentedOrientation,
        total_w: f32,
        total_h: f32,
        tuning: &GlassControlsTuning,
    ) -> Self {
        let count = count.max(1);
        let inset = tuning.segmented_inset.max(0.0);
        let spacing = tuning.segmented_spacing.max(0.0);
        let (main_extent, cross_extent) = match orientation {
            SegmentedOrientation::Horizontal => (total_w, total_h),
            SegmentedOrientation::Vertical => (total_h, total_w),
        };
        let total_gap = spacing * (count.saturating_sub(1)) as f32;
        let usable = (main_extent - inset * 2.0 - total_gap).max(1.0);
        let seg_main = usable / count as f32;
        let seg_step = seg_main + spacing;
        let seg_cross = (cross_extent - inset * 2.0).max(1.0);
        let origins = (0..count).map(|i| inset + i as f32 * seg_step).collect();
        let sizes = vec![seg_main; count];
        Self {
            inset,
            seg_cross,
            total_w,
            total_h,
            origins,
            sizes,
        }
    }

    fn sample_at(&self, pos: f32) -> (f32, f32) {
        let n = self.origins.len();
        if n <= 1 {
            return (
                self.origins.first().copied().unwrap_or(self.inset),
                self.sizes.first().copied().unwrap_or(1.0),
            );
        }
        let max_i = n - 1;
        let idx0 = (pos.floor() as isize).clamp(0, (max_i - 1) as isize) as usize;
        let idx1 = idx0 + 1;
        let t = pos - idx0 as f32;
        let origin = self.origins[idx0] + (self.origins[idx1] - self.origins[idx0]) * t;
        let size = (self.sizes[idx0] + (self.sizes[idx1] - self.sizes[idx0]) * t).max(1.0);
        (origin, size)
    }

    fn index_for_main_coord(&self, coord: f32) -> usize {
        let n = self.origins.len();
        if n <= 1 {
            return 0;
        }
        for i in 0..n - 1 {
            let boundary = 0.5 * (self.origins[i] + self.sizes[i] + self.origins[i + 1]);
            if coord < boundary {
                return i;
            }
        }
        n - 1
    }

    fn pos_for_origin(&self, origin: f32) -> f32 {
        let n = self.origins.len();
        if n <= 1 {
            return 0.0;
        }
        if origin <= self.origins[0] {
            return 0.0;
        }
        if origin >= self.origins[n - 1] {
            return (n - 1) as f32;
        }
        for i in 0..n - 1 {
            if origin <= self.origins[i + 1] {
                let span = (self.origins[i + 1] - self.origins[i]).max(1.0);
                return i as f32 + (origin - self.origins[i]) / span;
            }
        }
        (n - 1) as f32
    }

    fn origin_range(&self) -> (f32, f32) {
        let first = self.origins.first().copied().unwrap_or(self.inset);
        let last = self.origins.last().copied().unwrap_or(first);
        (first, last)
    }

    fn avg_seg_main(&self) -> f32 {
        if self.sizes.is_empty() {
            1.0
        } else {
            (self.sizes.iter().sum::<f32>() / self.sizes.len() as f32).max(1.0)
        }
    }

    fn cell_rects(&self, orientation: SegmentedOrientation) -> Vec<Bounds<Pixels>> {
        self.origins
            .iter()
            .zip(&self.sizes)
            .map(|(&orig, &sz)| match orientation {
                SegmentedOrientation::Horizontal => Bounds {
                    origin: point(px(orig), px(self.inset)),
                    size: size(px(sz), px(self.seg_cross)),
                },
                SegmentedOrientation::Vertical => Bounds {
                    origin: point(px(self.inset), px(orig)),
                    size: size(px(self.seg_cross), px(sz)),
                },
            })
            .collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SegmentedInteraction {
    Idle,
    Pressing { catching_up: bool },
    Dragging { catching_up: bool },
}

impl SegmentedInteraction {
    fn is_pressing(self) -> bool {
        !matches!(self, Self::Idle)
    }

    fn is_dragging(self) -> bool {
        matches!(self, Self::Dragging { .. })
    }

    fn is_catching_up(self) -> bool {
        matches!(
            self,
            Self::Pressing { catching_up: true } | Self::Dragging { catching_up: true }
        )
    }
}

pub struct SegmentedMotionState {
    selected_index: usize,
    count: usize,
    disabled_mask: Vec<bool>,
    position: Spring1D,
    bloom: Spring1D,
    displacement: Spring1D,
    overshoot: Spring1D,
    overshoot_raw: f32,
    jelly: Spring1D,
    jelly_relax_at: Option<Instant>,
    hover_scales: Vec<Spring1D>,
    glow_alpha: Spring1D,
    body_stretch_x: Spring1D,
    body_stretch_y: Spring1D,
    interaction: SegmentedInteraction,
    hovered_index: Option<usize>,
    press_origin: Point<Pixels>,
    press_main: f32,
    grab_offset_main: f32,
    last_visual_main: f32,
    last_sample_time: Option<Instant>,
    velocity_main: f32,
    drag_segment_index: usize,
    glow_point: Option<Point<Pixels>>,
    last_tick: Option<Instant>,
    layout: SegmentLayout,
    bounds: Option<Bounds<Pixels>>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct SegmentedFrame {
    pub(crate) indicator_rect: Bounds<Pixels>,
    pub(crate) bloom: f32,
    pub(crate) floating_scale: f32,
    pub(crate) displacement_progress: f32,
    pub(crate) lens_height_progress: f32,
    pub(crate) material_alpha: f32,
    pub(crate) glow_alpha: f32,
    pub(crate) glow_point: Point<Pixels>,
    pub(crate) body_stretch_x: f32,
    pub(crate) body_stretch_y: f32,
    pub(crate) animating: bool,
}

impl SegmentedMotionState {
    pub fn new(selected_index: usize, count: usize) -> Self {
        let count = count.max(1);
        let idx = selected_index.min(count - 1);
        let pos = idx as f32;
        Self {
            selected_index: idx,
            count,
            disabled_mask: vec![false; count],
            position: Spring1D::from_response_bounce(pos, 0.33, 0.26),
            bloom: Spring1D::from_response_bounce(0.0, 0.26, 0.0),
            displacement: Spring1D::from_response_bounce(0.0, 0.26, 0.0),
            overshoot: Spring1D::from_response_bounce(0.0, 0.34, 0.0),
            overshoot_raw: 0.0,
            jelly: Spring1D::from_response_bounce(0.0, 0.40, 0.36),
            jelly_relax_at: None,
            hover_scales: (0..count)
                .map(|_| Spring1D::from_response_bounce(1.0, 0.16, 0.0))
                .collect(),
            glow_alpha: Spring1D::from_response_bounce(0.0, 0.20, 0.0),
            body_stretch_x: Spring1D::from_response_bounce(0.0, 0.36, 0.40),
            body_stretch_y: Spring1D::from_response_bounce(0.0, 0.36, 0.40),
            interaction: SegmentedInteraction::Idle,
            hovered_index: None,
            press_origin: Point::default(),
            press_main: 0.0,
            grab_offset_main: 0.0,
            last_visual_main: 0.0,
            last_sample_time: None,
            velocity_main: 0.0,
            drag_segment_index: idx,
            glow_point: None,
            last_tick: None,
            layout: SegmentLayout::equal(
                count,
                SegmentedOrientation::Horizontal,
                280.0,
                40.0,
                &GlassControlsTuning::default(),
            ),
            bounds: None,
        }
    }

    pub(crate) fn selected_index(&self) -> usize {
        self.selected_index
    }

    pub(crate) fn set_layout(&mut self, layout: SegmentLayout) {
        self.layout = layout;
    }

    pub(crate) fn is_disabled(&self, index: usize) -> bool {
        self.disabled_mask.get(index).copied().unwrap_or(false)
    }

    fn nearest_enabled(&self, target: usize) -> Option<usize> {
        let target = target.min(self.count.saturating_sub(1));
        if !self.is_disabled(target) {
            return Some(target);
        }
        for offset in 1..self.count {
            if target + offset < self.count && !self.is_disabled(target + offset) {
                return Some(target + offset);
            }
            if target >= offset && !self.is_disabled(target - offset) {
                return Some(target - offset);
            }
        }
        None
    }

    fn trigger_travel_jelly(
        &mut self,
        delta: f32,
        vel_segments: f32,
        tuning: &GlassControlsTuning,
        now: Instant,
    ) {
        if !tuning.elastic_physics {
            self.jelly.jump(0.0);
            self.jelly_relax_at = None;
            return;
        }
        let dist = delta.abs().clamp(0.45, 2.0);
        let vel_boost = (vel_segments.abs() * 0.08).min(0.55);
        let pulse = (tuning.segmented_jelly_travel_pulse * dist + vel_boost).min(1.6);
        self.jelly
            .animate_to(pulse, tuning.segmented_jelly_launch_secs.max(0.04), 0.15);
        self.jelly_relax_at =
            Some(now + Duration::from_secs_f32(tuning.segmented_jelly_hold_secs.max(0.0)));
    }

    pub fn sync_external(
        &mut self,
        selected_index: usize,
        disabled_mask: &[bool],
        tuning: &GlassControlsTuning,
        reduce_motion: bool,
        now: Instant,
    ) {
        self.count = disabled_mask.len().max(1);
        if self.disabled_mask.as_slice() != disabled_mask {
            self.disabled_mask.clear();
            self.disabled_mask.extend_from_slice(disabled_mask);
        }
        if self.hover_scales.len() != self.count {
            self.hover_scales = (0..self.count)
                .map(|_| Spring1D::from_response_bounce(1.0, 0.16, 0.0))
                .collect();
        }
        let clamped = selected_index.min(self.count - 1);
        if clamped != self.selected_index && !self.interaction.is_dragging() {
            let delta = clamped as f32 - self.position.value;
            self.selected_index = clamped;
            if reduce_motion {
                self.position.jump(clamped as f32);
                self.jelly.jump(0.0);
                self.jelly_relax_at = None;
            } else {
                self.position.animate_to(
                    clamped as f32,
                    tuning.segmented_travel_secs.max(0.06),
                    tuning.segmented_travel_bounce,
                );
                self.trigger_travel_jelly(delta, 0.0, tuning, now);
            }
        }
    }

    pub(crate) fn index_for_main_coord(&self, coord: f32) -> usize {
        self.layout.index_for_main_coord(coord)
    }

    pub fn begin_press(
        &mut self,
        local_pos: Point<Pixels>,
        orientation: SegmentedOrientation,
        tuning: &GlassControlsTuning,
        reduce_motion: bool,
        now: Instant,
    ) {
        let main = match orientation {
            SegmentedOrientation::Horizontal => f32::from(local_pos.x),
            SegmentedOrientation::Vertical => f32::from(local_pos.y),
        };
        let (cur_origin_base, cur_size) = self.layout.sample_at(self.position.value);
        let cur_band = rubber_band_offset(
            self.overshoot_raw,
            tuning.segmented_rubber_band_max,
            tuning.segmented_rubber_band_resistance,
        );
        let cur_origin = cur_origin_base + cur_band;
        let hit_indicator = main >= cur_origin && main <= cur_origin + cur_size;
        self.grab_offset_main = if hit_indicator {
            main - cur_origin
        } else {
            cur_size * 0.5
        };
        self.interaction = SegmentedInteraction::Pressing {
            catching_up: !hit_indicator,
        };
        self.press_origin = local_pos;
        self.glow_point = Some(local_pos);
        self.press_main = main;
        self.last_visual_main = 0.0;
        self.last_sample_time = Some(now);
        self.velocity_main = 0.0;
        self.drag_segment_index = self.selected_index;
        self.last_tick = Some(now);

        if !hit_indicator {
            let hit_idx = self.index_for_main_coord(main);
            if !self.is_disabled(hit_idx) {
                let target = hit_idx as f32;
                let delta = target - self.position.value;
                if reduce_motion {
                    self.position.jump(target);
                    self.interaction = SegmentedInteraction::Pressing { catching_up: false };
                } else {
                    self.position.animate_to(
                        target,
                        tuning.segmented_travel_secs.max(0.06),
                        tuning.segmented_travel_bounce,
                    );
                    self.trigger_travel_jelly(delta, 0.0, tuning, now);
                }
            }
        }
    }

    pub fn update_drag(
        &mut self,
        local_pos: Point<Pixels>,
        orientation: SegmentedOrientation,
        composition_mode: CompositionMode,
        tuning: &GlassControlsTuning,
        reduce_motion: bool,
        now: Instant,
    ) -> bool {
        if !self.interaction.is_pressing() {
            return false;
        }
        let main = match orientation {
            SegmentedOrientation::Horizontal => f32::from(local_pos.x),
            SegmentedOrientation::Vertical => f32::from(local_pos.y),
        };
        self.glow_point = Some(local_pos);

        if composition_mode == CompositionMode::Floating
            && tuning.elastic_physics
            && tuning.segmented_body_stretch_enabled
            && !reduce_motion
        {
            let reach = self.layout.total_w.max(self.layout.total_h).max(1.0)
                * tuning.segmented_body_stretch_reach.clamp(0.3, 4.0);
            let curve = tuning.segmented_body_stretch_curve.clamp(1.0, 3.5);
            let shape = |delta: f32| -> f32 {
                let sign = delta.signum();
                let u = (delta.abs() / reach).min(2.5);
                sign * u.powf(curve).tanh()
            };
            let dx = f32::from(local_pos.x) - f32::from(self.press_origin.x);
            let dy = f32::from(local_pos.y) - f32::from(self.press_origin.y);
            self.body_stretch_x.animate_to(shape(dx), 0.14, 0.0);
            self.body_stretch_y.animate_to(shape(dy), 0.14, 0.0);
        } else {
            self.body_stretch_x.jump(0.0);
            self.body_stretch_y.jump(0.0);
        }

        if let SegmentedInteraction::Pressing { catching_up } = self.interaction
            && (main - self.press_main).abs() > tuning.switch_touch_slop
        {
            self.interaction = SegmentedInteraction::Dragging { catching_up };
            self.overshoot.jump(self.overshoot_raw);
            let cur_band = rubber_band_offset(
                self.overshoot_raw,
                tuning.segmented_rubber_band_max,
                tuning.segmented_rubber_band_resistance,
            );
            let (cur_orig, _) = self.layout.sample_at(self.position.value);
            self.last_visual_main = cur_orig + cur_band;
            self.last_sample_time = Some(now);
            self.velocity_main = 0.0;
            self.drag_segment_index =
                (self.position.value.round() as isize).clamp(0, (self.count - 1) as isize) as usize;
        }
        let SegmentedInteraction::Dragging { catching_up } = self.interaction else {
            return false;
        };

        let raw_origin = main - self.grab_offset_main;
        let (min_origin, max_origin) = self.layout.origin_range();
        let max_overshoot = tuning.segmented_rubber_band_max * 3.0;
        let target_pos = if raw_origin < min_origin {
            self.overshoot_raw = (raw_origin - min_origin).max(-max_overshoot);
            0.0
        } else if raw_origin > max_origin {
            self.overshoot_raw = (raw_origin - max_origin).min(max_overshoot);
            (self.count - 1) as f32
        } else {
            self.overshoot_raw = 0.0;
            self.layout.pos_for_origin(raw_origin)
        };
        if catching_up && !reduce_motion {
            if (self.position.value - target_pos).abs() < 0.03 {
                self.interaction = SegmentedInteraction::Dragging { catching_up: false };
                self.position.jump(target_pos);
            } else {
                self.position.animate_to(target_pos, 0.09, 0.0);
            }
        } else {
            self.position.jump(target_pos);
        }
        self.overshoot.jump(self.overshoot_raw);

        let new_band = rubber_band_offset(
            self.overshoot_raw,
            tuning.segmented_rubber_band_max,
            tuning.segmented_rubber_band_resistance,
        );
        let (visual_orig, _) = self.layout.sample_at(self.position.value);
        let visual_main = visual_orig + new_band;
        let delta = visual_main - self.last_visual_main;
        if let Some(prev) = self.last_sample_time {
            let dt = now.saturating_duration_since(prev).as_secs_f32();
            if dt > 1e-4 {
                self.velocity_main = 0.7 * (delta / dt) + 0.3 * self.velocity_main;
            }
        }
        self.last_visual_main = visual_main;
        self.last_sample_time = Some(now);

        let hovered =
            (self.position.value.round() as isize).clamp(0, (self.count - 1) as isize) as usize;
        if hovered != self.drag_segment_index && !self.is_disabled(hovered) {
            self.drag_segment_index = hovered;
            return true;
        }
        false
    }

    pub fn end_press(
        &mut self,
        local_pos: Point<Pixels>,
        orientation: SegmentedOrientation,
        tuning: &GlassControlsTuning,
        reduce_motion: bool,
        now: Instant,
    ) -> Option<usize> {
        let prev_interaction = self.interaction;
        if !prev_interaction.is_pressing() {
            return None;
        }
        self.interaction = SegmentedInteraction::Idle;
        self.body_stretch_x
            .animate_to(0.0, 0.36, tuning.segmented_body_stretch_bounce);
        self.body_stretch_y
            .animate_to(0.0, 0.36, tuning.segmented_body_stretch_bounce);

        let main = match orientation {
            SegmentedOrientation::Horizontal => f32::from(local_pos.x),
            SegmentedOrientation::Vertical => f32::from(local_pos.y),
        };

        if !prev_interaction.is_dragging() {
            let idx = self.index_for_main_coord(main);
            if idx != self.selected_index && !self.is_disabled(idx) {
                let delta = idx as f32 - self.position.value;
                self.selected_index = idx;
                if reduce_motion {
                    self.position.jump(idx as f32);
                    self.jelly.jump(0.0);
                    self.jelly_relax_at = None;
                } else {
                    self.position.animate_to(
                        idx as f32,
                        tuning.segmented_travel_secs.max(0.06),
                        tuning.segmented_travel_bounce,
                    );
                    self.trigger_travel_jelly(delta, 0.0, tuning, now);
                }
                return Some(idx);
            }
            return None;
        }
        if let Some(prev) = self.last_sample_time
            && now.saturating_duration_since(prev).as_secs_f32() > 0.05
        {
            self.velocity_main = 0.0;
        }

        let avg_main = self.layout.avg_seg_main();
        let vel_segments = self.velocity_main / avg_main;
        let projected = self.position.value + vel_segments * 0.12;
        let raw_target = (projected.round() as isize).clamp(0, (self.count - 1) as isize) as usize;
        let target_idx = self
            .nearest_enabled(raw_target)
            .unwrap_or(self.selected_index);
        let changed = target_idx != self.selected_index;
        self.selected_index = target_idx;

        if self.overshoot_raw.abs() > 0.01 && !reduce_motion {
            self.overshoot.jump(self.overshoot_raw);
            self.overshoot.animate_to(
                0.0,
                tuning.switch_overshoot_settle_secs.max(0.04),
                if tuning.elastic_physics { 0.20 } else { 0.0 },
            );
        } else {
            self.overshoot_raw = 0.0;
            self.overshoot.jump(0.0);
        }

        if reduce_motion {
            self.position.jump(target_idx as f32);
            self.jelly.jump(0.0);
            self.jelly_relax_at = None;
        } else {
            let snap_delta = target_idx as f32 - self.position.value;
            self.position.velocity = vel_segments;
            self.position.animate_to(
                target_idx as f32,
                tuning.segmented_travel_secs.max(0.06),
                tuning.segmented_travel_bounce,
            );
            if tuning.elastic_physics {
                if snap_delta.abs() > 0.15 || vel_segments.abs() > 1.5 {
                    self.trigger_travel_jelly(snap_delta, vel_segments, tuning, now);
                } else {
                    self.jelly_relax_at = None;
                    self.jelly.velocity -= self.jelly.value * tuning.segmented_jelly_landing_kick;
                    self.jelly.animate_to(
                        0.0,
                        tuning.segmented_jelly_response.max(0.08),
                        tuning.segmented_jelly_bounce,
                    );
                }
            }
        }

        changed.then_some(target_idx)
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn tick(
        &mut self,
        orientation: SegmentedOrientation,
        composition_mode: CompositionMode,
        lens_enabled: bool,
        tuning: &GlassControlsTuning,
        keep_active: bool,
        reduce_motion: bool,
        now: Instant,
    ) -> SegmentedFrame {
        let dt = self
            .last_tick
            .map(|prev| now.saturating_duration_since(prev).as_secs_f32())
            .unwrap_or(1.0 / 120.0)
            .clamp(0.0, 0.05);
        self.last_tick = Some(now);

        let mut running = false;

        let dragging = self.interaction.is_dragging();
        let pressing = self.interaction.is_pressing();
        let catching_up = self.interaction.is_catching_up();

        if (!dragging || catching_up) && self.position.step(dt, 5e-4) {
            running = true;
        }

        if !dragging && self.overshoot.is_active() {
            if self.overshoot.step(dt, 0.02) {
                self.overshoot_raw = self.overshoot.value;
                running = true;
            } else {
                self.overshoot_raw = 0.0;
            }
        }

        let is_moving = self.position.is_active()
            && ((self.position.value - self.selected_index as f32).abs() > 0.04
                || self.position.velocity.abs() > 0.35);
        let wants_bloom = !reduce_motion && (keep_active || pressing || is_moving);
        let bloom_target = if wants_bloom { 1.0 } else { 0.0 };
        let bloom_time_scale = 1.0 / tuning.segmented_bloom_speed.max(0.25);
        if (self.bloom.target - bloom_target).abs() > 1e-4 {
            let dur = tuning.segmented_bloom_secs.max(0.06) * bloom_time_scale;
            self.bloom.animate_to(bloom_target, dur, 0.0);
        }
        if self.bloom.step(dt, 1e-3) {
            running = true;
        }

        let bloom_val = self.bloom.value.clamp(0.0, 1.0);
        if tuning.elastic_physics && !reduce_motion {
            if (self.displacement.target - bloom_target).abs() > 1e-4 {
                let dur = tuning.segmented_bloom_secs.max(0.06) * bloom_time_scale;
                let bounce = if bloom_target > self.displacement.value {
                    0.28
                } else {
                    0.08
                };
                self.displacement.animate_to(bloom_target, dur, bounce);
            }
            if self.displacement.step(dt, 1e-3) {
                running = true;
            }
        } else {
            self.displacement.jump(bloom_val);
        }

        if tuning.elastic_physics && !reduce_motion {
            if dragging {
                self.jelly_relax_at = None;
                let avg_main = self.layout.avg_seg_main();
                let target_norm = if self.overshoot_raw.abs() > 0.5 {
                    0.0
                } else {
                    let vel_segs = (self.velocity_main / avg_main).abs();
                    (vel_segs / tuning.segmented_jelly_velocity_scale.max(0.5)).tanh()
                };
                self.jelly.animate_to(
                    target_norm,
                    (tuning.segmented_jelly_response * 0.30).max(0.05),
                    0.0,
                );
            } else if let Some(relax_at) = self.jelly_relax_at {
                if now >= relax_at {
                    self.jelly_relax_at = None;
                    self.jelly.velocity -= self.jelly.value * tuning.segmented_jelly_landing_kick;
                    self.jelly.animate_to(
                        0.0,
                        tuning.segmented_jelly_response.max(0.08),
                        tuning.segmented_jelly_bounce.clamp(0.0, 0.90),
                    );
                }
                running = true;
            }
            if self.jelly.step(dt, 5e-4) {
                running = true;
            }
        } else {
            self.jelly.jump(0.0);
            self.jelly_relax_at = None;
        }

        let hovered_idx = self.hovered_index;
        for (i, spring) in self.hover_scales.iter_mut().enumerate() {
            let disabled = self.disabled_mask.get(i).copied().unwrap_or(false);
            let want = if !reduce_motion && !dragging && !disabled && hovered_idx == Some(i) {
                1.05
            } else {
                1.0
            };
            if (spring.target - want).abs() > 1e-4 {
                spring.animate_to(want, 0.16, 0.0);
            }
            if spring.step(dt, 5e-4) {
                running = true;
            }
        }

        let glow_target = if pressing || keep_active { 1.0 } else { 0.0 };
        if (self.glow_alpha.target - glow_target).abs() > 1e-4 {
            let dur = if glow_target > 0.0 {
                tuning.segmented_glow_fade_in_secs.max(0.04)
            } else {
                tuning.segmented_glow_fade_out_secs.max(0.04)
            };
            self.glow_alpha.animate_to(glow_target, dur, 0.0);
        }
        if self.glow_alpha.step(dt, 1e-3) {
            running = true;
        }

        if self.body_stretch_x.step(dt, 1e-3) {
            running = true;
        }
        if self.body_stretch_y.step(dt, 1e-3) {
            running = true;
        }

        let inset = self.layout.inset;
        let seg_cross = self.layout.seg_cross;
        let (sampled_origin, seg_main) = self.layout.sample_at(self.position.value);
        let band = rubber_band_offset(
            self.overshoot_raw,
            tuning.segmented_rubber_band_max,
            tuning.segmented_rubber_band_resistance,
        );
        let integrated_fallback = !lens_enabled
            || (composition_mode == CompositionMode::Floating && cfg!(not(target_os = "macos")));
        let main_origin = sampled_origin + band;
        let exp_main = if integrated_fallback {
            0.0
        } else {
            tuning.segmented_expansion_main * bloom_val
        };
        let exp_cross = if integrated_fallback {
            0.0
        } else {
            tuning.segmented_expansion_cross * bloom_val
        };

        let (base_x, base_y, base_w, base_h) = match orientation {
            SegmentedOrientation::Horizontal => (
                main_origin - exp_main * 0.5,
                inset - exp_cross * 0.5,
                seg_main + exp_main,
                seg_cross + exp_cross,
            ),
            SegmentedOrientation::Vertical => (
                inset - exp_cross * 0.5,
                main_origin - exp_main * 0.5,
                seg_cross + exp_cross,
                seg_main + exp_main,
            ),
        };

        if dragging {
            if let Some(prev) = self.last_sample_time
                && now.saturating_duration_since(prev).as_secs_f32() > 0.025
            {
                self.velocity_main *= (-dt * 18.0).exp();
                if self.velocity_main.abs() < 1.0 {
                    self.velocity_main = 0.0;
                }
            }
        } else {
            self.velocity_main = 0.0;
        }

        let (jelly_main, jelly_cross) = if tuning.elastic_physics && !reduce_motion {
            let d = self.jelly.value.clamp(-1.4, 1.6)
                * tuning.segmented_jelly_distortion.clamp(0.0, 2.0);
            let s_main = (1.0 + d * tuning.segmented_jelly_main_axis).clamp(0.65, 1.55);
            let s_cross = (1.0 - d * tuning.segmented_jelly_cross_axis).clamp(0.65, 1.50);
            (s_main, s_cross)
        } else {
            (1.0, 1.0)
        };

        let flex = flex_stretch_amount(
            band,
            tuning.segmented_rubber_band_max,
            tuning.segmented_flex_stretch,
            bloom_val.max(0.35),
        );

        let fallback_scale = if integrated_fallback && !reduce_motion {
            (1.0 + tuning.segmented_fallback_press_scale.clamp(-0.25, 0.25) * bloom_val)
                .clamp(0.70, 1.35)
        } else {
            1.0
        };

        let (scale_x, scale_y) = match orientation {
            SegmentedOrientation::Horizontal => (
                jelly_main * (1.0 + flex) * fallback_scale,
                jelly_cross * (1.0 - flex) * fallback_scale,
            ),
            SegmentedOrientation::Vertical => (
                jelly_cross * (1.0 - flex) * fallback_scale,
                jelly_main * (1.0 + flex) * fallback_scale,
            ),
        };

        let deformed_w = (base_w * scale_x).max(1.0);
        let deformed_h = (base_h * scale_y).max(1.0);
        let mid_x = base_x + base_w * 0.5;
        let mid_y = base_y + base_h * 0.5;
        let indicator_rect = Bounds {
            origin: point(px(mid_x - deformed_w * 0.5), px(mid_y - deformed_h * 0.5)),
            size: size(px(deformed_w), px(deformed_h)),
        };

        let material_alpha = if integrated_fallback {
            1.0
        } else {
            (1.0 - bloom_val * tuning.segmented_material_fade_rate).clamp(0.0, 1.0)
        };
        let glow_alpha = self.glow_alpha.value.clamp(0.0, 1.0) * tuning.segmented_glow_opacity;
        let glow_point = self
            .glow_point
            .unwrap_or_else(|| point(px(mid_x), px(mid_y)));

        let animating = running || pressing;
        let floating_scale = if reduce_motion {
            1.0
        } else {
            1.0 + (tuning.segmented_floating_press_scale - 1.0) * bloom_val
        };

        SegmentedFrame {
            indicator_rect,
            bloom: bloom_val,
            floating_scale,
            displacement_progress: self.displacement.value.max(0.0),
            lens_height_progress: if tuning.segmented_lens.spring_lens_height {
                self.displacement.value.max(0.05)
            } else {
                1.0
            },
            material_alpha,
            glow_alpha,
            glow_point,
            body_stretch_x: if tuning.segmented_body_stretch_enabled && !reduce_motion {
                self.body_stretch_x.value
            } else {
                0.0
            },
            body_stretch_y: if tuning.segmented_body_stretch_enabled && !reduce_motion {
                self.body_stretch_y.value
            } else {
                0.0
            },
            animating,
        }
    }
}

type SelectHandler = Rc<dyn Fn(usize, &mut Window, &mut App) + 'static>;

#[derive(IntoElement)]
pub struct SolariumSegmentedControl {
    id: ElementId,
    items: Vec<SolariumSegmentItem>,
    selected_index: usize,
    composition_mode: CompositionMode,
    orientation: SegmentedOrientation,
    sizing: SegmentSizing,
    length: Pixels,
    thickness: Pixels,
    icon_size: Pixels,
    font_size: Pixels,
    dark_override: Option<bool>,
    active_color_override: Option<Hsla>,
    background_color_override: Option<Hsla>,
    selection_color_override: Option<Hsla>,
    glass_reflection_override: Option<GlassReflection>,
    keep_active: bool,
    on_select: Option<SelectHandler>,
}

impl SolariumSegmentedControl {
    pub fn new(
        id: impl Into<ElementId>,
        items: Vec<SolariumSegmentItem>,
        selected_index: usize,
    ) -> Self {
        Self {
            id: id.into(),
            items,
            selected_index,
            composition_mode: CompositionMode::Integrated,
            orientation: SegmentedOrientation::Horizontal,
            sizing: SegmentSizing::Equal,
            length: px(280.0),
            thickness: px(40.0),
            icon_size: px(16.0),
            font_size: px(13.0),
            dark_override: None,
            active_color_override: None,
            background_color_override: None,
            selection_color_override: None,
            glass_reflection_override: None,
            keep_active: false,
            on_select: None,
        }
    }

    pub fn selected(mut self, index: usize) -> Self {
        self.selected_index = index;
        self
    }

    pub fn dark(mut self, dark: bool) -> Self {
        self.dark_override = Some(dark);
        self
    }

    pub fn accent_color(mut self, color: Hsla) -> Self {
        self.active_color_override = Some(color);
        self
    }

    pub fn active_color(self, color: Hsla) -> Self {
        self.accent_color(color)
    }

    pub fn background_color(mut self, color: Hsla) -> Self {
        self.background_color_override = Some(color);
        self
    }

    pub fn tint(self, color: Hsla) -> Self {
        self.background_color(color)
    }

    pub fn selection_color(mut self, color: Hsla) -> Self {
        self.selection_color_override = Some(color);
        self
    }

    pub fn glass_reflection(mut self, reflection: GlassReflection) -> Self {
        self.glass_reflection_override = Some(reflection);
        self
    }

    #[cfg(target_os = "macos")]
    pub fn edge_sample_reach(mut self, reach: f32) -> Self {
        let mut r = self.glass_reflection_override.unwrap_or_default();
        r.refraction_amount = reach;
        self.glass_reflection_override = Some(r);
        self
    }

    pub fn sizing(mut self, sizing: SegmentSizing) -> Self {
        self.sizing = sizing;
        self
    }

    pub fn composition_mode(mut self, mode: CompositionMode) -> Self {
        self.composition_mode = mode;
        self
    }

    pub fn orientation(mut self, orientation: SegmentedOrientation) -> Self {
        self.orientation = orientation;
        self
    }

    pub fn length(mut self, length: Pixels) -> Self {
        self.length = length;
        self
    }

    pub fn thickness(mut self, thickness: Pixels) -> Self {
        self.thickness = thickness;
        self
    }

    pub fn icon_size(mut self, size: Pixels) -> Self {
        self.icon_size = size;
        self
    }

    pub fn font_size(mut self, size: Pixels) -> Self {
        self.font_size = size;
        self
    }

    pub fn keep_active(mut self, keep_active: bool) -> Self {
        self.keep_active = keep_active;
        self
    }

    pub fn on_select(mut self, handler: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(handler));
        self
    }
}

#[derive(IntoElement)]
pub struct SolariumTabBar(SolariumSegmentedControl);

impl SolariumTabBar {
    pub fn new(
        id: impl Into<ElementId>,
        items: Vec<SolariumSegmentItem>,
        selected_index: usize,
    ) -> Self {
        Self(
            SolariumSegmentedControl::new(id, items, selected_index)
                .composition_mode(CompositionMode::Floating),
        )
    }

    pub fn selected(mut self, index: usize) -> Self {
        self.0 = self.0.selected(index);
        self
    }

    pub fn dark(mut self, dark: bool) -> Self {
        self.0 = self.0.dark(dark);
        self
    }

    pub fn accent_color(mut self, color: Hsla) -> Self {
        self.0 = self.0.accent_color(color);
        self
    }

    pub fn active_color(mut self, color: Hsla) -> Self {
        self.0 = self.0.active_color(color);
        self
    }

    pub fn background_color(mut self, color: Hsla) -> Self {
        self.0 = self.0.background_color(color);
        self
    }

    pub fn tint(mut self, color: Hsla) -> Self {
        self.0 = self.0.tint(color);
        self
    }

    pub fn selection_color(mut self, color: Hsla) -> Self {
        self.0 = self.0.selection_color(color);
        self
    }

    pub fn glass_reflection(mut self, reflection: GlassReflection) -> Self {
        self.0 = self.0.glass_reflection(reflection);
        self
    }

    #[cfg(target_os = "macos")]
    pub fn edge_sample_reach(mut self, reach: f32) -> Self {
        self.0 = self.0.edge_sample_reach(reach);
        self
    }

    pub fn sizing(mut self, sizing: SegmentSizing) -> Self {
        self.0 = self.0.sizing(sizing);
        self
    }

    pub fn orientation(mut self, orientation: SegmentedOrientation) -> Self {
        self.0 = self.0.orientation(orientation);
        self
    }

    pub fn length(mut self, length: Pixels) -> Self {
        self.0 = self.0.length(length);
        self
    }

    pub fn thickness(mut self, thickness: Pixels) -> Self {
        self.0 = self.0.thickness(thickness);
        self
    }

    pub fn icon_size(mut self, size: Pixels) -> Self {
        self.0 = self.0.icon_size(size);
        self
    }

    pub fn font_size(mut self, size: Pixels) -> Self {
        self.0 = self.0.font_size(size);
        self
    }

    pub fn keep_active(mut self, keep_active: bool) -> Self {
        self.0 = self.0.keep_active(keep_active);
        self
    }

    pub fn on_select(mut self, handler: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.0 = self.0.on_select(handler);
        self
    }
}

impl RenderOnce for SolariumTabBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        self.0.render(window, cx)
    }
}

fn hsla_to_rgba_u8(color: Hsla) -> [u8; 4] {
    let c = gpui::Rgba::from(color);
    [
        (c.r.clamp(0.0, 1.0) * 255.0).round() as u8,
        (c.g.clamp(0.0, 1.0) * 255.0).round() as u8,
        (c.b.clamp(0.0, 1.0) * 255.0).round() as u8,
        (c.a.clamp(0.0, 1.0) * 255.0).round() as u8,
    ]
}

fn ensure_readable_active_color(mut color: Hsla, dark: bool) -> Hsla {
    let luminance = |c: Hsla| -> f32 {
        let rgba = gpui::Rgba::from(c);
        0.2126 * rgba.r + 0.7152 * rgba.g + 0.0722 * rgba.b
    };
    if dark {
        for _ in 0..12 {
            if luminance(color) >= 0.32 || color.l >= 0.82 {
                break;
            }
            color.l = (color.l + 0.04).min(0.82);
        }
    } else {
        for _ in 0..12 {
            if luminance(color) <= 0.50 || color.l <= 0.34 {
                break;
            }
            color.l = (color.l - 0.04).max(0.34);
        }
    }
    color
}

fn render_item_content(
    item: &SolariumSegmentItem,
    icon_size: Pixels,
    font_size: Pixels,
    font_weight: FontWeight,
    color: Hsla,
) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .text_color(color)
        .text_size(font_size)
        .font_weight(font_weight)
        .when_some(item.icon.clone(), |el, path| {
            el.child(svg().path(path).size(icon_size).text_color(color))
        })
        .when_some(item.label.clone(), |el, text| el.child(text))
}

impl RenderOnce for SolariumSegmentedControl {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let dark = self.dark_override.unwrap_or_else(|| {
            matches!(
                window.appearance(),
                WindowAppearance::Dark | WindowAppearance::VibrantDark
            )
        });
        let tuning = glass_lens::tuning(cx);
        let reduce_motion = glass_lens::reduce_motion_for(&tuning);
        let lens_enabled = glass_lens::is_glass_lens_enabled(&tuning);
        let count = self.items.len().max(1);
        let selected_index = self.selected_index.min(count - 1);

        let layout = SegmentLayout::compute(
            &self.items,
            self.sizing,
            self.orientation,
            f32::from(self.length),
            f32::from(self.thickness),
            f32::from(self.icon_size),
            f32::from(self.font_size),
            &tuning,
        );
        let total_w = layout.total_w;
        let total_h = layout.total_h;
        let cell_rects = layout.cell_rects(self.orientation);
        let disabled_mask: Vec<bool> = self.items.iter().map(|item| item.disabled).collect();

        let background_rgba = self.background_color_override.map(hsla_to_rgba_u8);
        let selection_rgba = self.selection_color_override.map(hsla_to_rgba_u8);
        let glass_reflection = self
            .glass_reflection_override
            .unwrap_or(tuning.glass_reflection);

        let use_native_floating = self.composition_mode == CompositionMode::Floating
            && lens_enabled
            && crate::if_solarium!({ glass_lens::is_floating_glass_available() }, { false });

        if use_native_floating {
            let host_id = lens_id_for(&self.id);
            let orientation = self.orientation;
            let icon_size = self.icon_size;
            let font_size = self.font_size;
            let keep_active = self.keep_active;
            let items_for_floating: Vec<FloatingSegmentedItem> = self
                .items
                .iter()
                .zip(&cell_rects)
                .map(|(item, rect)| FloatingSegmentedItem {
                    label: item.label.clone(),
                    icon_path: item.icon.clone(),
                    cell_rect: *rect,
                    disabled: item.disabled,
                })
                .collect();
            let raw_active_color: Hsla = self.active_color_override.unwrap_or_else(|| {
                if dark {
                    gpui::rgb(0x0a84ff).into()
                } else {
                    gpui::rgb(0x007aff).into()
                }
            });
            let active_color = ensure_readable_active_color(raw_active_color, dark);
            let active_rgba = hsla_to_rgba_u8(active_color);
            let on_select_native: Option<Rc<dyn Fn(usize) + 'static>> =
                self.on_select.map(|handler| {
                    let handle = window.window_handle();
                    let async_app = cx.to_async();
                    Rc::new(move |idx: usize| {
                        let mut async_app = async_app.clone();
                        let _ = async_app.update_window(handle, |_, window, cx| {
                            handler(idx, window, cx);
                        });
                    }) as Rc<dyn Fn(usize) + 'static>
                });

            let paint_layer = canvas(
                move |bounds, _window, _cx| bounds,
                move |bounds, _prepaint, window, cx| {
                    glass_lens::hide_glass_lens(window, host_id, cx);
                    let _ = glass_lens::sync_native_floating_segmented(
                        window,
                        glass_lens::NativeFloatingSegmentedConfig {
                            host_id,
                            bounds,
                            layout: layout.clone(),
                            orientation,
                            items: items_for_floating.clone(),
                            disabled_mask: disabled_mask.clone(),
                            selected_index,
                            icon_size: f32::from(icon_size),
                            font_size: f32::from(font_size),
                            tuning,
                            reduce_motion,
                            keep_active,
                            dark,
                            active_rgba: Some(active_rgba),
                            background_rgba,
                            selection_rgba,
                            glass_reflection,
                            on_select: on_select_native.clone(),
                        },
                        cx,
                    );
                },
            )
            .absolute()
            .size_full();

            return div()
                .id(self.id)
                .relative()
                .w(px(total_w))
                .h(px(total_h))
                .child(paint_layer);
        }

        let state: Entity<SegmentedMotionState> =
            window.use_keyed_state(self.id.clone(), cx, |_window, _cx| {
                SegmentedMotionState::new(selected_index, count)
            });

        let now = Instant::now();
        let frame = state.update(cx, |s, _cx| {
            s.layout = layout;
            s.sync_external(selected_index, &disabled_mask, &tuning, reduce_motion, now);
            s.tick(
                self.orientation,
                self.composition_mode,
                lens_enabled,
                &tuning,
                self.keep_active,
                reduce_motion,
                now,
            )
        });

        let owner_view = window.current_view();
        if frame.animating {
            window.request_animation_frame();
        }

        let host_id = lens_id_for(&self.id);
        let orientation = self.orientation;
        let composition_mode = self.composition_mode;
        let items_for_floating: Vec<FloatingSegmentedItem> = self
            .items
            .iter()
            .zip(&cell_rects)
            .map(|(item, rect)| FloatingSegmentedItem {
                label: item.label.clone(),
                icon_path: item.icon.clone(),
                cell_rect: *rect,
                disabled: item.disabled,
            })
            .collect();

        let state_down = state.clone();
        let state_hover_move = state.clone();
        let state_hover_leave = state.clone();
        let state_bounds = state.clone();
        let state_events = state.clone();
        let on_select_events = self.on_select.clone();
        let (is_pressing, hover_scales): (bool, Vec<f32>) = {
            let s = state.read(cx);
            (
                s.interaction.is_pressing(),
                s.hover_scales.iter().map(|sp| sp.value).collect(),
            )
        };

        let raw_active_color: Hsla = self.active_color_override.unwrap_or_else(|| {
            if dark {
                gpui::rgb(0x0a84ff).into()
            } else {
                gpui::rgb(0x007aff).into()
            }
        });
        let active_color = ensure_readable_active_color(raw_active_color, dark);
        let active_rgba = hsla_to_rgba_u8(active_color);
        let resting_color = if dark {
            hsla(0.0, 0.0, 1.0, 0.88)
        } else {
            hsla(0.0, 0.0, 0.0, 0.78)
        };
        let disabled_color = if dark {
            hsla(0.0, 0.0, 1.0, 0.32)
        } else {
            hsla(0.0, 0.0, 0.0, 0.30)
        };
        let track_bg = self.background_color_override.unwrap_or_else(|| {
            if dark {
                hsla(240.0 / 360.0, 0.05, 0.14, 0.94)
            } else {
                hsla(240.0 / 360.0, 0.06, 0.48, 0.12)
            }
        });
        let pill_bg = if let Some(mut custom) = self.selection_color_override {
            custom.a *= frame.material_alpha;
            custom
        } else if dark {
            hsla(240.0 / 360.0, 0.04, 0.27, 0.94 * frame.material_alpha)
        } else {
            hsla(0.0, 0.0, 1.0, 0.94 * frame.material_alpha)
        };

        let icon_size = self.icon_size;
        let font_size = self.font_size;
        let lens_visible = lens_enabled && frame.bloom > 0.02;

        let paint_layer = canvas(
            move |bounds, _window, cx| {
                state_bounds.update(cx, |s, _cx| {
                    s.bounds = Some(bounds);
                });
                bounds
            },
            move |bounds, _prepaint, window, cx| {
                glass_lens::hide_glass_lens(window, host_id, cx);
                let _ = glass_lens::paint_floating_segmented(
                    window,
                    FloatingSegmentedParams {
                        host_id,
                        show_native_body: composition_mode == CompositionMode::Floating,
                        bounds,
                        indicator_rect: frame.indicator_rect,
                        selected_index,
                        bloom: frame.bloom,
                        floating_scale: frame.floating_scale,
                        displacement_progress: frame.displacement_progress,
                        lens_height_progress: frame.lens_height_progress,
                        material_alpha: frame.material_alpha,
                        glow_alpha: frame.glow_alpha,
                        glow_radius_scale: tuning.segmented_glow_radius_scale,
                        glow_hdr_boost: tuning.segmented_glow_hdr_boost,
                        glow_point: frame.glow_point,
                        body_stretch_x: if composition_mode == CompositionMode::Floating {
                            frame.body_stretch_x
                        } else {
                            0.0
                        },
                        body_stretch_y: if composition_mode == CompositionMode::Floating {
                            frame.body_stretch_y
                        } else {
                            0.0
                        },
                        body_stretch_intensity: tuning.segmented_body_stretch_intensity,
                        body_stretch_squash: tuning.segmented_body_stretch_squash,
                        body_stretch_drift: tuning.segmented_body_stretch_drift,
                        items: items_for_floating.clone(),
                        icon_size: f32::from(icon_size),
                        font_size: f32::from(font_size),
                        lens_settings: tuning.segmented_lens,
                        lens_enabled,
                        dark,
                        active_rgba: Some(active_rgba),
                        background_rgba,
                        selection_rgba,
                        selection_darken: if dark {
                            tuning.segmented_selection_darken_dark
                        } else {
                            tuning.segmented_selection_darken_light
                        },
                        glass_reflection,
                    },
                    cx,
                );

                if is_pressing {
                    let move_state = state_events.clone();
                    let move_on_select = on_select_events.clone();
                    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                        if phase != DispatchPhase::Bubble
                            || !move_state.read(cx).interaction.is_pressing()
                        {
                            return;
                        }
                        let local = point(
                            event.position.x - bounds.origin.x,
                            event.position.y - bounds.origin.y,
                        );
                        let tuning = glass_lens::tuning(cx);
                        let reduce_motion = glass_lens::reduce_motion_for(&tuning);
                        if event.pressed_button == Some(MouseButton::Left) {
                            let crossed = move_state.update(cx, |s, cx| {
                                let crossed = s.update_drag(
                                    local,
                                    orientation,
                                    composition_mode,
                                    &tuning,
                                    reduce_motion,
                                    Instant::now(),
                                );
                                cx.notify();
                                crossed
                            });
                            if crossed && tuning.haptics {
                                glass_lens::perform_alignment_haptic();
                            }
                            cx.notify(owner_view);
                        } else {
                            let changed = move_state.update(cx, |s, cx| {
                                let changed = s.end_press(
                                    local,
                                    orientation,
                                    &tuning,
                                    reduce_motion,
                                    Instant::now(),
                                );
                                cx.notify();
                                changed
                            });
                            if let Some(idx) = changed
                                && let Some(ref handler) = move_on_select
                            {
                                handler(idx, window, cx);
                            }
                            cx.notify(owner_view);
                        }
                    });

                    let up_state = state_events.clone();
                    let up_on_select = on_select_events.clone();
                    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                        if phase != DispatchPhase::Bubble
                            || event.button != MouseButton::Left
                            || !up_state.read(cx).interaction.is_pressing()
                        {
                            return;
                        }
                        let local = point(
                            event.position.x - bounds.origin.x,
                            event.position.y - bounds.origin.y,
                        );
                        let tuning = glass_lens::tuning(cx);
                        let reduce_motion = glass_lens::reduce_motion_for(&tuning);
                        let changed = up_state.update(cx, |s, cx| {
                            let changed = s.end_press(
                                local,
                                orientation,
                                &tuning,
                                reduce_motion,
                                Instant::now(),
                            );
                            cx.notify();
                            changed
                        });
                        if let Some(idx) = changed
                            && let Some(ref handler) = up_on_select
                        {
                            handler(idx, window, cx);
                        }
                        cx.notify(owner_view);
                    });
                }
            },
        )
        .absolute()
        .size_full();

        let mut root = div()
            .id(self.id)
            .relative()
            .w(px(total_w))
            .h(px(total_h))
            .on_hover(move |hovered, _window, cx| {
                if !hovered {
                    state_hover_leave.update(cx, |s, cx| {
                        if s.hovered_index.take().is_some() {
                            cx.notify();
                        }
                    });
                }
            })
            .on_mouse_move(move |event: &MouseMoveEvent, _window, cx| {
                if state_hover_move.read(cx).interaction.is_pressing() {
                    return;
                }
                let bounds = state_hover_move.read(cx).bounds.unwrap_or_default();
                let local = point(
                    event.position.x - bounds.origin.x,
                    event.position.y - bounds.origin.y,
                );
                let main = match orientation {
                    SegmentedOrientation::Horizontal => f32::from(local.x),
                    SegmentedOrientation::Vertical => f32::from(local.y),
                };
                let idx = state_hover_move.read(cx).index_for_main_coord(main);
                let next = (!state_hover_move.read(cx).is_disabled(idx)).then_some(idx);
                if state_hover_move.read(cx).hovered_index != next {
                    state_hover_move.update(cx, |s, cx| {
                        s.hovered_index = next;
                        cx.notify();
                    });
                }
            })
            .on_mouse_down(
                MouseButton::Left,
                move |event: &MouseDownEvent, _window, cx| {
                    let bounds = state_down.read(cx).bounds.unwrap_or_default();
                    let local = point(
                        event.position.x - bounds.origin.x,
                        event.position.y - bounds.origin.y,
                    );
                    let main = match orientation {
                        SegmentedOrientation::Horizontal => f32::from(local.x),
                        SegmentedOrientation::Vertical => f32::from(local.y),
                    };
                    let tuning = glass_lens::tuning(cx);
                    let reduce_motion = glass_lens::reduce_motion_for(&tuning);
                    let hit_idx = state_down.read(cx).index_for_main_coord(main);
                    if state_down.read(cx).is_disabled(hit_idx) {
                        return;
                    }
                    state_down.update(cx, |s, cx| {
                        s.begin_press(local, orientation, &tuning, reduce_motion, Instant::now());
                        cx.notify();
                    });
                    cx.notify(owner_view);
                },
            );

        let use_gpui_track = composition_mode == CompositionMode::Integrated
            || !lens_enabled
            || cfg!(not(target_os = "macos"));
        let show_tab_bar_rim = composition_mode == CompositionMode::Floating && use_gpui_track;

        if use_gpui_track {
            let ind_x = f32::from(frame.indicator_rect.origin.x);
            let ind_y = f32::from(frame.indicator_rect.origin.y);
            let ind_w = f32::from(frame.indicator_rect.size.width);
            let ind_h = f32::from(frame.indicator_rect.size.height);

            let mut track = div()
                .absolute()
                .inset_0()
                .rounded_full()
                .overflow_hidden()
                .bg(track_bg);

            let item_color = |i: usize, disabled: bool, allow_active: bool| -> Hsla {
                if disabled {
                    disabled_color
                } else if allow_active && i == selected_index {
                    active_color
                } else {
                    let hover_t = ((hover_scales.get(i).copied().unwrap_or(1.0) - 1.0) / 0.05)
                        .clamp(0.0, 1.0);
                    let mut c = resting_color;
                    c.a = (c.a + (1.0 - c.a) * hover_t * 0.85).clamp(0.0, 1.0);
                    c
                }
            };

            let pill_quad = canvas(
                move |bounds, _window, _cx| bounds,
                move |bounds, _prepaint, window, _cx| {
                    if pill_bg.a > 0.005 {
                        let pill_bounds = Bounds {
                            origin: point(bounds.origin.x + px(ind_x), bounds.origin.y + px(ind_y)),
                            size: size(px(ind_w), px(ind_h)),
                        };
                        let pill_r = gpui::Corners::all(px(ind_w.min(ind_h) * 0.5));
                        window.paint_quad(gpui::fill(pill_bounds, pill_bg).corner_radii(pill_r));
                    }
                },
            )
            .absolute()
            .size_full();

            if lens_visible && cfg!(target_os = "macos") {
                track = track.child(pill_quad);

                let clip_rects: [(f32, f32, f32, f32); 2] = match orientation {
                    SegmentedOrientation::Horizontal => {
                        let left_w = ind_x.clamp(0.0, total_w).round();
                        let right_x = (ind_x + ind_w).clamp(0.0, total_w).round();
                        [
                            (0.0, 0.0, left_w, total_h),
                            (right_x, 0.0, (total_w - right_x).max(0.0), total_h),
                        ]
                    }
                    SegmentedOrientation::Vertical => {
                        let top_h = ind_y.clamp(0.0, total_h).round();
                        let bottom_y = (ind_y + ind_h).clamp(0.0, total_h).round();
                        [
                            (0.0, 0.0, total_w, top_h),
                            (0.0, bottom_y, total_w, (total_h - bottom_y).max(0.0)),
                        ]
                    }
                };
                for (cx_o, cy_o, cw, ch) in clip_rects {
                    if cw > 0.5 && ch > 0.5 {
                        let mut clip = div()
                            .absolute()
                            .left(px(cx_o))
                            .top(px(cy_o))
                            .w(px(cw))
                            .h(px(ch))
                            .overflow_hidden();
                        for (i, (item, rect)) in self.items.iter().zip(&cell_rects).enumerate() {
                            clip = clip.child(
                                div()
                                    .absolute()
                                    .left(rect.origin.x - px(cx_o))
                                    .top(rect.origin.y - px(cy_o))
                                    .w(rect.size.width)
                                    .h(rect.size.height)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(render_item_content(
                                        item,
                                        icon_size,
                                        font_size,
                                        FontWeight::MEDIUM,
                                        item_color(i, item.disabled, false),
                                    )),
                            );
                        }
                        track = track.child(clip);
                    }
                }
            } else {
                for (i, (item, rect)) in self.items.iter().zip(&cell_rects).enumerate() {
                    let color = item_color(i, item.disabled, false);
                    track = track.child(
                        div()
                            .absolute()
                            .left(rect.origin.x)
                            .top(rect.origin.y)
                            .w(rect.size.width)
                            .h(rect.size.height)
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(render_item_content(
                                item,
                                icon_size,
                                font_size,
                                FontWeight::MEDIUM,
                                color,
                            )),
                    );
                }

                track = track.child(pill_quad);

                let mut selection_clip = div()
                    .absolute()
                    .left(px(ind_x))
                    .top(px(ind_y))
                    .w(px(ind_w))
                    .h(px(ind_h))
                    .rounded_full()
                    .overflow_hidden();
                for (item, rect) in self.items.iter().zip(&cell_rects) {
                    let color = if item.disabled {
                        disabled_color
                    } else {
                        active_color
                    };
                    let weight = if item.disabled {
                        FontWeight::MEDIUM
                    } else {
                        FontWeight::SEMIBOLD
                    };
                    selection_clip = selection_clip.child(
                        div()
                            .absolute()
                            .left(rect.origin.x - px(ind_x))
                            .top(rect.origin.y - px(ind_y))
                            .w(rect.size.width)
                            .h(rect.size.height)
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(render_item_content(
                                item, icon_size, font_size, weight, color,
                            )),
                    );
                }
                track = track.child(selection_clip);
            }

            if show_tab_bar_rim {
                let mut rim_color = track_bg;
                rim_color.l = (rim_color.l + if dark { 0.07 } else { 0.06 }).clamp(0.0, 1.0);
                rim_color.a = if dark { 0.94 } else { 0.24 };
                let rim_r = px(total_w.min(total_h) * 0.5);
                track = track.child(
                    canvas(
                        move |bounds, _window, _cx| bounds,
                        move |bounds, _prepaint, window, _cx| {
                            window.paint_quad(gpui::quad(
                                bounds,
                                gpui::Corners::all(rim_r),
                                gpui::transparent_black(),
                                gpui::Edges::all(px(1.0)),
                                rim_color,
                                gpui::BorderStyle::Solid,
                            ));
                        },
                    )
                    .absolute()
                    .size_full(),
                );
            }

            root = root.child(track);
        }

        root.child(paint_layer)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn segmented_tap_commits_target_index_without_drag_haptic() {
        let tuning = GlassControlsTuning::default();
        let mut state = SegmentedMotionState::new(0, 3);
        state.layout =
            SegmentLayout::equal(3, SegmentedOrientation::Horizontal, 300.0, 40.0, &tuning);
        let t0 = Instant::now();
        state.begin_press(
            point(px(220.0), px(20.0)),
            SegmentedOrientation::Horizontal,
            &tuning,
            false,
            t0,
        );
        let crossed = state.update_drag(
            point(px(221.0), px(20.0)),
            SegmentedOrientation::Horizontal,
            CompositionMode::Integrated,
            &tuning,
            false,
            t0 + Duration::from_millis(16),
        );
        assert!(
            !crossed,
            "small press jitter below slop must not fire drag haptic"
        );
        let changed = state.end_press(
            point(px(221.0), px(20.0)),
            SegmentedOrientation::Horizontal,
            &tuning,
            false,
            t0 + Duration::from_millis(32),
        );
        assert_eq!(changed, Some(2));
        assert_eq!(state.selected_index, 2);
    }

    #[test]
    fn segmented_drag_fires_haptic_only_on_segment_crossing_and_rubber_bands() {
        let tuning = GlassControlsTuning::default();
        let mut state = SegmentedMotionState::new(0, 3);
        state.layout =
            SegmentLayout::equal(3, SegmentedOrientation::Horizontal, 300.0, 40.0, &tuning);
        let t0 = Instant::now();
        state.begin_press(
            point(px(50.0), px(20.0)),
            SegmentedOrientation::Horizontal,
            &tuning,
            false,
            t0,
        );

        let crossed_1 = state.update_drag(
            point(px(150.0), px(20.0)),
            SegmentedOrientation::Horizontal,
            CompositionMode::Floating,
            &tuning,
            false,
            t0 + Duration::from_millis(16),
        );
        assert!(crossed_1, "dragging into segment 1 should signal haptic");

        let crossed_same = state.update_drag(
            point(px(155.0), px(20.0)),
            SegmentedOrientation::Horizontal,
            CompositionMode::Floating,
            &tuning,
            false,
            t0 + Duration::from_millis(32),
        );
        assert!(
            !crossed_same,
            "staying in segment 1 must not re-fire haptic"
        );

        let _ = state.update_drag(
            point(px(400.0), px(20.0)),
            SegmentedOrientation::Horizontal,
            CompositionMode::Floating,
            &tuning,
            false,
            t0 + Duration::from_millis(48),
        );
        assert!(
            state.overshoot_raw > 0.0,
            "dragging past last segment should rubber-band"
        );

        let changed = state.end_press(
            point(px(400.0), px(20.0)),
            SegmentedOrientation::Horizontal,
            &tuning,
            false,
            t0 + Duration::from_millis(64),
        );
        assert_eq!(changed, Some(2));
    }
}
