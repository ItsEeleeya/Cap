use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use gpui::{Bounds, ElementId, Pixels, point, px, size};

use crate::platform::glass_lens::{self, GlassControlsTuning};

static SOLARIUM_DEFAULT: AtomicBool = AtomicBool::new(false);

pub fn set_solarium_default(enabled: bool) {
    SOLARIUM_DEFAULT.store(enabled, Ordering::Relaxed);
}

pub fn solarium_default() -> bool {
    glass_lens::is_solarium_os() && SOLARIUM_DEFAULT.load(Ordering::Relaxed)
}

#[derive(Clone, Copy, Debug)]
pub struct Curve {
    x1: f64,
    y1: f64,
    x2: f64,
    y2: f64,
}

impl Curve {
    pub const LINEAR: Self = Self {
        x1: 0.0,
        y1: 0.0,
        x2: 1.0,
        y2: 1.0,
    };
    pub const EASE: Self = Self {
        x1: 0.25,
        y1: 0.1,
        x2: 0.25,
        y2: 1.0,
    };
    pub const EASE_OUT: Self = Self {
        x1: 0.0,
        y1: 0.0,
        x2: 0.58,
        y2: 1.0,
    };
    pub const EASE_IN: Self = Self {
        x1: 0.42,
        y1: 0.0,
        x2: 1.0,
        y2: 1.0,
    };
    pub const EASE_IN_CUBIC: Self = Self {
        x1: 0.55,
        y1: 0.055,
        x2: 0.675,
        y2: 0.19,
    };
    pub const EASE_OUT_CUBIC: Self = Self {
        x1: 0.215,
        y1: 0.61,
        x2: 0.355,
        y2: 1.0,
    };
    pub const EASE_IN_OUT_CUBIC: Self = Self {
        x1: 0.645,
        y1: 0.045,
        x2: 0.355,
        y2: 1.0,
    };
    pub const EASE_IN_OUT_QUAD: Self = Self {
        x1: 0.455,
        y1: 0.03,
        x2: 0.515,
        y2: 0.955,
    };
    pub const EASE_OUT_BACK: Self = Self {
        x1: 0.175,
        y1: 0.885,
        x2: 0.32,
        y2: 1.275,
    };

    fn bezier(a1: f64, a2: f64, t: f64) -> f64 {
        let c = 3.0 * a1;
        let b = 3.0 * (a2 - a1) - c;
        let a = 1.0 - c - b;
        ((a * t + b) * t + c) * t
    }

    fn slope(a1: f64, a2: f64, t: f64) -> f64 {
        let c = 3.0 * a1;
        let b = 3.0 * (a2 - a1) - c;
        let a = 1.0 - c - b;
        (3.0 * a * t + 2.0 * b) * t + c
    }

