use std::path::PathBuf;

use image::{ImageFormat, Luma, Rgba, RgbaImage};

const RETINA_SCALE: f32 = 2.0;
const CONTINUOUS_SMOOTHING: f32 = 0.6;
const ANTIALIAS_THRESHOLD: f32 = 0.5;

#[derive(Clone, Copy)]
struct TestCase {
    label: &'static str,
    golden_filename: &'static str,
    golden_png: &'static [u8],
    width_pt: f32,
    height_pt: f32,
    radius_pt: f32,
    is_capsule: bool,
}

const TEST_CASES: &[TestCase] = &[
    TestCase {
        label: "120x80 r=6",
        golden_filename: "120x80_r6.png",
        golden_png: include_bytes!("../tests/fixtures/corner_curve/120x80_r6.png"),
        width_pt: 120.0,
        height_pt: 80.0,
        radius_pt: 6.0,
        is_capsule: false,
    },
    TestCase {
        label: "120x80 r=10",
        golden_filename: "120x80_r10.png",
        golden_png: include_bytes!("../tests/fixtures/corner_curve/120x80_r10.png"),
        width_pt: 120.0,
        height_pt: 80.0,
        radius_pt: 10.0,
        is_capsule: false,
    },
    TestCase {
        label: "120x80 r=16",
        golden_filename: "120x80_r16.png",
        golden_png: include_bytes!("../tests/fixtures/corner_curve/120x80_r16.png"),
        width_pt: 120.0,
        height_pt: 80.0,
        radius_pt: 16.0,
        is_capsule: false,
    },
    TestCase {
        label: "120x80 r=24",
        golden_filename: "120x80_r24.png",
        golden_png: include_bytes!("../tests/fixtures/corner_curve/120x80_r24.png"),
        width_pt: 120.0,
        height_pt: 80.0,
        radius_pt: 24.0,
        is_capsule: false,
    },
    TestCase {
        label: "160x44 r=22 (capsule)",
        golden_filename: "160x44_r22_capsule.png",
        golden_png: include_bytes!("../tests/fixtures/corner_curve/160x44_r22_capsule.png"),
        width_pt: 160.0,
        height_pt: 44.0,
        radius_pt: 22.0,
        is_capsule: true,
    },
];

fn quad_sdf_circular(
    corner_center_to_point_x: f32,
    corner_center_to_point_y: f32,
    corner_radius: f32,
) -> f32 {
    if corner_radius == 0.0 {
        return corner_center_to_point_x.max(corner_center_to_point_y);
    }
    let dx = corner_center_to_point_x.max(0.0);
    let dy = corner_center_to_point_y.max(0.0);
    let outside = (dx * dx + dy * dy).sqrt();
    let inside = corner_center_to_point_x
        .max(corner_center_to_point_y)
        .min(0.0);
    outside + inside - corner_radius
}

fn project_cubic_bezier(
    px: f32,
    py: f32,
    p0: (f32, f32),
    p1: (f32, f32),
    p2: (f32, f32),
    p3: (f32, f32),
    s_init: f32,
) -> f32 {
    let c0x = p0.0;
    let c0y = p0.1;
    let c1x = 3.0 * (p1.0 - p0.0);
    let c1y = 3.0 * (p1.1 - p0.1);
    let c2x = 3.0 * (p2.0 - 2.0 * p1.0 + p0.0);
    let c2y = 3.0 * (p2.1 - 2.0 * p1.1 + p0.1);
    let c3x = p3.0 - 3.0 * p2.0 + 3.0 * p1.0 - p0.0;
    let c3y = p3.1 - 3.0 * p2.1 + 3.0 * p1.1 - p0.1;

    let mut s = s_init.clamp(0.0, 1.0);
    for _ in 0..3 {
        let s2 = s * s;
        let bx = c0x + c1x * s + c2x * s2 + c3x * s2 * s;
        let by = c0y + c1y * s + c2y * s2 + c3y * s2 * s;
        let dbx = c1x + 2.0 * c2x * s + 3.0 * c3x * s2;
        let dby = c1y + 2.0 * c2y * s + 3.0 * c3y * s2;
        let d2bx = 2.0 * c2x + 6.0 * c3x * s;
        let d2by = 2.0 * c2y + 6.0 * c3y * s;

        let rx = bx - px;
        let ry = by - py;
        let grad = rx * dbx + ry * dby;
        let hess = (dbx * dbx + dby * dby + rx * d2bx + ry * d2by).max(1e-6);
        s = (s - grad / hess).clamp(0.0, 1.0);
    }

    let s2 = s * s;
    let bx = c0x + c1x * s + c2x * s2 + c3x * s2 * s;
    let by = c0y + c1y * s + c2y * s2 + c3y * s2 * s;
    let dbx = c1x + 2.0 * c2x * s + 3.0 * c3x * s2;
    let dby = c1y + 2.0 * c2y * s + 3.0 * c3y * s2;

    let dist = ((px - bx) * (px - bx) + (py - by) * (py - by)).sqrt();
    let cross = (px - bx) * dby - (py - by) * dbx;
    if cross >= 0.0 { dist } else { -dist }
}

