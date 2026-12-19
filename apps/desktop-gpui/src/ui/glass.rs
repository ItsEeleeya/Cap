use std::{cell::RefCell, rc::Rc, sync::Arc};

use gpui::{
    Bounds, ContentMask, Corners, Div, Hsla, IntoElement, ParentElement, Pixels, RenderImage,
    Styled, Window, canvas, div, fill, hsla, px,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlassKind {
    Regular,
    Clear,
}

pub type Tint = gpui::Rgba;

fn surface_fill(kind: GlassKind, dark: bool, tint: Option<Tint>) -> Hsla {
    if let Some(tint) = tint {
        let mut color = Hsla::from(tint);
        color.a = match kind {
            GlassKind::Regular => tint.a.max(0.72),
            GlassKind::Clear => tint.a.max(0.32),
        };
        return color;
    }
    match (kind, dark) {
        (GlassKind::Regular, true) => hsla(0., 0., 0.14, 0.82),
        (GlassKind::Regular, false) => hsla(0., 0., 0.96, 0.86),
        (GlassKind::Clear, true) => hsla(0., 0., 0.12, 0.45),
        (GlassKind::Clear, false) => hsla(0., 0., 0.98, 0.52),
    }
}

pub fn pane(kind: GlassKind, dark: bool, radius: f32) -> Div {
    pane_with(kind, dark, radius, None, None, false)
}

pub fn pane_tinted(kind: GlassKind, dark: bool, radius: f32, tint: Tint) -> Div {
    pane_with(kind, dark, radius, None, Some(tint), false)
}

pub fn pane_over(kind: GlassKind, dark: bool, radius: f32, backdrop: &Backdrop) -> Div {
    pane_with(kind, dark, radius, Some(backdrop.clone()), None, true)
}

pub fn pane_over_tinted(
    kind: GlassKind,
    dark: bool,
    radius: f32,
    backdrop: &Backdrop,
    tint: Tint,
) -> Div {
    pane_with(kind, dark, radius, Some(backdrop.clone()), Some(tint), true)
}

fn pane_with(
    kind: GlassKind,
    dark: bool,
    radius: f32,
    backdrop: Option<Backdrop>,
    tint: Option<Tint>,
    edge: bool,
) -> Div {
    let fill_color = surface_fill(kind, dark, tint);
    let (outer, inner) = edge_lines(dark);
    let pane = div().relative().rounded(px(radius)).child(
        canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                if let Some(backdrop) = &backdrop {
                    backdrop.prepare(window, bounds, radius);
                }
                let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                if width <= 0. || height <= 0. {
                    return;
                }
                let radius = radius.min(width / 2.).min(height / 2.);
                window.paint_quad(fill(bounds, fill_color).corner_radii(px(radius)));
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full(),
    );
    if !edge {
        return pane;
    }
    pane.child(
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .rounded(px(radius))
            .border_1()
            .border_color(outer),
    )
    .child(
        div()
            .absolute()
            .top(px(1.))
            .left(px(1.))
            .right(px(1.))
            .bottom(px(1.))
            .rounded(px((radius - 1.).max(0.)))
            .border_1()
            .border_color(inner),
    )
}

fn edge_lines(dark: bool) -> (Hsla, Hsla) {
    if dark {
        (gpui::hsla(0., 0., 0., 0.28), gpui::hsla(0., 0., 1., 0.14))
    } else {
        (gpui::hsla(0., 0., 0., 0.1), gpui::hsla(0., 0., 1., 0.45))
    }
}

#[derive(Clone)]
pub struct Backdrop(Rc<RefCell<BackdropState>>);

struct BackdropState {
    image: Option<Arc<RenderImage>>,
    image_bounds: Bounds<Pixels>,
    fallback: Hsla,
    asked: Vec<Bounds<Pixels>>,
    painted: Vec<Bounds<Pixels>>,
    retired: Vec<Arc<RenderImage>>,
    lent: bool,
}

const SLACK: f32 = 24.;

impl Backdrop {
    pub fn new(fallback: Hsla) -> Self {
        Self(Rc::new(RefCell::new(BackdropState {
            image: None,
            image_bounds: Bounds::default(),
            fallback,
            asked: Vec::new(),
            painted: Vec::new(),
            retired: Vec::new(),
            lent: false,
        })))
    }

    pub fn set_fallback(&self, fallback: Hsla) {
        self.0.borrow_mut().fallback = fallback;
    }

    pub fn has_image(&self) -> bool {
        self.0.borrow().image.is_some()
    }

    pub fn image(&self) -> Option<Arc<RenderImage>> {
        self.0.borrow().image.clone()
    }

    pub fn set_image(&self, image: Option<Arc<RenderImage>>, bounds: Bounds<Pixels>) {
        self.replace_image(image, bounds, false);
    }

    pub fn lend_image(&self, image: Arc<RenderImage>, bounds: Bounds<Pixels>) {
        self.replace_image(Some(image), bounds, true);
    }

    fn replace_image(&self, image: Option<Arc<RenderImage>>, bounds: Bounds<Pixels>, lent: bool) {
        let mut state = self.0.borrow_mut();
        if let Some(old) = std::mem::replace(&mut state.image, image)
            && !state.lent
        {
            state.retired.push(old);
        }
        state.lent = lent && state.image.is_some();
        state.image_bounds = bounds;
    }

    pub fn layer(&self) -> impl IntoElement {
        let backdrop = self.clone();
        canvas(
            |_, _, _| {},
            move |_, _, window, _| {
                let mut state = backdrop.0.borrow_mut();
                for image in state.retired.drain(..) {
                    let _ = window.drop_image(image);
                }
                let asked = std::mem::take(&mut state.asked);
                state.painted = asked;
                let Some(image) = state.image.clone() else {
                    return;
                };
                let image_bounds = state.image_bounds;
                for region in &state.painted {
                    let Some(visible) = clip(region.dilate(px(SLACK)), image_bounds) else {
                        continue;
                    };
                    window.with_content_mask(Some(ContentMask { bounds: visible }), |window| {
                        let _ = window.paint_image(
                            visible,
                            image_bounds,
                            Corners::default(),
                            image.clone(),
                            0,
                            false,
                        );
                    });
                }
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }

    fn prepare(&self, window: &mut Window, bounds: Bounds<Pixels>, radius: f32) {
        let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
        if width <= 0. || height <= 0. {
            return;
        }
        let region = bounds.dilate(px(SLACK));
        let mut state = self.0.borrow_mut();
        state.asked.push(region);
        let covered = state.image.is_some()
            && state
                .painted
                .iter()
                .any(|painted| contains(painted.dilate(px(SLACK)), region));
        if covered {
            return;
        }
        if state.image.is_some() {
            window.request_animation_frame();
        }
        let radius = radius.min(width / 2.).min(height / 2.);
        window.paint_quad(fill(bounds, state.fallback).corner_radii(px(radius)));
    }
}

fn contains(outer: Bounds<Pixels>, inner: Bounds<Pixels>) -> bool {
    outer.origin.x <= inner.origin.x
        && outer.origin.y <= inner.origin.y
        && outer.bottom_right().x >= inner.bottom_right().x
        && outer.bottom_right().y >= inner.bottom_right().y
}

fn clip(region: Bounds<Pixels>, to: Bounds<Pixels>) -> Option<Bounds<Pixels>> {
    let clipped = region.intersect(&to);
    (clipped.size.width > px(0.) && clipped.size.height > px(0.)).then_some(clipped)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn still() -> Arc<RenderImage> {
        Arc::new(RenderImage::new(smallvec::smallvec![image::Frame::new(
            image::RgbaImage::new(1, 1)
        )]))
    }

    fn retired(backdrop: &Backdrop) -> Vec<Arc<RenderImage>> {
        backdrop.0.borrow().retired.clone()
    }

    #[test]
    fn a_lent_image_is_never_freed_by_the_backdrop() {
        let backdrop = Backdrop::new(gpui::hsla(0., 0., 0., 1.));
        let frozen = still();
        backdrop.lend_image(frozen.clone(), Bounds::default());
        backdrop.set_image(None, Bounds::default());
        assert!(!backdrop.has_image());
        assert!(retired(&backdrop).is_empty());

        backdrop.lend_image(frozen.clone(), Bounds::default());
        let own = still();
        backdrop.set_image(Some(own.clone()), Bounds::default());
        assert!(retired(&backdrop).is_empty());
    }

    #[test]
    fn the_backdrop_frees_its_own_captures() {
        let backdrop = Backdrop::new(gpui::hsla(0., 0., 0., 1.));
        let own = still();
        backdrop.set_image(Some(own.clone()), Bounds::default());
        backdrop.lend_image(still(), Bounds::default());
        let retired = retired(&backdrop);
        assert_eq!(retired.len(), 1);
        assert!(Arc::ptr_eq(&retired[0], &own));
    }
}
