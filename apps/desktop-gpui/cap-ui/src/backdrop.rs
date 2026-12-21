use std::collections::HashMap;
use std::sync::Arc;

use cap_gpui_kernels::backdrop::{
    BackdropRasterSpec, BlendMode as KernelBlendMode, GradientGeometry as KernelGeometry,
    GradientStop as KernelStop, rasterize_oklab_dithered_bgra,
};
use gpui::{
    App, Corners, Global, IntoElement, ParentElement, RenderImage, Styled, Window, canvas, div,
    rgba,
};
use image::{Frame, RgbaImage};
use smallvec::smallvec;

use crate::platform;
use crate::theme::{
    Appearance, BackdropBlendMode, GradientBackdrop, GradientGeometry, Theme, ThemePresetId,
    WindowBackdrop,
};

const BUCKET_STEP: u32 = 128;
const MAX_CACHED_IMAGES: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct BackdropCacheKey {
    preset: ThemePresetId,
    appearance: Appearance,
    bucket_w: u32,
    bucket_h: u32,
    tint_generation: u64,
}

#[derive(Default)]
struct BackdropCache {
    tint_generation: u64,
    entries: HashMap<BackdropCacheKey, Arc<RenderImage>>,
    pending_drop: Vec<Arc<RenderImage>>,
}

impl Global for BackdropCache {}

pub fn invalidate_system_tint(cx: &mut App) {
    let cache = cx.default_global::<BackdropCache>();
    cache.tint_generation = cache.tint_generation.wrapping_add(1);
    let evicted = std::mem::take(&mut cache.entries);
    cache.pending_drop.extend(evicted.into_values());
}

fn bucket_dim(px_value: f32) -> u32 {
    let clamped = px_value.clamp(BUCKET_STEP as f32, 4096.0) as u32;
    clamped.div_ceil(BUCKET_STEP) * BUCKET_STEP
}

fn rasterize_image(
    gradient: GradientBackdrop,
    appearance: Appearance,
    width: u32,
    height: u32,
) -> Option<Arc<RenderImage>> {
    let stops: Vec<KernelStop> = gradient
        .stops
        .iter()
        .map(|s| KernelStop {
            r: s.color.r,
            g: s.color.g,
            b: s.color.b,
            a: s.color.a,
            position: s.position,
        })
        .collect();
    let geometry = match gradient.geometry {
        GradientGeometry::Linear { angle_deg } => KernelGeometry::Linear { angle_deg },
        GradientGeometry::Radial {
            center_x,
            center_y,
            radius,
        } => KernelGeometry::Radial {
            center_x,
            center_y,
            radius,
        },
    };
    let blend = match gradient.blend {
        BackdropBlendMode::Normal => KernelBlendMode::Normal,
        BackdropBlendMode::SoftLight => KernelBlendMode::SoftLight,
        BackdropBlendMode::Overlay => KernelBlendMode::Overlay,
    };
    let base_srgb = match gradient.blend {
        BackdropBlendMode::Normal => None,
        BackdropBlendMode::SoftLight | BackdropBlendMode::Overlay => {
            platform::system_window_background(appearance == Appearance::Dark)
                .map(|c| [c.r, c.g, c.b])
                .or(Some(match appearance {
                    Appearance::Light => [0.95, 0.95, 0.96],
                    Appearance::Dark => [0.11, 0.11, 0.12],
                }))
        }
    };

    let bgra = rasterize_oklab_dithered_bgra(&BackdropRasterSpec {
        width,
        height,
        stops: &stops,
        geometry,
        opacity: gradient.opacity,
        blend,
        base_srgb,
    });
    let buffer = RgbaImage::from_raw(width, height, bgra)?;
    Some(Arc::new(RenderImage::new(smallvec![Frame::new(buffer)])))
}

fn get_or_build(
    preset: ThemePresetId,
    appearance: Appearance,
    gradient: GradientBackdrop,
    width: u32,
    height: u32,
    window: &mut Window,
    cx: &mut App,
) -> Option<Arc<RenderImage>> {
    let cache = cx.default_global::<BackdropCache>();
    for stale in cache.pending_drop.drain(..) {
        let _ = window.drop_image(stale);
    }

    let key = BackdropCacheKey {
        preset,
        appearance,
        bucket_w: width,
        bucket_h: height,
        tint_generation: cache.tint_generation,
    };
    if let Some(existing) = cache.entries.get(&key) {
        return Some(existing.clone());
    }

    let image = rasterize_image(gradient, appearance, width, height)?;
    if cache.entries.len() >= MAX_CACHED_IMAGES
        && let Some(evict_key) = cache.entries.keys().next().copied()
        && let Some(evicted) = cache.entries.remove(&evict_key)
    {
        let _ = window.drop_image(evicted);
    }
    cache.entries.insert(key, image.clone());
    Some(image)
}

pub fn backdrop_layer(theme: &Theme) -> impl IntoElement {
    let preset = theme.preset;
    let appearance = theme.appearance;
    let backdrop = theme.backdrop();
    let base_bg = theme.shell_bg();
    let scrim = match (backdrop, appearance) {
        (WindowBackdrop::NativeWindow, _) => gpui::transparent_black(),
        (WindowBackdrop::Gradient(_), Appearance::Light) => rgba(0xFFFFFF18).into(),
        (WindowBackdrop::Gradient(_), Appearance::Dark) => rgba(0x0000001C).into(),
    };

    div()
        .absolute()
        .inset_0()
        .bg(base_bg)
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, (), window, cx| {
                    let WindowBackdrop::Gradient(gradient) = backdrop else {
                        return;
                    };
                    let w = bucket_dim(f32::from(bounds.size.width));
                    let h = bucket_dim(f32::from(bounds.size.height));
                    let Some(image) = get_or_build(preset, appearance, gradient, w, h, window, cx)
                    else {
                        return;
                    };
                    let _ = window.paint_image(bounds, bounds, Corners::default(), image, 0, false);
                },
            )
            .absolute()
            .inset_0(),
        )
        .child(div().absolute().inset_0().bg(scrim))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bucket_dim_rounds_to_128px_steps() {
        assert_eq!(bucket_dim(10.0), 128);
        assert_eq!(bucket_dim(128.0), 128);
        assert_eq!(bucket_dim(129.0), 256);
        assert_eq!(bucket_dim(1000.0), 1024);
        assert_eq!(bucket_dim(9000.0), 4096);
    }
}