fn bilerp(c00: f32, c10: f32, c01: f32, c11: f32, tx: f32, ty: f32) -> f32 {
    let a = c00 + (c10 - c00) * tx;
    let b = c01 + (c11 - c01) * tx;
    a + (b - a) * ty
}

fn quad_sdf_continuous(
    corner_to_point_x: f32,
    corner_to_point_y: f32,
    half_w: f32,
    half_h: f32,
    corner_radius: f32,
    corner_smoothing: f32,
) -> f32 {
    let r = corner_radius.min(half_w.min(half_h));
    if r <= 0.0 {
        return corner_to_point_x.max(corner_to_point_y);
    }

    let base_smoothing = corner_smoothing.clamp(0.0, 1.0);
    if base_smoothing <= 1e-4 {
        return quad_sdf_circular(corner_to_point_x + r, corner_to_point_y + r, r);
    }

    let u = -corner_to_point_x;
    let v = -corner_to_point_y;

    let target_p = 1.0 + (1.528665 - 1.0) * (base_smoothing / 0.6);
    let denom = (target_p - 1.0).max(1e-6);

    let px_extent = (r * target_p).min(half_w);
    let py_extent = (r * target_p).min(half_h);
    let tx = (((px_extent / r) - 1.0) / denom).clamp(0.0, 1.0);
    let ty = (((py_extent / r) - 1.0) / denom).clamp(0.0, 1.0);

    let p0x = 0.0;
    let p0y = r * bilerp(1.0, 1.0, 1.277984, 1.528665, tx, ty);
    let p1x = 0.0;
    let p1y = r * bilerp(0.942337, 0.942337, 1.187061, 1.088493, tx, ty);
    let p2x = 0.0;
    let p2y = r * bilerp(0.810506, 0.810506, 0.845180, 0.868407, tx, ty);
    let p3x = r * bilerp(0.075096, 0.075096, 0.075020, 0.074911, tx, ty);
    let p3y = r * bilerp(0.620621, 0.620621, 0.629635, 0.631494, tx, ty);

    let q0x = p3x;
    let q0y = p3y;
    let q1x = r * bilerp(0.169403, 0.169403, 0.161973, 0.169060, tx, ty);
    let q1y = r * bilerp(0.382159, 0.382159, 0.379806, 0.372824, tx, ty);
    let q2x = r * bilerp(0.382159, 0.379806, 0.382159, 0.372824, tx, ty);
    let q2y = r * bilerp(0.169403, 0.161973, 0.169403, 0.169060, tx, ty);
    let q3x = r * bilerp(0.620621, 0.629635, 0.620621, 0.631494, tx, ty);
    let q3y = r * bilerp(0.075096, 0.075020, 0.075096, 0.074911, tx, ty);

    let r0x = q3x;
    let r0y = q3y;
    let r1x = r * bilerp(0.810506, 0.845180, 0.810506, 0.868407, tx, ty);
    let r1y = 0.0;
    let r2x = r * bilerp(0.942337, 1.187061, 0.942337, 1.088493, tx, ty);
    let r2y = 0.0;
    let r3x = r * bilerp(1.0, 1.277984, 1.0, 1.528665, tx, ty);
    let r3y = 0.0;

    if u >= r3x && v >= p0y {
        return -u.min(v);
    }
    if v >= p0y {
        return -u;
    }
    if u >= r3x {
        return -v;
    }

    let n0_x = q0y - q1y;
    let n0_y = q1x - q0x;
    let n1_x = q2y - q3y;
    let n1_y = q3x - q2x;

    let side0 = (u - q0x) * n0_y - (v - q0y) * n0_x;
    if side0 < 0.0 {
        let s0 = (p0y - v) / (p0y - p3y).max(1e-6);
        return project_cubic_bezier(u, v, (p0x, p0y), (p1x, p1y), (p2x, p2y), (p3x, p3y), s0);
    }

    let side1 = (u - q3x) * n1_y - (v - q3y) * n1_x;
    if side1 > 0.0 {
        let s0 = (u - r0x) / (r3x - r0x).max(1e-6);
        return project_cubic_bezier(u, v, (r0x, r0y), (r1x, r1y), (r2x, r2y), (r3x, r3y), s0);
    }

    let dx = q3x - q0x;
    let dy = q3y - q0y;
    let len2 = (dx * dx + dy * dy).max(1e-6);
    let s0 = ((u - q0x) * dx + (v - q0y) * dy) / len2;
    project_cubic_bezier(u, v, (q0x, q0y), (q1x, q1y), (q2x, q2y), (q3x, q3y), s0)
}

