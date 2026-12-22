use gpui::{Hsla, Rgba};

pub const SOLARIUM_STRETCH_LIMIT_POINTS: f32 = 12.0;
pub const SOLARIUM_RUBBERBAND_COEFFICIENT: f32 = 0.55;
pub const SOLARIUM_DRIFT_FACTOR: f32 = 0.27;
pub const SOLARIUM_STRETCH_WIDTH_FACTOR: f32 = 1.0 - SOLARIUM_DRIFT_FACTOR;
pub const SOLARIUM_DRIFT_TRANSLATION_FACTOR: f32 = SOLARIUM_DRIFT_FACTOR + 0.5;
pub const SOLARIUM_SQUISH_FACTOR: f32 = 0.92;
pub const SOLARIUM_ACCELERATED_THUMB_FILL_RANGE: f32 = 0.02;
pub const SOLARIUM_LIFTED_THUMB_SCALE: f32 = 1.55;
pub const SOLARIUM_LENS_HANG_TIME_SECS: f32 = 0.22;

pub const SOLARIUM_LIFT_SPRING_RESPONSE: f32 = 0.27;
pub const SOLARIUM_LIFT_SPRING_DAMPING: f32 = 0.625;
pub const SOLARIUM_LIFT_SPRING_IMPULSE: f32 = 0.032;

pub const SOLARIUM_UNLIFT_EXPANSION_RESPONSE: f32 = 0.50;
pub const SOLARIUM_UNLIFT_EXPANSION_DAMPING: f32 = 0.70;
pub const SOLARIUM_UNLIFT_EXPANSION_IMPULSE: f32 = 0.016;

pub const SOLARIUM_UNLIFT_MATERIAL_RESPONSE: f32 = 0.40;
pub const SOLARIUM_UNLIFT_MATERIAL_DAMPING: f32 = 1.0;

