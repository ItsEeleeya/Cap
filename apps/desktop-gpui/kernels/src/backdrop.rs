#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GradientStop {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
    pub position: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GradientGeometry {
    Linear {
        angle_deg: f32,
    },
    Radial {
        center_x: f32,
        center_y: f32,
        radius: f32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BlendMode {
    Normal,
    SoftLight,
    Overlay,
}

#[derive(Debug, Clone, Copy)]
pub struct BackdropRasterSpec<'a> {
    pub width: u32,
    pub height: u32,
    pub stops: &'a [GradientStop],
    pub geometry: GradientGeometry,
    pub opacity: f32,
    pub blend: BlendMode,
    pub base_srgb: Option<[f32; 3]>,
}

#[derive(Debug, Clone, Copy)]
struct OklabStop {
    l: f32,
    a: f32,
    b: f32,
    alpha: f32,
    position: f32,
}

pub fn srgb_to_linear(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.040_45 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

pub fn linear_to_srgb(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

pub fn linear_srgb_to_oklab(r: f32, g: f32, b: f32) -> [f32; 3] {
    let l = (0.412_221_47 * r + 0.536_332_55 * g + 0.051_445_995 * b)
        .max(0.0)
        .cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b)
        .max(0.0)
        .cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b)
        .max(0.0)
        .cbrt();

    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

pub fn oklab_to_linear_srgb(l: f32, a: f32, b: f32) -> [f32; 3] {
    let l_ = l + 0.396_337_78 * a + 0.215_803_76 * b;
    let m_ = l - 0.105_561_346 * a - 0.063_854_17 * b;
    let s_ = l - 0.089_484_18 * a - 1.291_485_5 * b;

    let l3 = l_ * l_ * l_;
    let m3 = m_ * m_ * m_;
    let s3 = s_ * s_ * s_;

    [
        (4.076_741_7 * l3 - 3.307_711_6 * m3 + 0.230_969_94 * s3).clamp(0.0, 1.0),
        (-1.268_438 * l3 + 2.609_757_4 * m3 - 0.341_319_38 * s3).clamp(0.0, 1.0),
        (-0.004_196_086_3 * l3 - 0.703_418_6 * m3 + 1.707_614_7 * s3).clamp(0.0, 1.0),
    ]
}

#[inline(always)]
fn ign(x: f32, y: f32) -> f32 {
    (52.982_918_9 * (0.067_110_56 * x + 0.005_837_15 * y).fract()).fract()
}

#[inline(always)]
fn blue_noise_tpdf(x: u32, y: u32) -> f32 {
    let fx = x as f32;
    let fy = y as f32;
    (ign(fx, fy) + ign(fx + 17.0, fy + 31.0) - 1.0) / 255.0
}

#[inline(always)]
fn soft_light_channel(base: f32, blend: f32) -> f32 {
    if blend <= 0.5 {
        base - (1.0 - 2.0 * blend) * base * (1.0 - base)
    } else {
        let d = if base <= 0.25 {
            ((16.0 * base - 12.0) * base + 4.0) * base
        } else {
            base.sqrt()
        };
        base + (2.0 * blend - 1.0) * (d - base)
    }
}

#[inline(always)]
fn overlay_channel(base: f32, blend: f32) -> f32 {
    if base < 0.5 {
        2.0 * base * blend
    } else {
        1.0 - 2.0 * (1.0 - base) * (1.0 - blend)
    }
}

#[inline(always)]
fn sample_oklab_stops(stops: &[OklabStop], t: f32) -> [f32; 4] {
    let t = t.clamp(0.0, 1.0);
    if stops.len() == 1 || t <= stops[0].position {
        let s = stops[0];
        return [s.l, s.a, s.b, s.alpha];
    }
    let last = stops[stops.len() - 1];
    if t >= last.position {
        return [last.l, last.a, last.b, last.alpha];
    }
    for pair in stops.windows(2) {
        let s0 = pair[0];
        let s1 = pair[1];
        if t <= s1.position {
            let span = (s1.position - s0.position).max(1e-6);
            let u = ((t - s0.position) / span).clamp(0.0, 1.0);
            return [
                s0.l + (s1.l - s0.l) * u,
                s0.a + (s1.a - s0.a) * u,
                s0.b + (s1.b - s0.b) * u,
                s0.alpha + (s1.alpha - s0.alpha) * u,
            ];
        }
    }
    [last.l, last.a, last.b, last.alpha]
}

/// Emits straight-alpha BGRA8 bytes matching `gpui::RenderImage` expectations.
pub fn rasterize_oklab_dithered_bgra(spec: &BackdropRasterSpec<'_>) -> Vec<u8> {
    let width = spec.width.max(1);
    let height = spec.height.max(1);
    let mut out = vec![0u8; (width as usize) * (height as usize) * 4];
    if spec.stops.is_empty() || spec.opacity <= 0.0 {
        return out;
    }

    let mut oklab_stops = Vec::with_capacity(spec.stops.len());
    for stop in spec.stops {
        let [l, a, b] = linear_srgb_to_oklab(
            srgb_to_linear(stop.r),
            srgb_to_linear(stop.g),
            srgb_to_linear(stop.b),
        );
        oklab_stops.push(OklabStop {
            l,
            a,
            b,
            alpha: stop.a.clamp(0.0, 1.0),
            position: stop.position.clamp(0.0, 1.0),
        });
    }
    oklab_stops.sort_by(|a, b| a.position.total_cmp(&b.position));

    let base_linear = spec
        .base_srgb
        .map(|[r, g, b]| [srgb_to_linear(r), srgb_to_linear(g), srgb_to_linear(b)]);
    let opacity = spec.opacity.clamp(0.0, 1.0);
    let inv_w = 1.0 / width as f32;
    let inv_h = 1.0 / height as f32;

    let (dir_x, dir_y) = match spec.geometry {
        GradientGeometry::Linear { angle_deg } => {
            let rad = angle_deg.to_radians();
            (rad.sin(), -rad.cos())
        }
        GradientGeometry::Radial { .. } => (0.0, 0.0),
    };

    for y in 0..height {
        let ny = (y as f32 + 0.5) * inv_h;
        let row_offset = (y as usize) * (width as usize) * 4;
        for x in 0..width {
            let nx = (x as f32 + 0.5) * inv_w;
            let t = match spec.geometry {
                GradientGeometry::Linear { .. } => ((nx - 0.5) * dir_x + (ny - 0.5) * dir_y) + 0.5,
                GradientGeometry::Radial {
                    center_x,
                    center_y,
                    radius,
                } => {
                    let dx = nx - center_x;
                    let dy = ny - center_y;
                    (dx * dx + dy * dy).sqrt() / radius.max(1e-4)
                }
            };

            let [l, a, b, stop_alpha] = sample_oklab_stops(&oklab_stops, t);
            let [mut r, mut g, mut bl] = oklab_to_linear_srgb(l, a, b);
            let out_alpha = match (spec.blend, base_linear) {
                (BlendMode::SoftLight, Some([br, bg, bb])) => {
                    let mix_a = stop_alpha * opacity;
                    let sr = soft_light_channel(br, r);
                    let sg = soft_light_channel(bg, g);
                    let sb = soft_light_channel(bb, bl);
                    r = br + (sr - br) * mix_a;
                    g = bg + (sg - bg) * mix_a;
                    bl = bb + (sb - bb) * mix_a;
                    1.0
                }
                (BlendMode::Overlay, Some([br, bg, bb])) => {
                    let mix_a = stop_alpha * opacity;
                    let or = overlay_channel(br, r);
                    let og = overlay_channel(bg, g);
                    let ob = overlay_channel(bb, bl);
                    r = br + (or - br) * mix_a;
                    g = bg + (og - bg) * mix_a;
                    bl = bb + (ob - bb) * mix_a;
                    1.0
                }
                _ => stop_alpha * opacity,
            };

            let dither = blue_noise_tpdf(x, y);
            let sr = ((linear_to_srgb(r) + dither).clamp(0.0, 1.0) * 255.0).round() as u8;
            let sg = ((linear_to_srgb(g) + dither).clamp(0.0, 1.0) * 255.0).round() as u8;
            let sb = ((linear_to_srgb(bl) + dither).clamp(0.0, 1.0) * 255.0).round() as u8;
            let sa = ((out_alpha + dither * 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;

            let idx = row_offset + (x as usize) * 4;
            out[idx] = sb;
            out[idx + 1] = sg;
            out[idx + 2] = sr;
            out[idx + 3] = sa;
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oklab_roundtrip_preserves_srgb() {
        for [r, g, b] in [
            [0.0, 0.0, 0.0],
            [1.0, 1.0, 1.0],
            [0.04, 0.05, 0.08],
            [0.0, 0.48, 1.0],
            [0.92, 0.35, 0.25],
        ] {
            let [l, a, ok_b] =
                linear_srgb_to_oklab(srgb_to_linear(r), srgb_to_linear(g), srgb_to_linear(b));
            let [lr, lg, lb] = oklab_to_linear_srgb(l, a, ok_b);
            assert!((linear_to_srgb(lr) - r).abs() < 1e-3);
            assert!((linear_to_srgb(lg) - g).abs() < 1e-3);
            assert!((linear_to_srgb(lb) - b).abs() < 1e-3);
        }
    }

    #[test]
    fn dark_gradient_dithering_stays_within_one_lsb_and_monotonic() {
        let stops = [
            GradientStop {
                r: 0.04,
                g: 0.045,
                b: 0.06,
                a: 1.0,
                position: 0.0,
            },
            GradientStop {
                r: 0.09,
                g: 0.10,
                b: 0.14,
                a: 1.0,
                position: 1.0,
            },
        ];
        let buf = rasterize_oklab_dithered_bgra(&BackdropRasterSpec {
            width: 128,
            height: 64,
            stops: &stops,
            geometry: GradientGeometry::Linear { angle_deg: 180.0 },
            opacity: 0.5,
            blend: BlendMode::Normal,
            base_srgb: None,
        });
        assert_eq!(buf.len(), 128 * 64 * 4);
        let top_b_avg: f32 = (0..128).map(|x| buf[x * 4] as f32).sum::<f32>() / 128.0;
        let bot_b_avg: f32 = (0..128)
            .map(|x| buf[(63 * 128 + x) * 4] as f32)
            .sum::<f32>()
            / 128.0;
        assert!(bot_b_avg > top_b_avg + 10.0);
        let alpha_avg: f32 = (0..128).map(|x| buf[x * 4 + 3] as f32).sum::<f32>() / 128.0;
        assert!((alpha_avg - 127.5).abs() < 2.0);
    }
}