fn rasterize_gpui_sdf(
    width_px: usize,
    height_px: usize,
    corner_radius_px: f32,
    corner_smoothing: f32,
) -> (Vec<f32>, Vec<f32>) {
    let half_w = width_px as f32 * 0.5;
    let half_h = height_px as f32 * 0.5;
    let use_continuous = corner_smoothing > 0.0 && corner_radius_px > 0.0;

    let mut sdfs = Vec::with_capacity(width_px * height_px);
    let mut alpha = Vec::with_capacity(width_px * height_px);
    for y in 0..height_px {
        let py = y as f32 + 0.5;
        let cy = py - half_h;
        let corner_to_point_y = cy.abs() - half_h;

        for x in 0..width_px {
            let px = x as f32 + 0.5;
            let cx = px - half_w;
            let corner_to_point_x = cx.abs() - half_w;

            let outer_sdf = if use_continuous {
                quad_sdf_continuous(
                    corner_to_point_x,
                    corner_to_point_y,
                    half_w,
                    half_h,
                    corner_radius_px,
                    corner_smoothing,
                )
            } else {
                quad_sdf_circular(
                    corner_to_point_x + corner_radius_px,
                    corner_to_point_y + corner_radius_px,
                    corner_radius_px,
                )
            };

            sdfs.push(outer_sdf);
            alpha.push((ANTIALIAS_THRESHOLD - outer_sdf).clamp(0.0, 1.0));
        }
    }
    (sdfs, alpha)
}

#[cfg(target_os = "macos")]
fn rasterize_macos_native_continuous(
    width_pt: f32,
    height_pt: f32,
    radius_pt: f32,
    scale: f32,
) -> Vec<f32> {
    use objc2_core_graphics::{
        CGBitmapContextCreate, CGColor, CGColorSpace, CGContext, CGImageAlphaInfo,
    };
    use objc2_foundation::{NSPoint, NSRect, NSSize};
    use objc2_quartz_core::{CALayer, kCACornerCurveContinuous};

    let width_px = (width_pt * scale).round() as usize;
    let height_px = (height_pt * scale).round() as usize;
    let bytes_per_row = width_px * 4;
    let mut buffer = vec![0u8; bytes_per_row * height_px];

    let color_space = CGColorSpace::new_device_rgb().expect("CGColorSpace::new_device_rgb");
    let ctx = unsafe {
        CGBitmapContextCreate(
            buffer.as_mut_ptr().cast(),
            width_px,
            height_px,
            8,
            bytes_per_row,
            Some(&color_space),
            CGImageAlphaInfo::PremultipliedLast.0,
        )
    }
    .expect("CGBitmapContextCreate");

    CGContext::scale_ctm(Some(&ctx), scale as f64, scale as f64);

    let bounds = NSRect::new(
        NSPoint::ZERO,
        NSSize::new(width_pt as f64, height_pt as f64),
    );
    let layer = CALayer::new();
    layer.setBounds(bounds);
    layer.setFrame(bounds);
    layer.setContentsScale(scale as f64);
    layer.setCornerRadius(radius_pt as f64);
    layer.setCornerCurve(unsafe { kCACornerCurveContinuous });
    let white = CGColor::new_srgb(1.0, 1.0, 1.0, 1.0);
    layer.setBackgroundColor(Some(&white));
    layer.renderInContext(&ctx);

    drop(ctx);

    buffer
        .chunks_exact(4)
        .map(|px| px[3] as f32 / 255.0)
        .collect()
}