    pub fn eval(self, t: f32) -> f32 {
        let t = f64::from(t.clamp(0.0, 1.0));
        if (self.x1 - self.y1).abs() < 1e-9 && (self.x2 - self.y2).abs() < 1e-9 {
            return t as f32;
        }
        let mut u = t;
        for _ in 0..8 {
            let x = Self::bezier(self.x1, self.x2, u) - t;
            if x.abs() < 1e-6 {
                break;
            }
            let d = Self::slope(self.x1, self.x2, u);
            if d.abs() < 1e-6 {
                break;
            }
            u -= x / d;
        }
        if !(0.0..=1.0).contains(&u) {
            u = t;
        }
        Self::bezier(self.y1, self.y2, u) as f32
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Spring1D {
    pub value: f32,
    pub velocity: f32,
    pub target: f32,
    stiffness: f32,
    damping: f32,
    active: bool,
}

impl Spring1D {
    pub fn from_response_bounce(initial: f32, response_secs: f32, bounce: f32) -> Self {
        let mut spring = Self {
            value: initial,
            velocity: 0.0,
            target: initial,
            stiffness: 0.0,
            damping: 0.0,
            active: false,
        };
        spring.set_response_bounce(response_secs, bounce);
        spring
    }

    pub fn set_response_bounce(&mut self, response_secs: f32, bounce: f32) {
        let response = response_secs.max(0.04);
        let omega = std::f32::consts::TAU / response;
        let bounce = bounce.clamp(-0.95, 0.95);
        let zeta = if bounce >= 0.0 {
            1.0 - bounce
        } else {
            1.0 / (1.0 + bounce)
        };
        self.stiffness = omega * omega;
        self.damping = 2.0 * zeta * omega;
    }

    pub fn jump(&mut self, next: f32) {
        self.value = next;
        self.target = next;
        self.velocity = 0.0;
        self.active = false;
    }

    pub fn animate_to(&mut self, target: f32, response_secs: f32, bounce: f32) {
        self.target = target;
        self.set_response_bounce(response_secs, bounce);
        if self.is_settled_with(0.001) {
            self.jump(target);
        } else {
            self.active = true;
        }
    }

    pub fn step(&mut self, dt: f32, tolerance: f32) -> bool {
        if !self.active && self.is_settled_with(tolerance) {
            return false;
        }
        let dt = dt.clamp(0.0, 0.05);
        if dt <= 1e-6 {
            return !self.is_settled_with(tolerance);
        }
        let max_sub_step = 1.0 / 240.0;
        let steps = ((dt / max_sub_step).ceil() as usize).clamp(1, 16);
        let h = dt / steps as f32;
        for _ in 0..steps {
            let accel = -self.stiffness * (self.value - self.target) - self.damping * self.velocity;
            self.velocity += accel * h;
            self.value += self.velocity * h;
        }
        if self.is_settled_with(tolerance) {
            self.jump(self.target);
            false
        } else {
            self.active = true;
            true
        }
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    fn is_settled_with(&self, tolerance: f32) -> bool {
        (self.value - self.target).abs() <= tolerance && self.velocity.abs() <= tolerance * 10.0
    }
}

pub fn lens_id_for(id: &ElementId) -> u64 {
    let mut hasher = DefaultHasher::new();
    id.hash(&mut hasher);
    hasher.finish()
}

pub fn rubber_band_offset(overshoot: f32, max_band: f32, resistance: f32) -> f32 {
    if overshoot == 0.0 || max_band <= 0.0 || resistance <= 0.0 {
        return 0.0;
    }
    let sign = if overshoot < 0.0 { -1.0 } else { 1.0 };
    sign * max_band * (1.0 - 1.0 / (1.0 + resistance * (overshoot.abs() / max_band)))
}

pub fn flex_stretch_amount(band_offset: f32, max_band: f32, flex_stretch: f32, bloom: f32) -> f32 {
    if max_band <= 0.0 || flex_stretch <= 0.0 {
        return 0.0;
    }
    (band_offset.abs() / max_band).clamp(0.0, 1.0) * flex_stretch * bloom
}

pub fn jelly_scales_axes(
    velocity: f32,
    max_distortion: f32,
    velocity_scale: f32,
    main_axis: f32,
    cross_axis: f32,
) -> (f32, f32) {
    let speed = velocity.abs();
    if !speed.is_finite() || speed < 1e-4 {
        return (1.0, 1.0);
    }
    let factor = (speed / velocity_scale.max(0.05)).tanh() * max_distortion.clamp(0.0, 1.0);
    let scale_x = (1.0 + factor * main_axis.clamp(-0.80, 0.80)).clamp(0.55, 1.60);
    let scale_y = (1.0 - factor * cross_axis.clamp(-0.80, 0.80)).clamp(0.55, 1.60);
    (scale_x, scale_y)
}

pub fn jelly_scales(velocity: f32, max_distortion: f32, velocity_scale: f32) -> (f32, f32) {
    jelly_scales_axes(velocity, max_distortion, velocity_scale, 0.34, 0.28)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IndicatorJellyPhysics {
    pub enabled: bool,
    pub travel_stretch: f32,
    pub travel_stretch_duration: f32,
    pub travel_stretch_bounce: f32,
    pub travel_stretch_hold: f32,
    pub travel_stretch_relax_duration: f32,
    pub travel_thinning: f32,
    pub travel_flatten: f32,
    pub travel_flatten_duration: f32,
    pub travel_flatten_hold: f32,
    pub travel_flatten_relax_duration: f32,
    pub trailing_duration: f32,
    pub trailing_bounce: f32,
    pub squish_anchor: f32,
    pub compression_bulge: f32,
    pub max_compression: f32,
    pub drag_trailing_duration: f32,
    pub max_drag_stretch: f32,
    pub drag_thinning: f32,
}

impl IndicatorJellyPhysics {
    pub const NATIVE: Self = Self {
        enabled: true,
        travel_stretch: 0.19,
        travel_stretch_duration: 0.410,
        travel_stretch_bounce: 0.15,
        travel_stretch_hold: 0.120,
        travel_stretch_relax_duration: 0.325,
        travel_thinning: 0.55,
        travel_flatten: 0.04,
        travel_flatten_duration: 0.350,
        travel_flatten_hold: 0.280,
        travel_flatten_relax_duration: 0.200,
        trailing_duration: 0.660,
        trailing_bounce: 0.31,
        squish_anchor: 0.95,
        compression_bulge: 1.15,
        max_compression: 0.40,
        drag_trailing_duration: 0.140,
        max_drag_stretch: 0.12,
        drag_thinning: 0.65,
    };

    pub fn from_tuning(tuning: &GlassControlsTuning) -> Self {
        let scale = tuning.segmented_jelly_distortion.clamp(0.0, 2.0);
        Self {
            enabled: tuning.elastic_physics && scale > 1e-4,
            travel_stretch: tuning.segmented_jelly_travel_pulse.max(0.0) * scale,
            travel_stretch_duration: tuning.segmented_jelly_launch_secs.max(0.04),
            travel_stretch_hold: tuning.segmented_jelly_hold_secs.max(0.0),
            travel_thinning: tuning.segmented_jelly_cross_axis.clamp(0.0, 2.0),
            travel_flatten: Self::NATIVE.travel_flatten * scale,
            trailing_duration: tuning.segmented_jelly_response.max(0.06),
            trailing_bounce: tuning.segmented_jelly_bounce.clamp(-0.95, 0.95),
            compression_bulge: tuning.segmented_jelly_landing_kick.max(0.0),
            max_compression: (Self::NATIVE.max_compression * scale).clamp(0.0, 0.9),
            drag_trailing_duration: tuning.segmented_jelly_velocity_scale.clamp(0.03, 1.0),
            max_drag_stretch: tuning.segmented_jelly_main_axis.max(0.0) * scale,
            ..Self::NATIVE
        }
    }
}

impl Default for IndicatorJellyPhysics {
    fn default() -> Self {
        Self::NATIVE
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IndicatorJelly {
    pub scale_x: f32,
    pub scale_y: f32,
    pub offset_x: f32,
}

impl IndicatorJelly {
    pub const IDENTITY: Self = Self {
        scale_x: 1.0,
        scale_y: 1.0,
        offset_x: 0.0,
    };

    fn soft_limit(x: f32, cap: f32) -> f32 {
        if cap <= 0.0 {
            return 0.0;
        }
        let e = (-2.0 * x / cap).exp();
        cap * (1.0 - e) / (1.0 + e)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn resolve(
        lead_cells: f32,
        trail_cells: f32,
        item_count: usize,
        travel_direction: f32,
        dragging: bool,
        stretch: f32,
        flatten: f32,
        drag_deformation: Option<f32>,
        physics: &IndicatorJellyPhysics,
    ) -> Self {
        if !physics.enabled
            || item_count < 2
            || !lead_cells.is_finite()
            || !trail_cells.is_finite()
            || !stretch.is_finite()
            || !flatten.is_finite()
            || drag_deformation.is_some_and(|u| !u.is_finite())
        {
            return Self::IDENTITY;
        }

        let separation = lead_cells - trail_cells;
        let mut right = stretch.max(0.0);
        let mut left = stretch.min(0.0);
        let mut scale_y = 1.0 - physics.travel_thinning * stretch.abs() - flatten;

        let apply_drag = |u: f32, left: &mut f32, right: &mut f32, scale_y: &mut f32| {
            if u >= 0.0 {
                let dx = Self::soft_limit(u, physics.max_drag_stretch);
                *left -= dx * 0.5;
                *right += dx * 0.5;
                *scale_y -= physics.drag_thinning * dx;
            } else {
                let squish = Self::soft_limit(-u, 0.13);
                *left += squish * 0.5;
                *right -= squish * 0.5;
                *scale_y += 1.55 * squish;
            }
        };

        if dragging {
            if let Some(u) = drag_deformation {
                apply_drag(u, &mut left, &mut right, &mut scale_y);
            } else {
                let lag = Self::soft_limit(separation.abs(), physics.max_drag_stretch);
                if separation >= 0.0 {
                    left -= lag;
                } else {
                    right += lag;
                }
                scale_y -= physics.drag_thinning * lag;
            }
        } else {
            let direction = if travel_direction >= 0.0 { 1.0 } else { -1.0 };
            let overshoot = -separation * direction;
            if overshoot > 0.0 {
                let squish = overshoot.min(physics.max_compression);
                let anchor = physics.squish_anchor.clamp(0.0, 1.0);
                let trailing = squish * (1.0 + anchor) * 0.5;
                let leading = squish * (1.0 - anchor) * 0.5;
                if direction > 0.0 {
                    left += trailing;
                    right -= leading;
                } else {
                    right -= trailing;
                    left += leading;
                }
                scale_y *= 1.0 + physics.compression_bulge * squish;
            }

            if let Some(u) = drag_deformation
                && u.abs() > 1e-6
            {
                apply_drag(u, &mut left, &mut right, &mut scale_y);
            }

            let max_index = (item_count - 1) as f32;
            if direction > 0.0 {
                let past = (lead_cells - max_index) + right;
                if past > 0.0 {
                    right -= past;
                }
            } else {
                let past = -lead_cells - left;
                if past > 0.0 {
                    left += past;
                }
            }
        }

        Self {
            scale_x: (1.0 + right - left).max(0.05),
            scale_y: scale_y.max(0.05),
            offset_x: (right + left) * 0.5,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct DragJellyOscillator {
    u: f32,
    ud: f32,
    v_smooth: f32,
    speed_avg: f32,
    last_lead: f32,
    primed: bool,
}

impl DragJellyOscillator {
    const TAU_IN: f32 = 0.035;
    const OMEGA: f32 = 26.0;
    const ZETA: f32 = 0.36;
    const OMEGA2: f32 = Self::OMEGA * Self::OMEGA;
    const TWO_ZETA_OMEGA: f32 = 2.0 * Self::ZETA * Self::OMEGA;
    const GAIN: f32 = 0.014;
    const MAX_SUB_STEP: f32 = 1.0 / 120.0;

    fn value(&self) -> f32 {
        self.u
    }

    fn is_active(&self) -> bool {
        self.u.abs() >= 2e-4
            || self.ud.abs() >= 2e-3
            || self.v_smooth.abs() >= 1e-3
            || self.speed_avg >= 1e-3
    }

    fn prime(&mut self, lead_cells: f32) {
        self.last_lead = lead_cells;
        self.primed = true;
    }

    fn advance(&mut self, dt: f32, lead_cells: f32, dragging: bool, tau_hp: f32) {
        if !self.primed {
            self.prime(lead_cells);
            return;
        }
        if dt <= 1e-6 {
            return;
        }
        let dt = dt.clamp(0.0, 0.05);
        let v_cells = if dragging {
            (lead_cells - self.last_lead) / dt
        } else {
            0.0
        };
        self.last_lead = lead_cells;

        let clamped_tau_hp = tau_hp.clamp(0.03, 1.0);
        let steps = ((dt / Self::MAX_SUB_STEP).ceil() as usize).clamp(1, 8);
        let h = dt / steps as f32;
        let alpha_in = 1.0 - (-h / Self::TAU_IN).exp();
        let alpha_hp = 1.0 - (-h / clamped_tau_hp).exp();

        for _ in 0..steps {
            self.v_smooth += alpha_in * (v_cells - self.v_smooth);
            let speed = self.v_smooth.abs();
            self.speed_avg += alpha_hp * (speed - self.speed_avg);
            let target = Self::GAIN * (speed - self.speed_avg);
            let accel = Self::OMEGA2 * (target - self.u) - Self::TWO_ZETA_OMEGA * self.ud;
            self.ud += accel * h;
            self.u += self.ud * h;
        }

        if !self.is_active() {
            self.u = 0.0;
            self.ud = 0.0;
            self.v_smooth = 0.0;
            self.speed_avg = 0.0;
            if !dragging {
                self.primed = false;
            }
        }
    }

    fn reset(&mut self) {
        self.u = 0.0;
        self.ud = 0.0;
        self.v_smooth = 0.0;
        self.speed_avg = 0.0;
        self.primed = false;
    }
}

pub struct IndicatorJellyState {
    trail: Spring1D,
    stretch: Spring1D,
    flatten: Spring1D,
    drag_osc: DragJellyOscillator,
    stretch_relax_at: Option<Instant>,
    flatten_relax_at: Option<Instant>,
    direction: f32,
    pending_direction: Option<f32>,
    last_target: f32,
    was_dragging: bool,
}

impl IndicatorJellyState {
    const SETTLE_TOLERANCE: f32 = 5e-4;

    pub fn new(initial_cells: f32) -> Self {
        Self {
            trail: Spring1D::from_response_bounce(
                initial_cells,
                IndicatorJellyPhysics::NATIVE.trailing_duration,
                IndicatorJellyPhysics::NATIVE.trailing_bounce,
            ),
            stretch: Spring1D::from_response_bounce(0.0, 0.410, 0.15),
            flatten: Spring1D::from_response_bounce(0.0, 0.350, 0.0),
            drag_osc: DragJellyOscillator::default(),
            stretch_relax_at: None,
            flatten_relax_at: None,
            direction: 1.0,
            pending_direction: None,
            last_target: initial_cells,
            was_dragging: false,
        }
    }

    pub fn snap(&mut self, target_cells: f32) {
        self.trail.jump(target_cells);
        self.stretch.jump(0.0);
        self.flatten.jump(0.0);
        self.drag_osc.reset();
        self.stretch_relax_at = None;
        self.flatten_relax_at = None;
        self.pending_direction = None;
        self.last_target = target_cells;
        self.was_dragging = false;
    }

    fn latch_direction(&mut self, lead_cells: f32, next: f32) {
        if (next - self.direction).abs() < 1e-6 {
            self.pending_direction = None;
            return;
        }
        if (lead_cells - self.trail.value) * next >= 0.0 {
            self.direction = next;
            self.pending_direction = None;
        } else {
            self.pending_direction = Some(next);
        }
    }

    pub fn is_animating(&self) -> bool {
        self.trail.is_active()
            || self.stretch.is_active()
            || self.flatten.is_active()
            || self.drag_osc.is_active()
            || self.stretch_relax_at.is_some()
            || self.flatten_relax_at.is_some()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn step(
        &mut self,
        target_cells: f32,
        lead_cells: f32,
        item_count: usize,
        dragging: bool,
        physics: &IndicatorJellyPhysics,
        dt: f32,
        now: Instant,
    ) -> IndicatorJelly {
        if !physics.enabled {
            self.snap(target_cells);
            return IndicatorJelly::IDENTITY;
        }

        let started_drag = dragging && !self.was_dragging;
        let released = self.was_dragging && !dragging;
        let target_changed = (target_cells - self.last_target).abs() > 1e-5;
        self.was_dragging = dragging;
        self.last_target = target_cells;

        if started_drag {
            self.stretch
                .animate_to(0.0, physics.travel_stretch_relax_duration, 0.0);
            self.flatten
                .animate_to(0.0, physics.travel_flatten_relax_duration, 0.0);
            self.stretch_relax_at = None;
            self.flatten_relax_at = None;
            self.drag_osc.prime(lead_cells);
        }

        if dragging {
            self.trail.jump(lead_cells);
            self.drag_osc
                .advance(dt, lead_cells, true, physics.drag_trailing_duration);
        } else {
            if self.drag_osc.is_active() || released {
                self.drag_osc
                    .advance(dt, lead_cells, false, physics.drag_trailing_duration);
            }

            if released {
                self.trail.jump(lead_cells);
                let delta = target_cells - self.trail.value;
                if delta.abs() > 1e-6 {
                    self.latch_direction(lead_cells, delta.signum());
                    self.trail.animate_to(
                        target_cells,
                        physics.trailing_duration,
                        physics.trailing_bounce,
                    );
                }
            } else if target_changed {
                let heading_delta = target_cells - lead_cells;
                if heading_delta.abs() > 1e-6 {
                    let heading = heading_delta.signum();
                    self.stretch.animate_to(
                        heading * physics.travel_stretch,
                        physics.travel_stretch_duration,
                        physics.travel_stretch_bounce,
                    );
                    self.flatten.animate_to(
                        physics.travel_flatten,
                        physics.travel_flatten_duration,
                        0.0,
                    );
                    self.stretch_relax_at = Some(
                        now + std::time::Duration::from_secs_f32(
                            physics.travel_stretch_hold.max(0.0),
                        ),
                    );
                    self.flatten_relax_at = Some(
                        now + std::time::Duration::from_secs_f32(
                            physics.travel_flatten_hold.max(0.0),
                        ),
                    );
                }
                let delta = target_cells - self.trail.value;
                if delta.abs() > 1e-6 {
                    self.latch_direction(lead_cells, delta.signum());
                }
                self.trail.animate_to(
                    target_cells,
                    physics.trailing_duration,
                    physics.trailing_bounce,
                );
            }
        }

        if let Some(relax_at) = self.stretch_relax_at
            && now >= relax_at
        {
            self.stretch_relax_at = None;
            self.stretch
                .animate_to(0.0, physics.travel_stretch_relax_duration, 0.0);
        }
        if let Some(relax_at) = self.flatten_relax_at
            && now >= relax_at
        {
            self.flatten_relax_at = None;
            self.flatten
                .animate_to(0.0, physics.travel_flatten_relax_duration, 0.0);
        }

        self.trail.step(dt, Self::SETTLE_TOLERANCE);
        self.stretch.step(dt, Self::SETTLE_TOLERANCE);
        self.flatten.step(dt, Self::SETTLE_TOLERANCE);

        if let Some(pending) = self.pending_direction
            && (lead_cells - self.trail.value) * pending >= 0.0
        {
            self.direction = pending;
            self.pending_direction = None;
        }

        IndicatorJelly::resolve(
            lead_cells,
            self.trail.value,
            item_count,
            self.direction,
            dragging,
            self.stretch.value,
            self.flatten.value,
            (dragging || self.drag_osc.is_active()).then_some(self.drag_osc.value()),
            physics,
        )
    }
}

fn apply_edge_magnet(u: f32, magnet: f32) -> f32 {
    let u = u.clamp(0.0, 1.0);
    let m = magnet.clamp(0.0, 1.0);
    if m <= 1e-4 {
        return u;
    }
    let p = 1.0 + m * 5.0;
    if u < 0.5 {
        0.5 * (2.0 * u).powf(p)
    } else {
        1.0 - 0.5 * (2.0 * (1.0 - u)).powf(p)
    }
}

const SWITCH_BLOOM_PEAK: f32 = 0.45;
const SWITCH_LIFT_WIDTH_EXPAND: f32 = 21.0 / 24.0;
const SWITCH_LIFT_HEIGHT_EXPAND: f32 = 7.1667 / 24.0;
const SWITCH_PRESSED_INSET_DELTA: f32 = 0.1667;
const SWITCH_TAP_TRAVEL_SECS: f32 = 0.30;
const SWITCH_PRESS_BLOOM_SECS: f32 = 0.12;
const SWITCH_DRAG_BLOOM_SECS: f32 = 0.08;
const SWITCH_MAX_OVERDRAG: f32 = 36.0;
const SWITCH_TAP_DISTANCE: f32 = 9.0;
const SWITCH_TAP_MAX_SECS: f32 = 0.20;
const SWITCH_FLICK_VELOCITY: f32 = 200.0;
const SWITCH_COLOR_FADE_SECS: f32 = 0.16;

pub struct SwitchMotionState {
    drawn_checked: Option<bool>,
    position: f32,
    track_color_t: f32,
    travel_from: f32,
    travel_to: f32,
    travel_t: f32,
    travel_duration: f32,
    travel_from_drag: bool,
    pub pressed: bool,
    pub dragging: bool,
    just_ended_drag: bool,
    local_interaction: bool,
    pending_local_tap: bool,
    press_x: f32,
    press_at: Instant,
    grab_offset_x: f32,
    last_sample_x: f32,
    last_sample_at: Instant,
    velocity_px: f32,
    drag_virtual_px: f32,
    drag_distance: f32,
    drag_start_on: bool,
    drag_midpoint_haptic_fired: bool,
    drag_was_above_midpoint: bool,
    overshoot: f32,
    release_overshoot_start: f32,
    overshoot_settle_t: f32,
    bloom_progress: f32,
    bloom_from: f32,
    bloom_to: f32,
    bloom_anim_t: f32,
    bloom_anim_dur: f32,
    bloom_anim_curve: Curve,
    bloom_animating: bool,
    fallback_press_t: f32,
    lens_height_spring: Spring1D,
    jelly: Spring1D,
    last_tick: Instant,
}

impl Default for SwitchMotionState {
    fn default() -> Self {
        let now = Instant::now();
        Self {
            drawn_checked: None,
            position: 0.0,
            track_color_t: 0.0,
            travel_from: 0.0,
            travel_to: 0.0,
            travel_t: 1.0,
            travel_duration: SWITCH_TAP_TRAVEL_SECS,
            travel_from_drag: false,
            pressed: false,
            dragging: false,
            just_ended_drag: false,
            local_interaction: false,
            pending_local_tap: false,
            press_x: 0.0,
            press_at: now,
            grab_offset_x: 0.0,
            last_sample_x: 0.0,
            last_sample_at: now,
            velocity_px: 0.0,
            drag_virtual_px: 0.0,
            drag_distance: 0.0,
            drag_start_on: false,
            drag_midpoint_haptic_fired: false,
            drag_was_above_midpoint: false,
            overshoot: 0.0,
            release_overshoot_start: 0.0,
            overshoot_settle_t: 1.0,
            bloom_progress: 0.0,
            bloom_from: 0.0,
            bloom_to: 0.0,
            bloom_anim_t: 1.0,
            bloom_anim_dur: SWITCH_PRESS_BLOOM_SECS,
            bloom_anim_curve: Curve::LINEAR,
            bloom_animating: false,
            fallback_press_t: 0.0,
            lens_height_spring: Spring1D::from_response_bounce(0.0, 0.24, 0.38),
            jelly: Spring1D::from_response_bounce(0.0, 0.35, 0.20),
            last_tick: now,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct SwitchFrame {
    pub thumb_pos: f32,
    pub track_color_t: f32,
    pub rubber_band_px: f32,
    pub bloom: f32,
    pub thumb_scale: f32,
    pub displacement_progress: f32,
    pub lens_height_progress: f32,
    pub white_opacity: f32,
    pub elastic_scale_x: f32,
    pub elastic_scale_y: f32,
    pub needs_frame: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwitchReleaseOutcome {
    Tap,
    Commit(bool),
    NoChange,
}

impl SwitchMotionState {
    fn animate_bloom_to(&mut self, target: f32, duration: f32, curve: Curve) {
        if (target - self.bloom_progress).abs() <= 1e-4 || duration <= 1e-4 {
            self.bloom_progress = if target >= 0.999 { 0.0 } else { target };
            self.bloom_animating = false;
            self.bloom_anim_t = 1.0;
            return;
        }
        self.bloom_from = self.bloom_progress;
        self.bloom_to = target;
        self.bloom_anim_t = 0.0;
        self.bloom_anim_dur = duration;
        self.bloom_anim_curve = curve;
        self.bloom_animating = true;
    }

    fn deflate_bloom(&mut self, total_bloom_secs: f32) {
        if self.bloom_progress <= 0.001 || self.bloom_progress >= 0.999 {
            self.bloom_progress = 0.0;
            self.bloom_animating = false;
            return;
        }
        let remaining = (1.0 - self.bloom_progress).max(0.05);
        self.animate_bloom_to(
            1.0,
            remaining * total_bloom_secs.clamp(0.12, 1.0),
            Curve::LINEAR,
        );
    }

    fn current_overshoot(&self) -> f32 {
        if self.dragging {
            self.overshoot
        } else if self.overshoot_settle_t < 1.0 {
            let t = Curve::EASE_OUT_CUBIC.eval(self.overshoot_settle_t);
            self.release_overshoot_start * (1.0 - t)
        } else {
            0.0
        }
    }

    fn settle_overshoot(&mut self) {
        if self.overshoot.abs() <= 0.01 {
            self.overshoot = 0.0;
            self.release_overshoot_start = 0.0;
            self.overshoot_settle_t = 1.0;
            return;
        }
        self.release_overshoot_start = self.overshoot;
        self.overshoot = 0.0;
        self.overshoot_settle_t = 0.0;
    }

    pub fn press(&mut self, pointer_x: f32, thumb_center_x: f32, thumb_w: f32, now: Instant) {
        self.pressed = true;
        self.dragging = false;
        self.just_ended_drag = false;
        self.local_interaction = true;
        self.pending_local_tap = false;
        self.press_x = pointer_x;
        self.press_at = now;
        let half = (thumb_w * 0.5).max(1.0);
        self.grab_offset_x = (pointer_x - thumb_center_x).clamp(-half, half);
        self.last_sample_x = pointer_x;
        self.last_sample_at = now;
        self.velocity_px = 0.0;
        self.drag_distance = 0.0;
        if self.bloom_progress >= 0.99 {
            self.bloom_progress = 0.0;
        }
        self.animate_bloom_to(SWITCH_BLOOM_PEAK, SWITCH_PRESS_BLOOM_SECS, Curve::EASE_OUT);
        self.last_tick = now;
    }

    pub fn drag_move(
        &mut self,
        pointer_x: f32,
        track_start_x: f32,
        travel_px: f32,
        zoom: f32,
        tuning: &GlassControlsTuning,
        now: Instant,
    ) {
        if !self.pressed {
            return;
        }
        let touch_slop = tuning.switch_touch_slop.clamp(1.0, 20.0) * zoom;
        if !self.dragging && (pointer_x - self.press_x).abs() > touch_slop {
            self.dragging = true;
            self.travel_t = 1.0;
            let current_overshoot = self.current_overshoot();
            self.overshoot_settle_t = 1.0;
            self.overshoot = current_overshoot;
            self.drag_virtual_px = self.position * travel_px + self.overshoot;
            self.drag_distance = 0.0;
            self.drag_start_on = self.position >= 0.5;
            self.drag_midpoint_haptic_fired = false;
            self.drag_was_above_midpoint = self.position >= 0.5;
            if self.bloom_progress >= 0.99 {
                self.bloom_progress = 0.0;
            }
            if (self.bloom_progress - SWITCH_BLOOM_PEAK).abs() > 0.01 {
                self.animate_bloom_to(SWITCH_BLOOM_PEAK, SWITCH_DRAG_BLOOM_SECS, Curve::LINEAR);
            } else {
                self.bloom_progress = SWITCH_BLOOM_PEAK;
                self.bloom_animating = false;
            }
        }
        if !self.dragging {
            return;
        }

        let delta = pointer_x - self.last_sample_x;
        let sample_dt = now
            .saturating_duration_since(self.last_sample_at)
            .as_secs_f32();
        if sample_dt > 1e-4 {
            self.velocity_px = 0.7 * (delta / sample_dt) + 0.3 * self.velocity_px;
        }
        self.last_sample_x = pointer_x;
        self.last_sample_at = now;
        self.drag_distance += delta.abs();

        let glass_enabled = glass_lens::is_glass_lens_enabled(tuning);
        let reduce_motion = glass_lens::reduce_motion_for(tuning);
        let limit = if glass_enabled && !reduce_motion {
            SWITCH_MAX_OVERDRAG * zoom
        } else {
            0.0
        };
        let projected_px = (pointer_x - self.grab_offset_x) - track_start_x;
        let resistance = tuning.switch_drag_resistance.clamp(0.0, 0.95);
        let origin_px = if self.drag_start_on { travel_px } else { 0.0 };
        let resisted_px = if resistance > 1e-4 {
            let gain = 1.0 - resistance * 0.78;
            origin_px + (projected_px - origin_px) * gain
        } else {
            projected_px
        };
        self.drag_virtual_px = resisted_px.clamp(-limit, travel_px + limit);
        if self.drag_virtual_px < 0.0 {
            self.position = 0.0;
            self.overshoot = self.drag_virtual_px;
        } else if self.drag_virtual_px > travel_px {
            self.position = 1.0;
            self.overshoot = self.drag_virtual_px - travel_px;
        } else {
            let raw_pos = if travel_px > 0.0 {
                self.drag_virtual_px / travel_px
            } else {
                0.0
            };
            let resisted_pos = if resistance > 1e-4 {
                let hold_slope = 1.0 - resistance * 0.65;
                if !self.drag_start_on {
                    if raw_pos < 0.5 {
                        let u = raw_pos / 0.5;
                        0.5 * (u * hold_slope + (1.0 - hold_slope) * u * u * u)
                    } else {
                        raw_pos
                    }
                } else if raw_pos > 0.5 {
                    let u = (1.0 - raw_pos) / 0.5;
                    1.0 - 0.5 * (u * hold_slope + (1.0 - hold_slope) * u * u * u)
                } else {
                    raw_pos
                }
            } else {
                raw_pos
            };
            self.position = apply_edge_magnet(resisted_pos, tuning.switch_edge_magnet);
            self.overshoot = 0.0;
        }

        let now_above = self.position >= 0.5;
        if now_above != self.drag_was_above_midpoint {
            self.drag_was_above_midpoint = now_above;
            if tuning.haptics {
                glass_lens::perform_level_change_haptic();
                self.drag_midpoint_haptic_fired = true;
            }
        }
    }

    pub fn release(
        &mut self,
        current_checked: bool,
        zoom: f32,
        tuning: &GlassControlsTuning,
        now: Instant,
    ) -> SwitchReleaseOutcome {
        if !self.pressed {
            return SwitchReleaseOutcome::NoChange;
        }
        let was_dragging = self.dragging;
        let drag_distance = self.drag_distance;
        let velocity = self.velocity_px;
        self.pressed = false;
        self.dragging = false;
        self.last_tick = now;
        self.settle_overshoot();

        let held_secs = now.saturating_duration_since(self.press_at).as_secs_f32();
        let quick_tap = held_secs <= SWITCH_TAP_MAX_SECS
            && drag_distance < (SWITCH_TAP_DISTANCE + 2.0) * zoom
            && velocity.abs() <= SWITCH_FLICK_VELOCITY * zoom;
        if !was_dragging
            || quick_tap
            || (drag_distance < SWITCH_TAP_DISTANCE * zoom
                && velocity.abs() <= SWITCH_FLICK_VELOCITY * zoom)
        {
            self.just_ended_drag = false;
            self.pending_local_tap = true;
            self.drag_midpoint_haptic_fired = false;
            self.deflate_bloom(tuning.switch_total_bloom_secs);
            return SwitchReleaseOutcome::Tap;
        }

        self.pending_local_tap = false;

        let target_checked = if velocity.abs() > SWITCH_FLICK_VELOCITY * zoom {
            velocity > 0.0
        } else {
            self.position >= 0.5
        };

        let value_changing = target_checked != current_checked;
        self.just_ended_drag = value_changing;
        self.start_travel(if target_checked { 1.0 } else { 0.0 }, true, tuning);
        self.deflate_bloom(tuning.switch_total_bloom_secs);

        if tuning.haptics && value_changing && !self.drag_midpoint_haptic_fired {
            glass_lens::perform_level_change_haptic();
        }
        self.drag_midpoint_haptic_fired = false;

        if value_changing {
            self.drawn_checked = Some(target_checked);
            SwitchReleaseOutcome::Commit(target_checked)
        } else {
            SwitchReleaseOutcome::NoChange
        }
    }

    pub fn cancel(&mut self, current_checked: bool, tuning: &GlassControlsTuning, now: Instant) {
        if !self.pressed && !self.dragging {
            return;
        }
        self.pressed = false;
        self.dragging = false;
        self.just_ended_drag = false;
        self.pending_local_tap = false;
        self.last_tick = now;
        self.settle_overshoot();
        self.deflate_bloom(tuning.switch_total_bloom_secs);
        self.start_travel(if current_checked { 1.0 } else { 0.0 }, true, tuning);
    }

    fn start_travel(&mut self, target_pos: f32, from_drag: bool, tuning: &GlassControlsTuning) {
        let distance = (target_pos - self.position).abs();
        if distance <= 0.001 {
            self.position = target_pos;
            self.travel_from = target_pos;
            self.travel_to = target_pos;
            self.travel_t = 1.0;
            return;
        }
        let (min_s, max_s) = if from_drag {
            let max_s = tuning.switch_drag_travel_secs.clamp(0.08, 0.8);
            (max_s * 0.5, max_s)
        } else {
            let max_s = tuning.switch_tap_travel_secs.clamp(0.08, 0.8);
            (max_s * 0.6, max_s)
        };
        self.travel_from = self.position;
        self.travel_to = target_pos;
        self.travel_t = 0.0;
        self.travel_duration = (max_s * distance).clamp(min_s, max_s);
        self.travel_from_drag = from_drag;
    }

    pub fn tick(
        &mut self,
        checked: bool,
        hold_lifted: bool,
        hold_rubber_band: bool,
        zoom: f32,
        tuning: &GlassControlsTuning,
        now: Instant,
    ) -> SwitchFrame {
        let hold_lifted = hold_lifted || hold_rubber_band;
        let dt = now
            .saturating_duration_since(self.last_tick)
            .as_secs_f32()
            .min(0.05);
        self.last_tick = now;
        let reduce_motion = glass_lens::reduce_motion_for(tuning);

        let target_pos = if checked { 1.0 } else { 0.0 };
        if let Some(prev) = self.drawn_checked {
            if prev != checked && !self.dragging {
                let just_ended_drag = self.just_ended_drag;
                let is_local_tap = std::mem::take(&mut self.pending_local_tap);
                self.just_ended_drag = false;
                if reduce_motion {
                    self.position = target_pos;
                    self.travel_from = target_pos;
                    self.travel_to = target_pos;
                    self.travel_t = 1.0;
                    self.bloom_progress = 0.0;
                    self.bloom_animating = false;
                    self.local_interaction = false;
                    self.jelly.jump(target_pos);
                } else {
                    self.start_travel(target_pos, just_ended_drag, tuning);
                    if is_local_tap && !just_ended_drag && !hold_lifted {
                        if self.bloom_progress >= 0.99 {
                            self.bloom_progress = 0.0;
                        }
                        let pos_dist = if checked {
                            1.0 - self.position
                        } else {
                            self.position
                        };
                        let dur = if self.bloom_progress >= SWITCH_BLOOM_PEAK {
                            (0.28 * pos_dist).clamp(0.14, 0.28)
                        } else {
                            (0.32 * pos_dist).clamp(0.18, 0.32)
                        };
                        self.animate_bloom_to(1.0, dur, Curve::LINEAR);
                    } else if !just_ended_drag {
                        self.local_interaction = false;
                        self.bloom_progress = 0.0;
                        self.bloom_animating = false;
                        self.jelly.jump(target_pos);
                    }
                }
            } else if !self.dragging {
                self.just_ended_drag = false;
                if !self.pressed {
                    self.pending_local_tap = false;
                }
            }
        } else {
            self.position = target_pos;
            self.track_color_t = target_pos;
            self.travel_from = target_pos;
            self.travel_to = target_pos;
            self.travel_t = 1.0;
            self.jelly.jump(target_pos);
        }
        self.drawn_checked = Some(checked);

        if reduce_motion {
            if !self.dragging {
                self.position = target_pos;
                self.travel_t = 1.0;
            }
            self.overshoot = 0.0;
            self.release_overshoot_start = 0.0;
            self.overshoot_settle_t = 1.0;
            self.bloom_progress = 0.0;
            self.bloom_animating = false;
            self.fallback_press_t = 0.0;
            self.lens_height_spring.jump(0.0);
            self.jelly.jump(self.position);
            let color_target = if self.dragging {
                if self.position >= 0.5 { 1.0 } else { 0.0 }
            } else if checked {
                1.0
            } else {
                0.0
            };
            self.track_color_t = color_target;
            return SwitchFrame {
                thumb_pos: self.position,
                track_color_t: color_target,
                rubber_band_px: 0.0,
                bloom: 0.0,
                thumb_scale: 1.0,
                displacement_progress: 0.0,
                lens_height_progress: 1.0,
                white_opacity: 1.0,
                elastic_scale_x: 1.0,
                elastic_scale_y: 1.0,
                needs_frame: false,
            };
        }

        let bloom_speed = tuning.switch_bloom_speed.clamp(0.25, 3.0);
        let travel_speed = tuning.switch_travel_speed.clamp(0.25, 3.0);
        let mut animating = false;

        if !self.dragging && self.travel_t < 1.0 {
            self.travel_t =
                (self.travel_t + dt * travel_speed / self.travel_duration.max(0.05)).min(1.0);
            let curve = if self.travel_from_drag {
                Curve::EASE_OUT_CUBIC
            } else {
                Curve::EASE
            };
            self.position =
                self.travel_from + (self.travel_to - self.travel_from) * curve.eval(self.travel_t);
            if self.travel_t < 1.0 {
                animating = true;
            } else {
                self.position = self.travel_to;
            }
        }

        let glass_enabled = glass_lens::is_glass_lens_enabled(tuning);

        if !self.dragging && self.overshoot_settle_t < 1.0 {
            let settle_secs = tuning.switch_overshoot_settle_secs.clamp(0.06, 0.8);
            self.overshoot_settle_t =
                (self.overshoot_settle_t + dt * travel_speed / settle_secs).min(1.0);
            if self.overshoot_settle_t < 1.0 {
                animating = true;
            } else {
                self.release_overshoot_start = 0.0;
            }
        }

        if hold_lifted {
            self.bloom_progress = SWITCH_BLOOM_PEAK;
            self.bloom_animating = false;
        } else if self.bloom_animating {
            self.bloom_anim_t =
                (self.bloom_anim_t + dt * bloom_speed / self.bloom_anim_dur.max(0.01)).min(1.0);
            let u = self.bloom_anim_curve.eval(self.bloom_anim_t);
            self.bloom_progress = self.bloom_from + (self.bloom_to - self.bloom_from) * u;
            if self.bloom_anim_t >= 1.0 {
                self.bloom_animating = false;
                if self.bloom_to >= 0.999 {
                    self.bloom_progress = 0.0;
                } else {
                    self.bloom_progress = self.bloom_to;
                }
            } else {
                animating = true;
            }
        }

        let fallback_target = if !glass_enabled && (self.pressed || hold_lifted) {
            1.0
        } else {
            0.0
        };
        if reduce_motion || glass_enabled {
            self.fallback_press_t = fallback_target;
        } else if (self.fallback_press_t - fallback_target).abs() > 1e-4 {
            let step = dt * bloom_speed / 0.12;
            if self.fallback_press_t < fallback_target {
                self.fallback_press_t = (self.fallback_press_t + step).min(fallback_target);
            } else {
                self.fallback_press_t = (self.fallback_press_t - step).max(fallback_target);
            }
            if (self.fallback_press_t - fallback_target).abs() > 1e-4 {
                animating = true;
            }
        }

        let bloom = if !glass_enabled || reduce_motion {
            0.0
        } else if hold_lifted {
            1.0
        } else if self.bloom_progress <= SWITCH_BLOOM_PEAK {
            Curve::EASE_IN_OUT_CUBIC.eval(self.bloom_progress / SWITCH_BLOOM_PEAK)
        } else {
            let fall = (self.bloom_progress - SWITCH_BLOOM_PEAK) / (1.0 - SWITCH_BLOOM_PEAK);
            1.0 - Curve::EASE_IN_OUT_QUAD.eval(fall)
        };

        let thumb_scale = if glass_enabled || reduce_motion {
            1.0
        } else {
            let press_scale = tuning.fallback_press_scale.clamp(0.75, 1.0);
            1.0 - (1.0 - press_scale) * Curve::EASE_OUT.eval(self.fallback_press_t)
        };

        let lens_height_progress =
            if glass_enabled && tuning.switch_lens.spring_lens_height && !reduce_motion {
                self.lens_height_spring.set_response_bounce(
                    tuning.switch_lens_height_response,
                    tuning.switch_lens_height_bounce,
                );
                self.lens_height_spring.target = bloom;
                if self.lens_height_spring.step(dt, 0.001) {
                    animating = true;
                }
                let min_h = tuning.switch_lens_height_min.clamp(0.05, 1.0);
                (min_h + (1.0 - min_h) * self.lens_height_spring.value).clamp(0.05, 1.8)
            } else {
                self.lens_height_spring.jump(bloom);
                1.0
            };

        let max_band = tuning.switch_rubber_band_max * zoom;
        let effective_overshoot = if hold_rubber_band && !self.dragging {
            let sign = if self.position >= 0.5 { 1.0 } else { -1.0 };
            sign * SWITCH_MAX_OVERDRAG * zoom
        } else {
            self.current_overshoot()
        };
        let band_px = if reduce_motion || !glass_enabled {
            0.0
        } else {
            rubber_band_offset(
                effective_overshoot,
                max_band,
                tuning.switch_rubber_band_resistance,
            )
        };
        let flex = if reduce_motion || !glass_enabled {
            0.0
        } else {
            flex_stretch_amount(
                band_px,
                max_band,
                tuning.switch_flex_stretch.clamp(0.0, 0.2),
                bloom,
            )
        };
        let (jelly_x, jelly_y) = if glass_enabled
            && self.local_interaction
            && tuning.elastic_physics
            && !reduce_motion
        {
            if (self.jelly.target - self.position).abs() > 1e-5 {
                self.jelly.animate_to(
                    self.position,
                    tuning.switch_jelly_response,
                    tuning.switch_jelly_bounce,
                );
            }
            if self.jelly.step(dt, 0.001) {
                animating = true;
            }
            jelly_scales_axes(
                self.jelly.velocity,
                tuning.switch_jelly_distortion,
                tuning.switch_jelly_velocity_scale,
                tuning.switch_jelly_main_axis,
                tuning.switch_jelly_cross_axis,
            )
        } else {
            self.jelly.jump(self.position);
            (1.0, 1.0)
        };
        let elastic_x = ((1.0 + flex) * jelly_x).clamp(0.60, 1.45);
        let elastic_y = ((1.0 - flex) * jelly_y).clamp(0.65, 1.35);

        let color_target = if self.dragging {
            if self.position >= 0.5 { 1.0 } else { 0.0 }
        } else if checked {
            1.0
        } else {
            0.0
        };
        if reduce_motion {
            self.track_color_t = color_target;
        } else if (self.track_color_t - color_target).abs() > 1e-4 {
            let step = dt * travel_speed / SWITCH_COLOR_FADE_SECS;
            if self.track_color_t < color_target {
                self.track_color_t = (self.track_color_t + step).min(color_target);
            } else {
                self.track_color_t = (self.track_color_t - step).max(color_target);
            }
            if (self.track_color_t - color_target).abs() > 1e-4 {
                animating = true;
            }
        }

        let fade_rate = tuning.switch_material_fade_rate.max(0.2);
        let white_opacity = if glass_enabled {
            (1.0 - bloom * fade_rate).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let glass_visible = bloom > 0.02 || self.pressed || self.dragging || hold_lifted;
        if !animating && !glass_visible && !self.pressed && !self.dragging {
            self.local_interaction = false;
        }

        SwitchFrame {
            thumb_pos: self.position,
            track_color_t: Curve::EASE_OUT.eval(self.track_color_t),
            rubber_band_px: band_px,
            bloom,
            thumb_scale,
            displacement_progress: bloom,
            lens_height_progress,
            white_opacity,
            elastic_scale_x: elastic_x,
            elastic_scale_y: elastic_y,
            needs_frame: animating,
        }
    }
}

pub fn switch_lens_bounds(
    track_bounds: Bounds<Pixels>,
    thumb_w: f32,
    thumb_h: f32,
    padding: f32,
    frame: SwitchFrame,
) -> Bounds<Pixels> {
    let track_w = f32::from(track_bounds.size.width);
    let track_h = f32::from(track_bounds.size.height);
    let zoom = (track_h / 28.0).max(0.25);
    let pressed_inset = padding - SWITCH_PRESSED_INSET_DELTA * zoom * frame.bloom;
    let travel = (track_w - thumb_w - pressed_inset * 2.0).max(0.0);
    let rest_left = f32::from(track_bounds.origin.x)
        + pressed_inset
        + travel * frame.thumb_pos
        + frame.rubber_band_px;
    let rest_center_x = rest_left + thumb_w * 0.5;
    let rest_center_y = f32::from(track_bounds.origin.y) + track_h * 0.5;

    let expand_w = thumb_h * SWITCH_LIFT_WIDTH_EXPAND * frame.bloom;
    let expand_h = thumb_h * SWITCH_LIFT_HEIGHT_EXPAND * 2.0 * frame.bloom;

    let w = (thumb_w + expand_w) * frame.elastic_scale_x;
    let h = (thumb_h + expand_h) * frame.elastic_scale_y;

    Bounds::new(
        point(px(rest_center_x - w * 0.5), px(rest_center_y - h * 0.5)),
        size(px(w), px(h)),
    )
}

const SLIDER_OVERSHOOT_SETTLE_SECS: f32 = 0.28;
const SLIDER_MAX_OVERDRAG: f32 = 48.0;
const SLIDER_JELLY_CELLS: f32 = 4.0;

pub struct SliderMotionState {
    pub pressed: bool,
    pub grab_offset: f32,
    press_pos: f32,
    bloom_armed: bool,
    scale_t: f32,
    thickness_t: f32,
    overshoot_px: f32,
    overshoot_spring: Spring1D,
    drag_osc: DragJellyOscillator,
    last_tick: Instant,
}

impl Default for SliderMotionState {
    fn default() -> Self {
        Self {
            pressed: false,
            grab_offset: 0.0,
            press_pos: 0.0,
            bloom_armed: false,
            scale_t: 0.0,
            thickness_t: 0.0,
            overshoot_px: 0.0,
            overshoot_spring: Spring1D::from_response_bounce(
                0.0,
                SLIDER_OVERSHOOT_SETTLE_SECS,
                0.32,
            ),
            drag_osc: DragJellyOscillator::default(),
            last_tick: Instant::now(),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct SliderFrame {
    pub scale: f32,
    pub thickness: f32,
    pub displacement_progress: f32,
    pub lens_height_progress: f32,
    pub white_opacity: f32,
    pub jelly_scale_x: f32,
    pub jelly_scale_y: f32,
    pub rubber_band_px: f32,
    pub body_stretch_x: f32,
    pub body_scale_x: f32,
    pub body_scale_y: f32,
    pub track_squash_y: f32,
    pub body_drift_frac: f32,
    pub needs_frame: bool,
}

pub fn slider_body_transform(base_track_w: f32, frame: SliderFrame) -> (f32, f32, f32, f32) {
    let bx = frame.body_stretch_x;
    let sx = frame.body_scale_x;
    let sy = frame.body_scale_y;
    let anchor_x = if bx > 1e-4 {
        0.0
    } else if bx < -1e-4 {
        base_track_w
    } else {
        base_track_w * 0.5
    };
    let tx = base_track_w * frame.body_drift_frac;
    let left_offset = anchor_x + tx - anchor_x * sx;
    let stretched_w = base_track_w * sx;
    (left_offset, stretched_w, sx, sy)
}

impl SliderMotionState {
    pub fn is_bloom_armed(&self) -> bool {
        self.bloom_armed
    }

    pub fn press(&mut self, fraction: f32, pointer_pos: f32, hit_thumb: bool) {
        self.pressed = true;
        self.press_pos = pointer_pos;
        self.bloom_armed = hit_thumb;
        self.overshoot_spring.jump(self.overshoot_px);
        self.drag_osc.prime(fraction * SLIDER_JELLY_CELLS);
        self.last_tick = Instant::now();
    }

    pub fn update_pointer_x(
        &mut self,
        pointer_x: f32,
        track_bounds: Bounds<Pixels>,
        thumb_w: f32,
        zoom: f32,
        touch_slop: f32,
    ) {
        self.update_pointer_axis(
            pointer_x,
            f32::from(track_bounds.origin.x),
            f32::from(track_bounds.size.width),
            thumb_w,
            zoom,
            touch_slop,
            false,
        );
    }

    pub fn update_pointer_y(
        &mut self,
        pointer_y: f32,
        track_bounds: Bounds<Pixels>,
        thumb_h: f32,
        zoom: f32,
        touch_slop: f32,
    ) {
        self.update_pointer_axis(
            pointer_y,
            f32::from(track_bounds.origin.y),
            f32::from(track_bounds.size.height),
            thumb_h,
            zoom,
            touch_slop,
            true,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn update_pointer_axis(
        &mut self,
        pointer_pos: f32,
        axis_origin: f32,
        axis_len: f32,
        thumb_len: f32,
        zoom: f32,
        touch_slop: f32,
        invert_sign: bool,
    ) {
        if !self.pressed {
            return;
        }
        if !self.bloom_armed && (pointer_pos - self.press_pos).abs() > touch_slop.max(1.0) * zoom {
            self.bloom_armed = true;
        }
        let effective = pointer_pos - self.grab_offset;
        let half = (thumb_len * 0.5).min(axis_len * 0.5);
        let start = axis_origin + half;
        let end = axis_origin + axis_len - half;
        let max_overdrag = SLIDER_MAX_OVERDRAG * zoom;
        let raw = if effective < start {
            (effective - start).max(-max_overdrag)
        } else if effective > end {
            (effective - end).min(max_overdrag)
        } else {
            0.0
        };
        self.overshoot_px = if invert_sign { -raw } else { raw };
        self.overshoot_spring.jump(self.overshoot_px);
    }

    pub fn release(&mut self, tuning: &GlassControlsTuning) {
        if self.pressed {
            self.pressed = false;
            self.bloom_armed = false;
            self.grab_offset = 0.0;
            self.last_tick = Instant::now();
            if self.overshoot_px.abs() > 0.01 && !glass_lens::reduce_motion_for(tuning) {
                let bounce = if tuning.elastic_physics {
                    tuning.slider_overshoot_bounce.clamp(-0.5, 0.9)
                } else {
                    0.0
                };
                self.overshoot_spring.jump(self.overshoot_px);
                self.overshoot_spring.animate_to(
                    0.0,
                    tuning.slider_overshoot_settle_secs.clamp(0.06, 0.8),
                    bounce,
                );
            } else {
                self.overshoot_px = 0.0;
                self.overshoot_spring.jump(0.0);
            }
        }
    }

    pub fn tick(
        &mut self,
        fraction: f32,
        hold_lifted: bool,
        hold_rubber_band: bool,
        zoom: f32,
        tuning: &GlassControlsTuning,
        now: Instant,
    ) -> SliderFrame {
        let hold_lifted = hold_lifted || hold_rubber_band;
        let dt = now
            .saturating_duration_since(self.last_tick)
            .as_secs_f32()
            .min(0.05);
        self.last_tick = now;
        let reduce_motion = glass_lens::reduce_motion_for(tuning);
        let glass_enabled = glass_lens::is_glass_lens_enabled(tuning);

        if reduce_motion {
            self.scale_t = 0.0;
            self.thickness_t = 0.0;
            self.overshoot_px = 0.0;
            self.overshoot_spring.jump(0.0);
            self.drag_osc.reset();
            return SliderFrame {
                scale: 1.0,
                thickness: 0.0,
                displacement_progress: 0.0,
                lens_height_progress: 1.0,
                white_opacity: 1.0,
                jelly_scale_x: 1.0,
                jelly_scale_y: 1.0,
                rubber_band_px: 0.0,
                body_stretch_x: 0.0,
                body_scale_x: 1.0,
                body_scale_y: 1.0,
                track_squash_y: 1.0,
                body_drift_frac: 0.0,
                needs_frame: false,
            };
        }

        let speed = tuning.slider_bloom_speed.clamp(0.25, 3.0);
        let scale_secs = tuning.slider_scale_secs.clamp(0.04, 0.6);
        let thickness_secs = tuning.slider_thickness_secs.clamp(0.04, 0.8);
        let mut animating = false;

        let dragging = self.pressed && self.bloom_armed;
        let lifted = dragging || hold_lifted;
        if hold_lifted {
            self.scale_t = 1.0;
            self.thickness_t = if glass_enabled { 1.0 } else { 0.0 };
        } else if lifted {
            if self.scale_t < 1.0 {
                self.scale_t = (self.scale_t + dt * speed / scale_secs).min(1.0);
                if self.scale_t < 1.0 {
                    animating = true;
                }
            }
            if glass_enabled && self.thickness_t < 1.0 {
                self.thickness_t = (self.thickness_t + dt * speed / thickness_secs).min(1.0);
                if self.thickness_t < 1.0 {
                    animating = true;
                }
            } else if !glass_enabled {
                self.thickness_t = 0.0;
            }
        } else {
            if self.scale_t > 0.0 {
                self.scale_t = (self.scale_t - dt * speed / scale_secs).max(0.0);
                if self.scale_t > 0.0 {
                    animating = true;
                }
            }
            if self.thickness_t > 0.0 {
                self.thickness_t = (self.thickness_t - dt * speed / thickness_secs).max(0.0);
                if self.thickness_t > 0.0 {
                    animating = true;
                }
            }
        }

        if self.overshoot_spring.is_active() {
            if self.overshoot_spring.step(dt, 0.02) {
                animating = true;
            }
            self.overshoot_px = self.overshoot_spring.value;
        }

        let (jelly_scale_x, jelly_scale_y) = if glass_enabled && tuning.elastic_physics {
            let lead_cells = fraction * SLIDER_JELLY_CELLS;
            if dragging || self.drag_osc.is_active() {
                self.drag_osc.advance(
                    dt,
                    lead_cells,
                    dragging,
                    tuning.slider_jelly_velocity_scale.clamp(0.03, 1.0),
                );
                if self.drag_osc.is_active() {
                    animating = true;
                }
            }
            let u = self.drag_osc.value() * tuning.slider_jelly_distortion.clamp(0.0, 2.0);
            if u >= 0.0 {
                let max_stretch = tuning.slider_jelly_main_axis.clamp(0.0, 0.40);
                let thinning = tuning.slider_jelly_cross_axis.clamp(0.0, 1.50);
                let dx = IndicatorJelly::soft_limit(u, max_stretch);
                (1.0 + dx, (1.0 - thinning * dx).max(0.05))
            } else {
                let squish = IndicatorJelly::soft_limit(-u, 0.13);
                ((1.0 - squish).max(0.05), 1.0 + 1.55 * squish)
            }
        } else {
            self.drag_osc.reset();
            (1.0, 1.0)
        };

        let scale_curve = if !glass_enabled {
            Curve::EASE_OUT.eval(self.scale_t)
        } else if lifted {
            Curve::EASE_OUT_BACK.eval(self.scale_t)
        } else {
            1.0 - Curve::EASE_IN_CUBIC.eval(1.0 - self.scale_t)
        };
        let thickness = if !glass_enabled {
            0.0
        } else if lifted {
            Curve::EASE_OUT.eval(self.thickness_t)
        } else {
            1.0 - Curve::EASE_IN.eval(1.0 - self.thickness_t)
        };

        let scale = if glass_enabled {
            let expansion = tuning.slider_expansion.clamp(1.1, 2.2);
            1.0 + (expansion - 1.0) * scale_curve
        } else {
            let press_scale = tuning.fallback_press_scale.clamp(0.75, 1.0);
            1.0 - (1.0 - press_scale) * scale_curve
        };

        let max_band = tuning.slider_rubber_band_max * zoom;
        let effective_overshoot = if hold_rubber_band && !self.pressed {
            let sign = if fraction >= 0.5 { 1.0 } else { -1.0 };
            sign * SLIDER_MAX_OVERDRAG * zoom
        } else {
            self.overshoot_px
        };
        let band_px = if !glass_enabled {
            0.0
        } else {
            rubber_band_offset(
                effective_overshoot,
                max_band,
                tuning.slider_rubber_band_resistance,
            )
        };
        let bx = if max_band > 0.0 {
            (band_px / max_band).clamp(-1.0, 1.0)
        } else {
            0.0
        };
        let stretch_x = bx.abs() * tuning.slider_body_stretch_intensity.clamp(0.0, 0.25);
        let body_scale_x = 1.0 + stretch_x;
        let squash = tuning.slider_body_stretch_squash.clamp(0.0, 0.65);
        let body_scale_y = (1.0 - stretch_x * squash).clamp(0.80, 1.0);
        let track_squash_y = (1.0 - bx.abs() * squash).clamp(0.45, 1.0);
        let body_drift_frac = bx * tuning.slider_body_stretch_drift.clamp(0.0, 0.1);

        let fade_rate = tuning.slider_material_fade_rate.max(0.2);
        let white_opacity = if glass_enabled {
            (1.0 - thickness * fade_rate).clamp(0.0, 1.0)
        } else {
            1.0
        };

        SliderFrame {
            scale,
            thickness,
            displacement_progress: 0.0,
            lens_height_progress: 1.0,
            white_opacity,
            jelly_scale_x,
            jelly_scale_y,
            rubber_band_px: band_px,
            body_stretch_x: bx,
            body_scale_x,
            body_scale_y,
            track_squash_y,
            body_drift_frac,
            needs_frame: animating,
        }
    }
}

pub fn slider_lens_bounds(
    track_bounds: Bounds<Pixels>,
    fraction: f32,
    base_thumb_w: f32,
    base_thumb_h: f32,
    frame: SliderFrame,
    vertical: bool,
) -> Bounds<Pixels> {
    if vertical {
        let base_track_h = f32::from(track_bounds.size.height).max(1.0);
        let (top_offset, _stretched_h, sy_axis, sx_cross) =
            slider_body_transform_vertical(base_track_h, frame);
        let half_thumb = (base_thumb_h * 0.5).min(base_track_h * 0.5);
        let unscaled_center_y = base_track_h
            - half_thumb
            - (base_track_h - half_thumb * 2.0).max(0.0) * fraction.clamp(0.0, 1.0);
        let center_y = f32::from(track_bounds.origin.y) + top_offset + unscaled_center_y * sy_axis;
        let track_w = f32::from(track_bounds.size.width);
        let center_x = f32::from(track_bounds.origin.x) + track_w * 0.5;

        let w = base_thumb_w * frame.scale * frame.jelly_scale_y * sx_cross;
        let h = base_thumb_h * frame.scale * frame.jelly_scale_x * sy_axis;

        Bounds::new(
            point(px(center_x - w * 0.5), px(center_y - h * 0.5)),
            size(px(w), px(h)),
        )
    } else {
        let base_track_w = f32::from(track_bounds.size.width).max(1.0);
        let (left_offset, _stretched_w, sx, sy) = slider_body_transform(base_track_w, frame);
        let half_thumb = (base_thumb_w * 0.5).min(base_track_w * 0.5);
        let unscaled_center_x =
            half_thumb + (base_track_w - half_thumb * 2.0).max(0.0) * fraction.clamp(0.0, 1.0);
        let center_x = f32::from(track_bounds.origin.x) + left_offset + unscaled_center_x * sx;
        let track_h = f32::from(track_bounds.size.height);
        let center_y = f32::from(track_bounds.origin.y) + track_h * 0.5;

        let w = base_thumb_w * frame.scale * frame.jelly_scale_x * sx;
        let h = base_thumb_h * frame.scale * frame.jelly_scale_y * sy;

        Bounds::new(
            point(px(center_x - w * 0.5), px(center_y - h * 0.5)),
            size(px(w), px(h)),
        )
    }
}

pub fn slider_body_transform_vertical(
    base_track_h: f32,
    frame: SliderFrame,
) -> (f32, f32, f32, f32) {
    let by = frame.body_stretch_x;
    let sy = frame.body_scale_x;
    let sx = frame.body_scale_y;
    let anchor_y = if by > 1e-4 {
        base_track_h
    } else if by < -1e-4 {
        0.0
    } else {
        base_track_h * 0.5
    };
    let ty = -base_track_h * frame.body_drift_frac;
    let top_offset = anchor_y + ty - anchor_y * sy;
    let stretched_h = base_track_h * sy;
    (top_offset, stretched_h, sy, sx)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn curve_endpoints_and_overshoot() {
        assert!((Curve::LINEAR.eval(0.5) - 0.5).abs() < 1e-5);
        assert!((Curve::EASE_OUT.eval(0.0) - 0.0).abs() < 1e-4);
        assert!((Curve::EASE_OUT.eval(1.0) - 1.0).abs() < 1e-4);
        assert!(Curve::EASE_OUT_BACK.eval(0.75) > 1.0);
    }

    #[test]
    fn rubber_band_is_monotonic_symmetric_and_bounded() {
        let small = rubber_band_offset(6.0, 14.0, 0.55);
        let large = rubber_band_offset(1000.0, 14.0, 0.55);
        assert!(small > 0.0 && small < large);
        assert!(large < 14.0);
        assert!((rubber_band_offset(-6.0, 14.0, 0.55) + small).abs() < 1e-5);
    }

    #[test]
    fn jelly_scales_preserve_identity_at_rest() {
        assert_eq!(jelly_scales(0.0, 0.6, 2.0), (1.0, 1.0));
        let (sx, sy) = jelly_scales(2.0, 0.6, 2.0);
        assert!(sx > 1.0);
        assert!(sy < 1.0);
    }

    #[test]
    fn indicator_jelly_stretches_on_travel_and_squishes_on_landing() {
        let physics = IndicatorJellyPhysics::NATIVE;
        let mut pos = Spring1D::from_response_bounce(0.0, 0.35, 0.15);
        let mut jelly_state = IndicatorJellyState::new(0.0);
        let t0 = Instant::now();
        pos.animate_to(2.0, 0.35, 0.15);

        let mut max_stretch_x = 1.0_f32;
        let mut min_squish_x = 1.0_f32;
        let mut max_bulge_y = 1.0_f32;
        let mut t = t0;
        let dt = 1.0 / 120.0;
        for _ in 0..140 {
            t += Duration::from_secs_f32(dt);
            pos.step(dt, 5e-4);
            let j = jelly_state.step(2.0, pos.value, 4, false, &physics, dt, t);
            max_stretch_x = max_stretch_x.max(j.scale_x);
            min_squish_x = min_squish_x.min(j.scale_x);
            max_bulge_y = max_bulge_y.max(j.scale_y);
        }

        assert!(max_stretch_x > 1.08);
        assert!(min_squish_x < 0.96);
        assert!(max_bulge_y > 1.04);
    }

    #[test]
    fn indicator_jelly_drag_oscillator_stretches_on_accel_and_squishes_on_reversal() {
        let physics = IndicatorJellyPhysics::NATIVE;
        let mut jelly_state = IndicatorJellyState::new(1.0);
        let t0 = Instant::now();
        let dt = 1.0 / 120.0;
        let mut t = t0;
        let mut lead = 1.0_f32;
        let mut saw_stretch = false;
        let mut saw_squish = false;

        for i in 0..30 {
            t += Duration::from_secs_f32(dt);
            let speed = (i as f32) * 0.4;
            lead += speed * dt;
            let j = jelly_state.step(lead, lead, 4, true, &physics, dt, t);
            if j.scale_x > 1.01 {
                saw_stretch = true;
            }
        }
        for _ in 0..30 {
            t += Duration::from_secs_f32(dt);
            let j = jelly_state.step(lead, lead, 4, true, &physics, dt, t);
            if j.scale_x < 0.99 && j.scale_y > 1.01 {
                saw_squish = true;
            }
        }

        assert!(saw_stretch);
        assert!(saw_squish);
    }

    #[test]
    fn slider_edge_overdrag_rubber_bands_and_springs_back() {
        let tuning = GlassControlsTuning::default();
        let track = Bounds::new(point(px(100.0), px(20.0)), size(px(200.0), px(6.0)));
        let mut state = SliderMotionState::default();
        let t0 = Instant::now();

        state.press(1.0, 300.0, true);
        state.update_pointer_x(340.0, track, 26.0, 1.0, tuning.switch_touch_slop);
        let pulled = state.tick(
            1.0,
            false,
            false,
            1.0,
            &tuning,
            t0 + Duration::from_millis(16),
        );
        assert!(pulled.rubber_band_px > 0.0);
        assert!(pulled.rubber_band_px < tuning.slider_rubber_band_max);
        assert!(pulled.body_scale_x > 1.0);
        assert!(pulled.body_scale_y < 1.0);

        state.release(&tuning);
        let mut t = t0 + Duration::from_millis(16);
        let mut settled = pulled;
        for _ in 0..80 {
            t += Duration::from_millis(16);
            settled = state.tick(1.0, false, false, 1.0, &tuning, t);
        }
        assert!(settled.rubber_band_px.abs() < 0.1);
    }

    #[test]
    fn switch_drag_and_flick_commit_state() {
        let tuning = GlassControlsTuning::default();
        let mut state = SwitchMotionState::default();
        let t0 = Instant::now();
        let _ = state.tick(false, false, false, 1.0, &tuning, t0);

        state.press(10.0, 10.0, 37.0, t0);
        state.drag_move(
            30.0,
            10.0,
            22.0,
            1.0,
            &tuning,
            t0 + Duration::from_millis(20),
        );
        let outcome = state.release(false, 1.0, &tuning, t0 + Duration::from_millis(40));
        assert_eq!(outcome, SwitchReleaseOutcome::Commit(true));
    }

    #[test]
    fn switch_drag_resistance_slows_thumb_travel() {
        let free_tuning = GlassControlsTuning {
            switch_drag_resistance: 0.0,
            ..Default::default()
        };
        let heavy_tuning = GlassControlsTuning {
            switch_drag_resistance: 0.9,
            ..Default::default()
        };

        let t0 = Instant::now();
        let mut free_state = SwitchMotionState::default();
        let _ = free_state.tick(false, false, false, 1.0, &free_tuning, t0);
        free_state.press(10.0, 10.0, 36.0, t0);
        free_state.drag_move(
            32.0,
            10.0,
            22.0,
            1.0,
            &free_tuning,
            t0 + Duration::from_millis(200),
        );
        let free_frame = free_state.tick(
            false,
            false,
            false,
            1.0,
            &free_tuning,
            t0 + Duration::from_millis(216),
        );

        let mut heavy_state = SwitchMotionState::default();
        let _ = heavy_state.tick(false, false, false, 1.0, &heavy_tuning, t0);
        heavy_state.press(10.0, 10.0, 36.0, t0);
        heavy_state.drag_move(
            32.0,
            10.0,
            22.0,
            1.0,
            &heavy_tuning,
            t0 + Duration::from_millis(200),
        );
        let heavy_frame = heavy_state.tick(
            false,
            false,
            false,
            1.0,
            &heavy_tuning,
            t0 + Duration::from_millis(216),
        );

        assert!(free_frame.thumb_pos >= 0.99);
        assert!(heavy_frame.thumb_pos < 0.35);
    }
}