pub const SOLARIUM_SLIDER_PAN_RESPONSE: f32 = 0.40;
pub const SOLARIUM_SLIDER_PAN_DAMPING: f32 = 1.0;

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

    pub fn from_response_damping(initial: f32, response_secs: f32, damping_ratio: f32) -> Self {
        let mut spring = Self {
            value: initial,
            velocity: 0.0,
            target: initial,
            stiffness: 0.0,
            damping: 0.0,
            active: false,
        };
        spring.set_response_damping(response_secs, damping_ratio);
        spring
    }

    pub fn set_response_damping(&mut self, response_secs: f32, damping_ratio: f32) {
        let response = response_secs.max(0.04);
        let omega = std::f32::consts::TAU / response;
        let zeta = damping_ratio.clamp(0.05, 4.0);
        self.stiffness = omega * omega;
        self.damping = 2.0 * zeta * omega;
    }

    pub fn set_response_bounce(&mut self, response_secs: f32, bounce: f32) {
        let bounce = bounce.clamp(-0.95, 0.95);
        let zeta = if bounce >= 0.0 {
            1.0 - bounce
        } else {
            1.0 / (1.0 + bounce)
        };
        self.set_response_damping(response_secs, zeta);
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

    pub fn retarget_with_impulse(
        &mut self,
        target: f32,
        response_secs: f32,
        damping_ratio: f32,
        impulse: f32,
    ) {
        let response = response_secs.max(0.04);
        let omega = std::f32::consts::TAU / response;
        self.velocity += (target - self.target) * omega * omega * impulse;
        self.target = target;
        self.set_response_damping(response, damping_ratio);
        if self.is_settled_with(0.0005) {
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

pub fn exp_smooth(current: f32, target: f32, dt_secs: f32, speed: f32, eps: f32) -> (f32, bool) {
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

pub fn rubber_band_offset(overshoot: f32, max_band: f32, resistance: f32) -> f32 {
    if overshoot == 0.0 || max_band <= 0.0 || resistance <= 0.0 {
        return 0.0;
    }
    let sign = if overshoot < 0.0 { -1.0 } else { 1.0 };
    sign * max_band * (1.0 - 1.0 / (1.0 + resistance * (overshoot.abs() / max_band)))
}

pub fn rubber_band_clamp(value: f32, min: f32, max: f32, max_band: f32, resistance: f32) -> f32 {
    if value < min {
        min + rubber_band_offset(value - min, max_band, resistance)
    } else if value > max {
        max + rubber_band_offset(value - max, max_band, resistance)
    } else {
        value
    }
}

pub fn remap_accelerated_bar_edge(edge_x: f32, track_width: f32, thumb_width: f32) -> f32 {
    if track_width <= 0.0 {
        return edge_x;
    }
    let p = (edge_x / track_width).clamp(0.0, 1.0);
    let effective_thumb = if p <= SOLARIUM_ACCELERATED_THUMB_FILL_RANGE {
        thumb_width * (p / SOLARIUM_ACCELERATED_THUMB_FILL_RANGE)
    } else if p >= 1.0 - SOLARIUM_ACCELERATED_THUMB_FILL_RANGE {
        thumb_width * ((1.0 - p) / SOLARIUM_ACCELERATED_THUMB_FILL_RANGE)
    } else {
        thumb_width
    };
    (0.5 * effective_thumb + p * (track_width - effective_thumb)).clamp(0.0, track_width)
}

pub fn solarium_slider_thumb_tint(accent: Hsla) -> Hsla {
    let color: Rgba = accent.into();
    let minimum = color.r.min(color.g).min(color.b);
    let maximum = color.r.max(color.g).max(color.b);
    let lightness = (minimum + maximum) * 0.5;
    let denominator = 1.0 - (2.0 * lightness - 1.0).abs();
    let factor = if denominator > 1e-6 {
        0.225 / denominator
    } else {
        0.0
    };
    Rgba {
        r: (0.45 + (color.r - lightness) * factor).clamp(0.0, 1.0),
        g: (0.45 + (color.g - lightness) * factor).clamp(0.0, 1.0),
        b: (0.45 + (color.b - lightness) * factor).clamp(0.0, 1.0),
        a: 1.0,
    }
    .into()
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

pub fn soft_limit(x: f32, cap: f32) -> f32 {
    if cap <= 0.0 {
        return 0.0;
    }
    let e = (-2.0 * x / cap).exp();
    cap * (1.0 - e) / (1.0 + e)
}

#[derive(Clone, Copy, Debug, Default)]
pub struct DragJellyOscillator {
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

    pub fn value(&self) -> f32 {
        self.u
    }

    pub fn is_active(&self) -> bool {
        self.u.abs() >= 2e-4
            || self.ud.abs() >= 2e-3
            || self.v_smooth.abs() >= 1e-3
            || self.speed_avg >= 1e-3
    }

    pub fn prime(&mut self, lead_cells: f32) {
        self.last_lead = lead_cells;
        self.primed = true;
    }

    pub fn advance(&mut self, dt: f32, lead_cells: f32, dragging: bool, tau_hp: f32) {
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

    pub fn reset(&mut self) {
        self.u = 0.0;
        self.ud = 0.0;
        self.v_smooth = 0.0;
        self.speed_avg = 0.0;
        self.primed = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::rgb;

    #[test]
    fn rubber_band_clamp_passes_interior_and_compresses_edges() {
        assert_eq!(rubber_band_clamp(0.5, 0.0, 1.0, 12.0, 0.55), 0.5);
        let over = rubber_band_clamp(20.0, 0.0, 1.0, 12.0, 0.55);
        assert!(over > 1.0 && over < 13.0);
        let under = rubber_band_clamp(-19.0, 0.0, 1.0, 12.0, 0.55);
        assert!(under < 0.0 && under > -12.0);
    }

    #[test]
    fn solarium_thumb_tint_desaturates_to_quarter_at_mid_lightness() {
        let tint: Rgba = solarium_slider_thumb_tint(rgb(0x0A84FF).into()).into();
        let max_c = tint.r.max(tint.g).max(tint.b);
        let min_c = tint.r.min(tint.g).min(tint.b);
        let l = (max_c + min_c) * 0.5;
        assert!((l - 0.45).abs() < 0.02);
        assert!(tint.b > tint.r);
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