#[cfg(target_os = "macos")]
fn rasterize_swiftui_capsule(width_pt: f32, height_pt: f32, scale: f32) -> Option<Vec<f32>> {
    let swift_bin = std::path::Path::new("/usr/bin/swift");
    if !swift_bin.exists() {
        return None;
    }

    let tmp_path =
        std::env::temp_dir().join(format!("cap_swiftui_capsule_{}.png", std::process::id()));

    let script = r#"
import SwiftUI
import AppKit

let env = ProcessInfo.processInfo.environment
guard
    let wStr = env["CAP_CAPSULE_W"], let w = Double(wStr),
    let hStr = env["CAP_CAPSULE_H"], let h = Double(hStr),
    let sStr = env["CAP_CAPSULE_SCALE"], let scale = Double(sStr),
    let outPath = env["CAP_CAPSULE_OUT"]
else {
    exit(1)
}

MainActor.assumeIsolated {
    let view = Capsule(style: .continuous)
        .fill(Color.white)
        .frame(width: w, height: h)
        .background(Color.black)
    let renderer = ImageRenderer(content: view)
    renderer.scale = scale
    guard let cgImage = renderer.cgImage else { exit(1) }
    let rep = NSBitmapImageRep(cgImage: cgImage)
    guard let png = rep.representation(using: .png, properties: [:]) else { exit(1) }
    do {
        try png.write(to: URL(fileURLWithPath: outPath))
    } catch {
        exit(1)
    }
}
"#;

    let output = std::process::Command::new(swift_bin)
        .arg("-e")
        .arg(script)
        .env("CAP_CAPSULE_W", width_pt.to_string())
        .env("CAP_CAPSULE_H", height_pt.to_string())
        .env("CAP_CAPSULE_SCALE", scale.to_string())
        .env("CAP_CAPSULE_OUT", &tmp_path)
        .output()
        .ok()?;

    if !output.status.success() {
        let _ = std::fs::remove_file(&tmp_path);
        return None;
    }

    let img = image::open(&tmp_path).ok()?.to_rgb8();
    let _ = std::fs::remove_file(&tmp_path);

    let expected_w = (width_pt * scale).round() as u32;
    let expected_h = (height_pt * scale).round() as u32;
    if img.width() != expected_w || img.height() != expected_h {
        return None;
    }

    Some(img.pixels().map(|px| px[0] as f32 / 255.0).collect())
}

#[cfg(target_os = "macos")]
fn golden_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/corner_curve")
}

#[cfg(target_os = "macos")]
fn save_golden_mask(path: &std::path::Path, width_px: usize, height_px: usize, mask: &[f32]) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("create golden fixture dir");
    }
    let bytes: Vec<u8> = mask
        .iter()
        .map(|&v| (v * 255.0).round().clamp(0.0, 255.0) as u8)
        .collect();
    let img = image::GrayImage::from_raw(width_px as u32, height_px as u32, bytes)
        .expect("construct golden GrayImage");
    img.save_with_format(path, ImageFormat::Png)
        .expect("save golden PNG");
}

fn decode_golden_mask(bytes: &[u8], width_px: usize, height_px: usize) -> Vec<f32> {
    let img = image::load_from_memory_with_format(bytes, ImageFormat::Png)
        .expect("decode golden PNG")
        .into_luma8();
    assert_eq!(img.width(), width_px as u32);
    assert_eq!(img.height(), height_px as u32);
    img.pixels().map(|Luma([v])| *v as f32 / 255.0).collect()
}

fn load_or_update_golden_mask(case: TestCase, width_px: usize, height_px: usize) -> Vec<f32> {
    if std::env::var("CAP_UPDATE_CORNER_GOLDEN").as_deref() == Ok("1") {
        #[cfg(target_os = "macos")]
        {
            let mask = if case.is_capsule {
                rasterize_swiftui_capsule(case.width_pt, case.height_pt, RETINA_SCALE)
                    .expect("SwiftUI Capsule(style: .continuous) failed")
            } else {
                rasterize_macos_native_continuous(
                    case.width_pt,
                    case.height_pt,
                    case.radius_pt,
                    RETINA_SCALE,
                )
            };
            let path = golden_dir().join(case.golden_filename);
            save_golden_mask(&path, width_px, height_px, &mask);
            return mask;
        }
        #[cfg(not(target_os = "macos"))]
        {
            panic!(
                "CAP_UPDATE_CORNER_GOLDEN=1 is only supported on macOS (cannot regenerate {})",
                case.golden_filename
            );
        }
    }

    decode_golden_mask(case.golden_png, width_px, height_px)
}

struct Metrics {
    mae: f32,
    iou: f32,
    mismatch_px: usize,
    max_diff: f32,
    non_fringe_mismatch_px: usize,
}

fn compare_masks(a: &[f32], b: &[f32], sdfs: &[f32]) -> Metrics {
    assert_eq!(a.len(), b.len());
    assert_eq!(a.len(), sdfs.len());
    let mut abs_sum = 0.0_f64;
    let mut intersection = 0_usize;
    let mut union = 0_usize;
    let mut mismatch_px = 0_usize;
    let mut max_diff = 0.0_f32;
    let mut non_fringe_mismatch_px = 0_usize;

    for ((&va, &vb), &d) in a.iter().zip(b.iter()).zip(sdfs.iter()) {
        let diff = (va - vb).abs();
        abs_sum += diff as f64;
        if diff > max_diff {
            max_diff = diff;
        }
        if diff > 0.05 {
            mismatch_px += 1;
        }
        if d.abs() >= 1.0 && diff > 0.0 {
            non_fringe_mismatch_px += 1;
        }
        let ba = va >= 0.5;
        let bb = vb >= 0.5;
        if ba && bb {
            intersection += 1;
        }
        if ba || bb {
            union += 1;
        }
    }

    Metrics {
        mae: (abs_sum / a.len() as f64) as f32,
        iou: if union == 0 {
            1.0
        } else {
            intersection as f32 / union as f32
        },
        mismatch_px,
        max_diff,
        non_fringe_mismatch_px,
    }
}

fn comparison_output_path() -> Option<PathBuf> {
    if let Ok(custom) = std::env::var("CAP_CORNER_TEST_IMAGE_PATH") {
        let trimmed = custom.trim();
        if !trimmed.is_empty() {
            return Some(PathBuf::from(trimmed));
        }
    }
    if std::env::var("CAP_SAVE_CORNER_TEST_IMAGE").as_deref() == Ok("1") {
        return Some(
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/corner-curve-comparison.png"),
        );
    }
    None
}

fn blend_white_on_bg(bg: [u8; 3], alpha: f32) -> Rgba<u8> {
    let a = alpha.clamp(0.0, 1.0);
    let r = (bg[0] as f32 * (1.0 - a) + 245.0 * a).round() as u8;
    let g = (bg[1] as f32 * (1.0 - a) + 247.0 * a).round() as u8;
    let b = (bg[2] as f32 * (1.0 - a) + 255.0 * a).round() as u8;
    Rgba([r, g, b, 255])
}

fn blend_diff_on_bg(bg: [u8; 3], diff: f32) -> Rgba<u8> {
    let a = diff.clamp(0.0, 1.0);
    let r = (bg[0] as f32 * (1.0 - a) + 255.0 * a).round() as u8;
    let g = (bg[1] as f32 * (1.0 - a) + 72.0 * a).round() as u8;
    let b = (bg[2] as f32 * (1.0 - a) + 64.0 * a).round() as u8;
    Rgba([r, g, b, 255])
}

fn save_comparison_image(
    path: &PathBuf,
    rows: &[(TestCase, usize, usize, Vec<f32>, Vec<f32>, Vec<f32>)],
) {
    let pad = 16_u32;
    let col_gap = 16_u32;
    let row_gap = 16_u32;
    let max_w = rows.iter().map(|r| r.1 as u32).max().unwrap_or(0);
    let total_h: u32 = rows.iter().map(|r| r.2 as u32).sum::<u32>()
        + row_gap * (rows.len().saturating_sub(1) as u32)
        + pad * 2;
    let total_w = pad * 2 + max_w * 4 + col_gap * 3;
    let bg = [20_u8, 20_u8, 26_u8];

    let mut img = RgbaImage::from_pixel(total_w, total_h, Rgba([bg[0], bg[1], bg[2], 255]));
    let mut y_offset = pad;

    for (_case, w, h, circular, continuous, native) in rows {
        let w_u32 = *w as u32;
        let h_u32 = *h as u32;
        let col_x_pad = (max_w - w_u32) / 2;

        for py in 0..h_u32 {
            for px in 0..w_u32 {
                let idx = (py as usize) * *w + (px as usize);
                let c_val = circular[idx];
                let k_val = continuous[idx];
                let n_val = native[idx];
                let diff = (k_val - n_val).abs();

                let x0 = pad + col_x_pad + px;
                let x1 = pad + (max_w + col_gap) + col_x_pad + px;
                let x2 = pad + (max_w + col_gap) * 2 + col_x_pad + px;
                let x3 = pad + (max_w + col_gap) * 3 + col_x_pad + px;
                let y = y_offset + py;

                img.put_pixel(x0, y, blend_white_on_bg(bg, c_val));
                img.put_pixel(x1, y, blend_white_on_bg(bg, k_val));
                img.put_pixel(x2, y, blend_white_on_bg(bg, n_val));
                img.put_pixel(x3, y, blend_diff_on_bg(bg, diff));
            }
        }

        y_offset += h_u32 + row_gap;
    }

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("create comparison image parent dir");
    }
    img.save(path).expect("save comparison PNG");
    println!("Saved corner curve comparison image: {}", path.display());
}

#[test]
fn continuous_corner_matches_macos_native_calayer() {
    let mut rendered_rows = Vec::with_capacity(TEST_CASES.len());
    let mut failures = Vec::new();

    for &case in TEST_CASES {
        let width_px = (case.width_pt * RETINA_SCALE).round() as usize;
        let height_px = (case.height_pt * RETINA_SCALE).round() as usize;
        let radius_px = case.radius_pt * RETINA_SCALE;

        let (_, circular) = rasterize_gpui_sdf(width_px, height_px, radius_px, 0.0);
        let (sdfs, continuous) =
            rasterize_gpui_sdf(width_px, height_px, radius_px, CONTINUOUS_SMOOTHING);
        let native = load_or_update_golden_mask(case, width_px, height_px);

        let circ_vs_native = compare_masks(&circular, &native, &sdfs);
        let cont_vs_native = compare_masks(&continuous, &native, &sdfs);
        let cont_vs_circ = compare_masks(&continuous, &circular, &sdfs);

        println!(
            "{:<22} | cont vs golden: MAE={:.6} IoU={:.5} diff_px={:<4} max_diff={:.4} non_fringe_err={:<2} | circ vs golden: MAE={:.6} IoU={:.5} diff_px={:<4} | cont vs circ: MAE={:.6}",
            case.label,
            cont_vs_native.mae,
            cont_vs_native.iou,
            cont_vs_native.mismatch_px,
            cont_vs_native.max_diff,
            cont_vs_native.non_fringe_mismatch_px,
            circ_vs_native.mae,
            circ_vs_native.iou,
            circ_vs_native.mismatch_px,
            cont_vs_circ.mae,
        );

        if cont_vs_native.non_fringe_mismatch_px != 0 {
            failures.push(format!(
                "{}: expected 0 mismatched pixels outside 1px AA fringe (|sdf| >= 1.0), got {}",
                case.label, cont_vs_native.non_fringe_mismatch_px
            ));
        }

        if cont_vs_native.mae >= circ_vs_native.mae {
            failures.push(format!(
                "{}: expected Cap Continuous (MAE={}) to be closer to macOS Native than Circular (MAE={})",
                case.label, cont_vs_native.mae, circ_vs_native.mae
            ));
        }

        if case.is_capsule {
            if !(cont_vs_native.mae < 0.0003
                && cont_vs_native.iou >= 0.9997
                && cont_vs_native.max_diff < 0.13)
            {
                failures.push(format!(
                    "{}: capsule Cap Continuous diverged from macOS Native (MAE={}, IoU={}, max_diff={})",
                    case.label,
                    cont_vs_native.mae,
                    cont_vs_native.iou,
                    cont_vs_native.max_diff
                ));
            }
            if !(cont_vs_circ.mae < 0.005 && cont_vs_circ.iou > 0.995) {
                failures.push(format!(
                    "{}: capsule Cap Continuous diverged from Circular capsule (MAE={}, IoU={})",
                    case.label, cont_vs_circ.mae, cont_vs_circ.iou
                ));
            }
        } else if !(cont_vs_native.mae < 0.0002
            && cont_vs_native.iou >= 0.9995
            && cont_vs_native.max_diff < 0.07)
        {
            failures.push(format!(
                "{}: Cap Continuous exceeded tolerance vs macOS Native (MAE={}, IoU={}, max_diff={})",
                case.label, cont_vs_native.mae, cont_vs_native.iou, cont_vs_native.max_diff
            ));
        }

        rendered_rows.push((case, width_px, height_px, circular, continuous, native));
    }

    if let Some(out_path) = comparison_output_path() {
        save_comparison_image(&out_path, &rendered_rows);
    }

    assert!(
        failures.is_empty(),
        "corner curve accuracy failures:\n{}",
        failures.join("\n")
    );
}
