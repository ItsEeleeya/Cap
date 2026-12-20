#![allow(non_snake_case)]

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::ptr;
use std::rc::{Rc, Weak};
use std::time::Instant;

use gpui::{AssetSource, point, px};
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2::{DeclaredClass, MainThreadOnly, Message, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua,
    NSColor, NSColorSpace, NSFont, NSFontAttributeName, NSFontWeightMedium, NSFontWeightSemibold,
    NSForegroundColorAttributeName, NSGraphicsContext, NSStringDrawing, NSView,
};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGBitmapContextCreateImage, CGColor, CGColorSpace, CGImageAlphaInfo,
    CGMutablePath,
};
use objc2_foundation::{
    MainThreadMarker, NSArray, NSDictionary, NSNumber, NSObject, NSObjectNSKeyValueCoding, NSPoint,
    NSRect, NSSize, NSString, ns_string,
};
use objc2_quartz_core::{
    CAGradientLayer, CALayer, CAShapeLayer, CATransaction, CATransform3D, CATransform3DIdentity,
    kCACornerCurveContinuous, kCAFillRuleEvenOdd, kCAGradientLayerRadial, kCAGravityCenter,
};

use super::super::{FloatingSegmentedParams, GlassReflection, NativeFloatingSegmentedConfig};
use super::{
    CapGlassLensView, GlassEffectRuntime, LensStack, extended_srgb, is_solarium_os,
    mark_glass_view_failed, perform_alignment_haptic, set_bool, set_f64_path,
};
use crate::ui::solarium_segmented::{CompositionMode, SegmentedMotionState};

unsafe extern "C" {
    static NSRunLoopCommonModes: &'static NSString;
}

thread_local! {
    static NATIVE_SEGMENTED_HOSTS: RefCell<HashMap<u64, Weak<RefCell<FloatingSegmentedHost>>>> =
        RefCell::new(HashMap::new());
}

pub(super) fn register_native_host(host_id: u64, host: &Rc<RefCell<FloatingSegmentedHost>>) {
    NATIVE_SEGMENTED_HOSTS.with(|map| {
        map.borrow_mut().insert(host_id, Rc::downgrade(host));
    });
}

fn with_native_host<R>(host_id: u64, f: impl FnOnce(&mut FloatingSegmentedHost) -> R) -> Option<R> {
    let rc =
        NATIVE_SEGMENTED_HOSTS.with(|map| map.borrow().get(&host_id).and_then(Weak::upgrade))?;
    let mut host = rc.borrow_mut();
    Some(f(&mut host))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PressPhase {
    Began,
    Changed,
    Ended,
}

impl PressPhase {
    fn from_ns_state(state: isize) -> Option<Self> {
        match state {
            1 => Some(Self::Began),
            2 => Some(Self::Changed),
            3 | 4 | 5 => Some(Self::Ended),
            _ => None,
        }
    }
}

fn handle_native_press(host_id: u64, state: isize, loc: NSPoint) {
    let Some(phase) = PressPhase::from_ns_state(state) else {
        return;
    };
    let pending_select: Option<(Rc<dyn Fn(usize) + 'static>, usize)> =
        with_native_host(host_id, |host| host.handle_press_event(phase, loc)).flatten();
    if let Some((cb, idx)) = pending_select {
        cb(idx);
    }
}

fn handle_native_display_link(host_id: u64) {
    let _ = with_native_host(host_id, |host| {
        host.tick_native_and_apply(Instant::now());
    });
}

pub(super) struct FloatingSegmentedViewIvars {
    host_id: Cell<u64>,
    interactive: Cell<bool>,
}

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = FloatingSegmentedViewIvars]
    pub(super) struct CapFloatingSegmentedView;

    impl CapFloatingSegmentedView {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(hitTest:))]
        fn hit_test(&self, point: NSPoint) -> *mut NSView {
            if !self.ivars().interactive.get() || self.isHidden() {
                return ptr::null_mut();
            }
            let superview = unsafe { self.superview() };
            let local = self.convertPoint_fromView(point, superview.as_deref());
            let bounds = self.bounds();
            if local.x >= bounds.origin.x
                && local.x <= bounds.origin.x + bounds.size.width
                && local.y >= bounds.origin.y
                && local.y <= bounds.origin.y + bounds.size.height
            {
                (self as *const CapFloatingSegmentedView as *mut CapFloatingSegmentedView)
                    .cast::<NSView>()
            } else {
                ptr::null_mut()
            }
        }

        #[unsafe(method(handlePress:))]
        fn handle_press(&self, recognizer: &NSObject) {
            let host_id = self.ivars().host_id.get();
            let state: isize = unsafe { msg_send![recognizer, state] };
            let loc: NSPoint = unsafe { msg_send![recognizer, locationInView: self] };
            handle_native_press(host_id, state, loc);
        }

        #[unsafe(method(onDisplayLink:))]
        fn on_display_link(&self, _link: &NSObject) {
            let host_id = self.ivars().host_id.get();
            handle_native_display_link(host_id);
        }
    }
);

impl CapFloatingSegmentedView {
    fn new(mtm: MainThreadMarker, host_id: u64) -> Retained<Self> {
        let this = mtm.alloc::<Self>().set_ivars(FloatingSegmentedViewIvars {
            host_id: Cell::new(host_id),
            interactive: Cell::new(false),
        });
        let view: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] };
        view.setWantsLayer(true);
        if let Some(layer) = view.layer() {
            layer.setMasksToBounds(false);
        }
        view.setHidden(true);
        view
    }

    fn set_interactive(&self, interactive: bool) {
        self.ivars().interactive.set(interactive);
    }

    fn attach_press_recognizer(&self) -> Option<Retained<NSObject>> {
        let cls = AnyClass::get(c"NSPressGestureRecognizer")?;
        let alloc: *mut NSObject = unsafe { msg_send![cls, alloc] };
        let raw: *mut NSObject =
            unsafe { msg_send![alloc, initWithTarget: self, action: sel!(handlePress:)] };
        let recognizer = unsafe { Retained::from_raw(raw)? };
        unsafe {
            let _: () = msg_send![&*recognizer, setMinimumPressDuration: 0.0f64];
            let _: () = msg_send![&*recognizer, setAllowableMovement: 10000.0f64];
            let _: () = msg_send![&*recognizer, setDelaysPrimaryMouseButtonEvents: false];
            let _: () = msg_send![self, addGestureRecognizer: &*recognizer];
        }
        Some(recognizer)
    }

    fn create_display_link(&self) -> Option<Retained<NSObject>> {
        let link: Option<Retained<NSObject>> = unsafe {
            msg_send![
                self,
                displayLinkWithTarget: self,
                selector: sel!(onDisplayLink:)
            ]
        };
        let link = link?;
        let rl_cls = AnyClass::get(c"NSRunLoop")?;
        let main_rl: *mut AnyObject = unsafe { msg_send![rl_cls, mainRunLoop] };
        unsafe {
            let _: () = msg_send![&*link, setPaused: true];
            let _: () = msg_send![&*link, addToRunLoop: main_rl, forMode: NSRunLoopCommonModes];
        }
        Some(link)
    }
}

struct NativeSegmentedDriver {
    motion: SegmentedMotionState,
    config: NativeFloatingSegmentedConfig,
    backing_scale: f64,
    host_rect: NSRect,
    display_link: Option<Retained<NSObject>>,
    display_link_running: bool,
}

impl NativeSegmentedDriver {
    fn set_display_link_running(&mut self, view: &CapFloatingSegmentedView, running: bool) {
        if running {
            if self.display_link.is_none() {
                self.display_link = view.create_display_link();
            }
            if !self.display_link_running
                && let Some(ref link) = self.display_link
            {
                let _: () = unsafe { msg_send![&**link, setPaused: false] };
                self.display_link_running = true;
            }
        } else if self.display_link_running
            && let Some(ref link) = self.display_link
        {
            let _: () = unsafe { msg_send![&**link, setPaused: true] };
            self.display_link_running = false;
        }
    }

    fn invalidate_display_link(&mut self) {
        if let Some(link) = self.display_link.take() {
            let _: () = unsafe { msg_send![&*link, invalidate] };
        }
        self.display_link_running = false;
    }
}

struct RasterSpec<'a> {
    label: Option<&'a str>,
    icon_path: Option<&'a str>,
    icon_size: f32,
    font_size: f32,
    scale: f64,
    rgba: [u8; 4],
    semibold: bool,
    cell_w: f64,
    cell_h: f64,
}

impl RasterSpec<'_> {
    fn key(&self) -> u64 {
        let mut h = DefaultHasher::new();
        self.label.hash(&mut h);
        self.icon_path.hash(&mut h);
        ((self.icon_size * 10.0).round() as u32).hash(&mut h);
        ((self.font_size * 10.0).round() as u32).hash(&mut h);
        ((self.scale * 10.0).round() as u32).hash(&mut h);
        self.rgba.hash(&mut h);
        self.semibold.hash(&mut h);
        ((self.cell_w * 10.0).round() as u32).hash(&mut h);
        ((self.cell_h * 10.0).round() as u32).hash(&mut h);
        h.finish()
    }
}

fn hash_items(items: &[super::super::FloatingSegmentedItem]) -> u64 {
    let mut h = DefaultHasher::new();
    items.len().hash(&mut h);
    for item in items {
        item.label.as_deref().hash(&mut h);
        item.icon_path.as_deref().hash(&mut h);
        f32::from(item.cell_rect.origin.x).to_bits().hash(&mut h);
        f32::from(item.cell_rect.origin.y).to_bits().hash(&mut h);
        f32::from(item.cell_rect.size.width).to_bits().hash(&mut h);
        f32::from(item.cell_rect.size.height).to_bits().hash(&mut h);
        item.disabled.hash(&mut h);
    }
    h.finish()
}

#[derive(Clone, Copy, PartialEq)]
struct FloatingAppliedState {
    host_rect: [f64; 4],
    scale: f64,
    show_native_body: bool,
    indicator_rect: [f64; 4],
    selected_index: usize,
    bloom: f32,
    floating_scale: f32,
    displacement_progress: f32,
    lens_height_progress: f32,
    material_alpha: f32,
    glow_alpha: f32,
    glow_radius_scale: f32,
    glow_hdr_boost: f32,
    glow_point: [f64; 2],
    body_stretch_x: f32,
    body_stretch_y: f32,
    body_stretch_intensity: f32,
    body_stretch_squash: f32,
    body_stretch_drift: f32,
    icon_size: f32,
    font_size: f32,
    lens_settings: super::super::GlassEffectSettings,
    lens_enabled: bool,
    dark: bool,
    active_rgba: Option<[u8; 4]>,
    background_rgba: Option<[u8; 4]>,
    selection_rgba: Option<[u8; 4]>,
    selection_darken: f32,
    glass_reflection: GlassReflection,
    items_hash: u64,
}

pub(super) struct FloatingSegmentedHost {
    host_id: u64,
    pub(super) view: Retained<CapFloatingSegmentedView>,
    _press_recognizer: Option<Retained<NSObject>>,
    flex_container: Retained<CapGlassLensView>,
    body_glass_view: Option<Retained<NSView>>,
    fallback_track_body: Retained<CALayer>,
    content_overlay_view: Retained<CapGlassLensView>,
    glow_container: Retained<CALayer>,
    glow_layer: Retained<CAGradientLayer>,
    indicator_container: Retained<CALayer>,
    indicator_fill: Retained<CALayer>,
    indicator_plus_d_filter: Option<Retained<NSObject>>,
    indicator_uses_plus_d: bool,
    resting_items_container: Retained<CALayer>,
    resting_items_mask: Retained<CAShapeLayer>,
    resting_item_layers: Vec<Retained<CALayer>>,
    active_item_layers: Vec<Retained<CALayer>>,
    resting_layer_keys: Vec<(u64, [f64; 4], f64)>,
    active_layer_keys: Vec<(u64, [f64; 4], f64)>,
    lens: Option<LensStack>,
    raster_cache: HashMap<u64, Retained<AnyObject>>,
    cached_glow_hdr: Option<u32>,
    cached_glow_colors: Option<Retained<NSArray<AnyObject>>>,
    cached_indicator_key: Option<(Option<[u8; 4]>, u32)>,
    cached_reflection: Option<GlassReflection>,
    last_state: Option<FloatingAppliedState>,
    native_driver: Option<NativeSegmentedDriver>,
    mask_attached: bool,
    animating: bool,
    frame_moved_this_frame: bool,
    pub(super) visible: bool,
    pub(super) painted_generation: u64,
}

impl Drop for FloatingSegmentedHost {
    fn drop(&mut self) {
        if let Some(ref mut driver) = self.native_driver {
            driver.invalidate_display_link();
        }
        let host_id = self.host_id;
        let _ = NATIVE_SEGMENTED_HOSTS.try_with(|map| {
            map.borrow_mut().remove(&host_id);
        });
    }
}

impl FloatingSegmentedHost {
    pub(super) fn new(
        mtm: MainThreadMarker,
        host_id: u64,
        runtime: Option<&'static GlassEffectRuntime>,
    ) -> Self {
        let view = CapFloatingSegmentedView::new(mtm, host_id);
        let press_recognizer = view.attach_press_recognizer();
        let flex_container = CapGlassLensView::new(mtm);
        flex_container.setHidden(false);
        view.addSubview(&flex_container);

        let fallback_track_body = CALayer::new();
        fallback_track_body.setAnchorPoint(NSPoint::ZERO);
        fallback_track_body.setMasksToBounds(false);

        let body_glass_view = if is_solarium_os()
            && let Some(glass_cls) = AnyClass::get(c"NSGlassEffectView")
            && let Some(glass) = {
                let alloc: *mut NSView = unsafe { msg_send![glass_cls, alloc] };
                let raw: *mut NSView = unsafe { msg_send![alloc, initWithFrame: NSRect::ZERO] };
                unsafe { Retained::from_raw(raw) }
            } {
            if GlassEffectRuntime::has_setter(&glass, "style") {
                let _: () = unsafe { msg_send![&*glass, setStyle: 0isize] };
            }
            glass.setWantsLayer(true);
            if let Some(layer) = glass.layer() {
                layer.setMasksToBounds(false);
            }
            flex_container.addSubview(&glass);
            Some(glass)
        } else {
            if is_solarium_os() {
                mark_glass_view_failed(
                    "NSGlassEffectView initWithFrame returned nil or class missing",
                );
            }
            if let Some(layer) = flex_container.layer() {
                layer.addSublayer(&fallback_track_body);
            }
            None
        };

        let content_overlay_view = CapGlassLensView::new(mtm);
        content_overlay_view.setHidden(false);
        flex_container.addSubview(&content_overlay_view);

        let glow_container = CALayer::new();
        glow_container.setAnchorPoint(NSPoint::ZERO);
        glow_container.setMasksToBounds(true);

        let glow_layer = CAGradientLayer::new();
        glow_layer.setAnchorPoint(NSPoint::ZERO);
        unsafe {
            glow_layer.setType(kCAGradientLayerRadial);
        }
        glow_layer.setStartPoint(NSPoint::new(0.5, 0.5));
        glow_layer.setEndPoint(NSPoint::new(1.0, 1.0));
        if let Some(rt) = runtime
            && let Some(plus_l) = rt.make_filter("plusL", &[])
        {
            unsafe {
                glow_layer.setValue_forKey(Some(&plus_l), ns_string!("compositingFilter"));
            }
        }
        if GlassEffectRuntime::has_setter(&glow_layer, "wantsExtendedDynamicRangeContent") {
            set_bool(
                &glow_layer,
                ns_string!("wantsExtendedDynamicRangeContent"),
                true,
            );
        }

        let l0 = NSNumber::new_f64(0.0);
        let l1 = NSNumber::new_f64(0.32);
        let l2 = NSNumber::new_f64(0.68);
        let l3 = NSNumber::new_f64(1.0);
        let locs = NSArray::from_slice(&[&*l0, &*l1, &*l2, &*l3]);
        glow_layer.setLocations(Some(&locs));
        glow_container.addSublayer(&glow_layer);

        let indicator_container = CALayer::new();
        indicator_container.setAnchorPoint(NSPoint::ZERO);
        indicator_container.setMasksToBounds(true);

        let indicator_fill = CALayer::new();
        indicator_fill.setAnchorPoint(NSPoint::ZERO);
        let indicator_plus_d_filter = runtime.and_then(|rt| rt.make_filter("plusD", &[]));
        let indicator_uses_plus_d = if let Some(ref plus_d) = indicator_plus_d_filter {
            unsafe {
                indicator_fill.setValue_forKey(Some(plus_d), ns_string!("compositingFilter"));
            }
            true
        } else {
            false
        };
        indicator_container.addSublayer(&indicator_fill);

        let resting_items_container = CALayer::new();
        resting_items_container.setAnchorPoint(NSPoint::ZERO);
        resting_items_container.setMasksToBounds(false);

        let resting_items_mask = CAShapeLayer::new();
        resting_items_mask.setAnchorPoint(NSPoint::ZERO);
        unsafe {
            resting_items_mask.setFillRule(kCAFillRuleEvenOdd);
        }

        if let Some(overlay_layer) = content_overlay_view.layer() {
            overlay_layer.addSublayer(&glow_container);
            overlay_layer.addSublayer(&indicator_container);
            overlay_layer.addSublayer(&resting_items_container);
        }

        let lens = runtime.and_then(|rt| LensStack::new(mtm, rt));
        if let Some(ref lens_stack) = lens {
            if GlassEffectRuntime::has_setter(
                &lens_stack.lensed_content_layer,
                "wantsExtendedDynamicRangeContent",
            ) {
                set_bool(
                    &lens_stack.lensed_content_layer,
                    ns_string!("wantsExtendedDynamicRangeContent"),
                    true,
                );
            }
            flex_container.addSubview(&lens_stack.view);
        }

        Self {
            host_id,
            view,
            _press_recognizer: press_recognizer,
            flex_container,
            body_glass_view,
            fallback_track_body,
            content_overlay_view,
            glow_container,
            glow_layer,
            indicator_container,
            indicator_fill,
            indicator_plus_d_filter,
            indicator_uses_plus_d,
            resting_items_container,
            resting_items_mask,
            resting_item_layers: Vec::new(),
            active_item_layers: Vec::new(),
            resting_layer_keys: Vec::new(),
            active_layer_keys: Vec::new(),
            lens,
            raster_cache: HashMap::new(),
            cached_glow_hdr: None,
            cached_glow_colors: None,
            cached_indicator_key: None,
            cached_reflection: None,
            last_state: None,
            native_driver: None,
            mask_attached: false,
            animating: false,
            frame_moved_this_frame: false,
            visible: false,
            painted_generation: 0,
        }
    }

    pub(super) fn has_native_glass(&self) -> bool {
        self.body_glass_view.is_some() && self.lens.is_some()
    }

    pub(super) fn needs_ca_sync(&self) -> bool {
        self.frame_moved_this_frame
            || (self.visible && self.animating && self.native_driver.is_none())
    }

    pub(super) fn clear_frame_moved(&mut self) {
        self.frame_moved_this_frame = false;
    }

    pub(super) fn hide(&mut self) {
        self.animating = false;
        self.view.set_interactive(false);
        if let Some(ref mut driver) = self.native_driver {
            driver.invalidate_display_link();
        }
        if self.visible {
            self.view.setHidden(true);
            self.visible = false;
            self.frame_moved_this_frame = true;
        }
    }

    pub(super) fn sync_native_config(
        &mut self,
        host_view: &NSView,
        config: NativeFloatingSegmentedConfig,
        backing_scale: f64,
    ) {
        let w = config.bounds.size.width.to_f64();
        let h = config.bounds.size.height.to_f64();
        if w <= 1.0 || h <= 1.0 {
            self.hide();
            return;
        }
        let x = config.bounds.origin.x.to_f64();
        let y = config.bounds.origin.y.to_f64();
        let host_rect = if host_view.isFlipped() {
            NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
        } else {
            let vh = host_view.bounds().size.height;
            NSRect::new(NSPoint::new(x, vh - y - h), NSSize::new(w, h))
        };

        self.view.set_interactive(true);
        let now = Instant::now();
        match self.native_driver {
            Some(ref mut driver) => {
                driver.motion.set_layout(config.layout.clone());
                driver.motion.sync_external(
                    config.selected_index,
                    &config.disabled_mask,
                    &config.tuning,
                    config.reduce_motion,
                    now,
                );
                driver.config = config;
                driver.backing_scale = backing_scale;
                driver.host_rect = host_rect;
            }
            None => {
                let mut motion =
                    SegmentedMotionState::new(config.selected_index, config.items.len().max(1));
                motion.set_layout(config.layout.clone());
                motion.sync_external(
                    config.selected_index,
                    &config.disabled_mask,
                    &config.tuning,
                    config.reduce_motion,
                    now,
                );
                self.native_driver = Some(NativeSegmentedDriver {
                    motion,
                    config,
                    backing_scale,
                    host_rect,
                    display_link: None,
                    display_link_running: false,
                });
            }
        }
        self.tick_native_and_apply(now);
    }

    fn handle_press_event(
        &mut self,
        phase: PressPhase,
        loc: NSPoint,
    ) -> Option<(Rc<dyn Fn(usize) + 'static>, usize)> {
        let now = Instant::now();
        let local = point(px(loc.x as f32), px(loc.y as f32));
        let mut pending_select = None;
        let mut crossed_haptic = false;

        if let Some(ref mut driver) = self.native_driver {
            let orientation = driver.config.orientation;
            let tuning = driver.config.tuning;
            let reduce_motion = driver.config.reduce_motion;
            match phase {
                PressPhase::Began => {
                    let main = match orientation {
                        crate::ui::solarium_segmented::SegmentedOrientation::Horizontal => {
                            loc.x as f32
                        }
                        crate::ui::solarium_segmented::SegmentedOrientation::Vertical => {
                            loc.y as f32
                        }
                    };
                    let hit_idx = driver.motion.index_for_main_coord(main);
                    if !driver.motion.is_disabled(hit_idx) {
                        driver
                            .motion
                            .begin_press(local, orientation, &tuning, reduce_motion, now);
                    }
                }
                PressPhase::Changed => {
                    let crossed = driver.motion.update_drag(
                        local,
                        orientation,
                        CompositionMode::Floating,
                        &tuning,
                        reduce_motion,
                        now,
                    );
                    if crossed && tuning.haptics {
                        crossed_haptic = true;
                    }
                }
                PressPhase::Ended => {
                    let changed =
                        driver
                            .motion
                            .end_press(local, orientation, &tuning, reduce_motion, now);
                    if let Some(idx) = changed
                        && let Some(ref cb) = driver.config.on_select
                    {
                        pending_select = Some((Rc::clone(cb), idx));
                    }
                }
            }
        }

        if crossed_haptic {
            perform_alignment_haptic();
        }
        self.tick_native_and_apply(now);
        pending_select
    }

    fn tick_native_and_apply(&mut self, now: Instant) {
        let (params, host_rect, backing_scale, animating) = {
            let Some(ref mut driver) = self.native_driver else {
                return;
            };
            let cfg = &driver.config;
            let frame = driver.motion.tick(
                cfg.orientation,
                CompositionMode::Floating,
                true,
                &cfg.tuning,
                cfg.keep_active,
                cfg.reduce_motion,
                now,
            );
            let params = FloatingSegmentedParams {
                host_id: cfg.host_id,
                show_native_body: true,
                bounds: cfg.bounds,
                indicator_rect: frame.indicator_rect,
                selected_index: driver.motion.selected_index(),
                bloom: frame.bloom,
                floating_scale: frame.floating_scale,
                displacement_progress: frame.displacement_progress,
                lens_height_progress: frame.lens_height_progress,
                material_alpha: frame.material_alpha,
                glow_alpha: frame.glow_alpha,
                glow_radius_scale: cfg.tuning.segmented_glow_radius_scale,
                glow_hdr_boost: cfg.tuning.segmented_glow_hdr_boost,
                glow_point: frame.glow_point,
                body_stretch_x: frame.body_stretch_x,
                body_stretch_y: frame.body_stretch_y,
                body_stretch_intensity: cfg.tuning.segmented_body_stretch_intensity,
                body_stretch_squash: cfg.tuning.segmented_body_stretch_squash,
                body_stretch_drift: cfg.tuning.segmented_body_stretch_drift,
                items: cfg.items.clone(),
                icon_size: cfg.icon_size,
                font_size: cfg.font_size,
                lens_settings: cfg.tuning.segmented_lens,
                lens_enabled: true,
                dark: cfg.dark,
                active_rgba: cfg.active_rgba,
                background_rgba: cfg.background_rgba,
                selection_rgba: cfg.selection_rgba,
                selection_darken: if cfg.dark {
                    cfg.tuning.segmented_selection_darken_dark
                } else {
                    cfg.tuning.segmented_selection_darken_light
                },
                glass_reflection: cfg.glass_reflection,
            };
            (
                params,
                driver.host_rect,
                driver.backing_scale,
                frame.animating,
            )
        };

        self.update_with_rect(host_rect, &params, backing_scale);

        if let Some(ref mut driver) = self.native_driver {
            driver.set_display_link_running(&self.view, animating);
        }
    }

    fn sync_item_layer_count(&mut self, count: usize) {
        while self.resting_item_layers.len() > count {
            if let Some(layer) = self.resting_item_layers.pop() {
                layer.removeFromSuperlayer();
            }
        }
        self.resting_layer_keys.truncate(count);
        while self.resting_item_layers.len() < count {
            let layer = CALayer::new();
            layer.setAnchorPoint(NSPoint::ZERO);
            unsafe {
                layer.setContentsGravity(kCAGravityCenter);
            }
            self.resting_items_container.addSublayer(&layer);
            self.resting_item_layers.push(layer);
            self.resting_layer_keys.push((0, [0.0; 4], 0.0));
        }

        if let Some(ref lens) = self.lens {
            while self.active_item_layers.len() > count {
                if let Some(layer) = self.active_item_layers.pop() {
                    layer.removeFromSuperlayer();
                }
            }
            self.active_layer_keys.truncate(count);
            while self.active_item_layers.len() < count {
                let layer = CALayer::new();
                layer.setAnchorPoint(NSPoint::ZERO);
                unsafe {
                    layer.setContentsGravity(kCAGravityCenter);
                }
                lens.lensed_content_layer.addSublayer(&layer);
                self.active_item_layers.push(layer);
                self.active_layer_keys.push((0, [0.0; 4], 0.0));
            }
        }
    }

    pub(super) fn update(
        &mut self,
        host_view: &NSView,
        params: &FloatingSegmentedParams,
        backing_scale: f64,
    ) {
        if let Some(ref mut driver) = self.native_driver {
            driver.invalidate_display_link();
        }
        self.native_driver = None;
        self.view.set_interactive(false);

        let w = params.bounds.size.width.to_f64();
        let h = params.bounds.size.height.to_f64();
        if w <= 1.0 || h <= 1.0 {
            self.hide();
            return;
        }

        let x = params.bounds.origin.x.to_f64();
        let y = params.bounds.origin.y.to_f64();
        let host_rect = if host_view.isFlipped() {
            NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
        } else {
            let vh = host_view.bounds().size.height;
            NSRect::new(NSPoint::new(x, vh - y - h), NSSize::new(w, h))
        };
        self.update_with_rect(host_rect, params, backing_scale);
    }

    fn update_with_rect(
        &mut self,
        host_rect: NSRect,
        params: &FloatingSegmentedParams,
        backing_scale: f64,
    ) {
        let w = host_rect.size.width;
        let h = host_rect.size.height;
        if w <= 1.0 || h <= 1.0 {
            self.hide();
            return;
        }

        let local_bounds = NSRect::new(NSPoint::ZERO, NSSize::new(w, h));
        let scale = backing_scale.max(1.0);
        let track_radius = w.min(h) * 0.5;
        let t = f64::from(params.bloom).clamp(0.0, 1.0);
        let lens_visible = params.lens_enabled && self.lens.is_some() && t > 0.02;
        if !params.lens_enabled || (!params.show_native_body && !lens_visible) {
            self.hide();
            return;
        }

        let ind_x = params.indicator_rect.origin.x.to_f64();
        let ind_y = params.indicator_rect.origin.y.to_f64();
        let ind_w = params.indicator_rect.size.width.to_f64().max(1.0);
        let ind_h = params.indicator_rect.size.height.to_f64().max(1.0);
        let gx = params.glow_point.x.to_f64();
        let gy = params.glow_point.y.to_f64();

        self.animating = lens_visible
            || t > 0.001
            || params.glow_alpha > 0.001
            || params.body_stretch_x.abs() > 1e-4
            || params.body_stretch_y.abs() > 1e-4
            || (params.floating_scale - 1.0).abs() > 1e-4;

        let next = FloatingAppliedState {
            host_rect: [host_rect.origin.x, host_rect.origin.y, w, h],
            scale,
            show_native_body: params.show_native_body,
            indicator_rect: [ind_x, ind_y, ind_w, ind_h],
            selected_index: params.selected_index,
            bloom: params.bloom,
            floating_scale: params.floating_scale,
            displacement_progress: params.displacement_progress,
            lens_height_progress: params.lens_height_progress,
            material_alpha: params.material_alpha,
            glow_alpha: params.glow_alpha,
            glow_radius_scale: params.glow_radius_scale,
            glow_hdr_boost: params.glow_hdr_boost,
            glow_point: [gx, gy],
            body_stretch_x: params.body_stretch_x,
            body_stretch_y: params.body_stretch_y,
            body_stretch_intensity: params.body_stretch_intensity,
            body_stretch_squash: params.body_stretch_squash,
            body_stretch_drift: params.body_stretch_drift,
            icon_size: params.icon_size,
            font_size: params.font_size,
            lens_settings: params.lens_settings,
            lens_enabled: params.lens_enabled,
            dark: params.dark,
            active_rgba: params.active_rgba,
            background_rgba: params.background_rgba,
            selection_rgba: params.selection_rgba,
            selection_darken: params.selection_darken,
            glass_reflection: params.glass_reflection,
            items_hash: hash_items(&params.items),
        };
        if self.visible && self.last_state == Some(next) {
            return;
        }
        let prev = self.last_state;
        let first_apply = prev.is_none();
        let appearance_changed = prev.is_none_or(|s| s.dark != params.dark);
        let host_rect_changed = prev.is_none_or(|s| s.host_rect != next.host_rect);
        let size_changed = prev.is_none_or(|s| s.host_rect[2] != w || s.host_rect[3] != h);
        let show_body_changed = prev.is_none_or(|s| s.show_native_body != params.show_native_body);
        let ind_rect_changed = prev.is_none_or(|s| s.indicator_rect != next.indicator_rect);
        let bg_changed = prev.is_none_or(|s| s.background_rgba != params.background_rgba);
        let reflection_changed =
            first_apply || self.cached_reflection != Some(params.glass_reflection);
        let body_transform_changed = size_changed
            || show_body_changed
            || prev.is_none_or(|s| {
                s.body_stretch_x != params.body_stretch_x
                    || s.body_stretch_y != params.body_stretch_y
                    || s.body_stretch_intensity != params.body_stretch_intensity
                    || s.body_stretch_squash != params.body_stretch_squash
                    || s.body_stretch_drift != params.body_stretch_drift
                    || s.floating_scale != params.floating_scale
            });

        CATransaction::begin();
        CATransaction::setDisableActions(true);

        if appearance_changed {
            let appearance_name = unsafe {
                if params.dark {
                    NSAppearanceNameDarkAqua
                } else {
                    NSAppearanceNameAqua
                }
            };
            if let Some(appearance) = NSAppearance::appearanceNamed(appearance_name) {
                self.view.setAppearance(Some(&appearance));
            }
        }

        if host_rect_changed {
            self.view.setFrame(host_rect);
            self.frame_moved_this_frame = true;
        }
        if !self.visible {
            self.view.setHidden(false);
            self.visible = true;
            self.frame_moved_this_frame = true;
        }

        if body_transform_changed {
            let bx = f64::from(params.body_stretch_x);
            let by = f64::from(params.body_stretch_y);
            let intensity = f64::from(params.body_stretch_intensity);
            let squash = f64::from(params.body_stretch_squash);
            let drift = f64::from(params.body_stretch_drift);
            let press_scale = if params.show_native_body {
                f64::from(params.floating_scale.max(0.5))
            } else {
                1.0
            };

            let stretch_x = bx.abs() * intensity;
            let stretch_y = by.abs() * intensity;
            let body_scale_x = (1.0 + stretch_x - stretch_y * squash).max(0.75) * press_scale;
            let body_scale_y = (1.0 + stretch_y - stretch_x * squash).max(0.75) * press_scale;
            let anchor_tx = (bx / 0.12).clamp(-1.0, 1.0);
            let anchor_ty = (by / 0.12).clamp(-1.0, 1.0);
            let anchor_x = w * 0.5 * (1.0 - anchor_tx);
            let anchor_y = h * 0.5 * (1.0 - anchor_ty);
            let body_tx = bx * w * drift;
            let body_ty = by * h * drift;

            let mut body_transform: CATransform3D = unsafe { CATransform3DIdentity };
            body_transform = body_transform.translate(anchor_x + body_tx, anchor_y + body_ty, 0.0);
            body_transform = body_transform.scale(body_scale_x, body_scale_y, 1.0);
            body_transform = body_transform.translate(-anchor_x, -anchor_y, 0.0);

            if let Some(flex_layer) = self.flex_container.layer() {
                flex_layer.setTransform(unsafe { CATransform3DIdentity });
            }
            self.flex_container.setFrame(local_bounds);
            if let Some(flex_layer) = self.flex_container.layer() {
                flex_layer.setTransform(body_transform);
            }
        }

        if size_changed || show_body_changed || appearance_changed || bg_changed {
            if let Some(ref glass) = self.body_glass_view {
                if show_body_changed {
                    glass.setHidden(!params.show_native_body);
                }
                if params.show_native_body && (size_changed || show_body_changed) {
                    glass.setFrame(local_bounds);
                    if GlassEffectRuntime::has_setter(glass, "cornerRadius") {
                        let _: () = unsafe { msg_send![&**glass, setCornerRadius: track_radius] };
                    }
                }
                if params.show_native_body
                    && (bg_changed || show_body_changed || first_apply)
                    && GlassEffectRuntime::has_setter(glass, "tintColor")
                {
                    let tint = params.background_rgba.map(|rgba| {
                        NSColor::colorWithSRGBRed_green_blue_alpha(
                            f64::from(rgba[0]) / 255.0,
                            f64::from(rgba[1]) / 255.0,
                            f64::from(rgba[2]) / 255.0,
                            f64::from(rgba[3]) / 255.0,
                        )
                    });
                    let tint_ptr: *const NSColor =
                        tint.as_deref().map_or(ptr::null(), |c| ptr::from_ref(c));
                    let _: () = unsafe { msg_send![&**glass, setTintColor: tint_ptr] };
                }
            } else {
                if show_body_changed {
                    self.fallback_track_body.setHidden(!params.show_native_body);
                }
                if params.show_native_body {
                    if size_changed || show_body_changed {
                        self.fallback_track_body.setFrame(local_bounds);
                        self.fallback_track_body.setCornerRadius(track_radius);
                        self.fallback_track_body
                            .setCornerCurve(unsafe { kCACornerCurveContinuous });
                    }
                    if appearance_changed || show_body_changed || bg_changed {
                        let bg_space = CGColorSpace::new_device_rgb();
                        let bg_components = if let Some(rgba) = params.background_rgba {
                            [
                                f64::from(rgba[0]) / 255.0,
                                f64::from(rgba[1]) / 255.0,
                                f64::from(rgba[2]) / 255.0,
                                f64::from(rgba[3]) / 255.0,
                            ]
                        } else if params.dark {
                            [1.0, 1.0, 1.0, 0.14]
                        } else {
                            [0.0, 0.0, 0.0, 0.08]
                        };
                        let bg =
                            unsafe { CGColor::new(bg_space.as_deref(), bg_components.as_ptr()) };
                        self.fallback_track_body.setBackgroundColor(bg.as_deref());
                    }
                }
            }
        }

        if params.show_native_body
            && (reflection_changed || size_changed || show_body_changed || appearance_changed)
            && let Some(ref glass) = self.body_glass_view
            && apply_glass_reflection(glass, params.glass_reflection)
        {
            self.cached_reflection = Some(params.glass_reflection);
        }

        if show_body_changed {
            self.content_overlay_view
                .setHidden(!params.show_native_body);
        }
        if size_changed || show_body_changed {
            self.content_overlay_view.setFrame(local_bounds);
        }

        let deformed_rect = NSRect::new(NSPoint::new(ind_x, ind_y), NSSize::new(ind_w, ind_h));

        let hdr = f64::from(params.glow_hdr_boost.clamp(1.0, 3.0));
        let hdr_key = (hdr * 1000.0).round() as u32;
        let glow_colors_changed = self.cached_glow_hdr != Some(hdr_key);
        if glow_colors_changed {
            let c0 = extended_srgb(hdr, hdr, hdr, 0.55);
            let c1 = extended_srgb(hdr, hdr, hdr, 0.24);
            let c2 = extended_srgb(hdr, hdr, hdr, 0.08);
            let c3 = extended_srgb(hdr, hdr, hdr, 0.0);
            self.cached_glow_colors = Some(NSArray::from_slice(&[&*c0, &*c1, &*c2, &*c3]));
            self.cached_glow_hdr = Some(hdr_key);
        }

        let glow_diameter =
            (w.min(h) * 6.4).max(w.max(h) * 0.85) * f64::from(params.glow_radius_scale.max(0.1));
        let glow_frame = NSRect::new(
            NSPoint::new(gx - glow_diameter * 0.5, gy - glow_diameter * 0.5),
            NSSize::new(glow_diameter, glow_diameter),
        );

        if params.show_native_body {
            if size_changed || show_body_changed {
                self.glow_container.setFrame(local_bounds);
                self.glow_container.setCornerRadius(track_radius);
                self.glow_container
                    .setCornerCurve(unsafe { kCACornerCurveContinuous });
                self.indicator_container.setFrame(local_bounds);
                self.indicator_container.setCornerRadius(track_radius);
                self.indicator_container
                    .setCornerCurve(unsafe { kCACornerCurveContinuous });
            }
            if (glow_colors_changed || show_body_changed)
                && let Some(ref colors) = self.cached_glow_colors
            {
                unsafe {
                    self.glow_layer.setColors(Some(colors));
                }
            }
            if first_apply || prev.is_none_or(|s| s.glow_alpha != params.glow_alpha) {
                self.glow_layer
                    .setOpacity(params.glow_alpha.clamp(0.0, 1.0));
            }
            if size_changed
                || prev.is_none_or(|s| {
                    s.glow_point != next.glow_point
                        || s.glow_radius_scale != params.glow_radius_scale
                })
            {
                self.glow_layer.setFrame(glow_frame);
            }

            if ind_rect_changed || show_body_changed {
                let pill_radius = ind_w.min(ind_h) * 0.5;
                self.indicator_fill.setFrame(deformed_rect);
                self.indicator_fill.setCornerRadius(pill_radius);
                if first_apply {
                    self.indicator_fill
                        .setCornerCurve(unsafe { kCACornerCurveContinuous });
                    self.indicator_fill.setShadowOpacity(0.0);
                }
            }
            let darken_bits = params.selection_darken.clamp(0.0, 0.85).to_bits();
            let ind_key = (params.selection_rgba, darken_bits);
            if self.cached_indicator_key != Some(ind_key) || show_body_changed {
                let want_plus_d = params.selection_rgba.is_none();
                if want_plus_d != self.indicator_uses_plus_d {
                    if want_plus_d {
                        if let Some(ref plus_d) = self.indicator_plus_d_filter {
                            unsafe {
                                self.indicator_fill
                                    .setValue_forKey(Some(plus_d), ns_string!("compositingFilter"));
                            }
                            self.indicator_uses_plus_d = true;
                        }
                    } else {
                        unsafe {
                            self.indicator_fill
                                .setValue_forKey(None, ns_string!("compositingFilter"));
                        }
                        self.indicator_uses_plus_d = false;
                    }
                }
                let fill_space = CGColorSpace::new_device_rgb();
                let fill_components = if let Some(rgba) = params.selection_rgba {
                    [
                        f64::from(rgba[0]) / 255.0,
                        f64::from(rgba[1]) / 255.0,
                        f64::from(rgba[2]) / 255.0,
                        f64::from(rgba[3]) / 255.0,
                    ]
                } else {
                    [
                        0.0,
                        0.0,
                        0.0,
                        f64::from(params.selection_darken.clamp(0.0, 0.85)),
                    ]
                };
                let fill_color =
                    unsafe { CGColor::new(fill_space.as_deref(), fill_components.as_ptr()) };
                self.indicator_fill
                    .setBackgroundColor(fill_color.as_deref());
                self.cached_indicator_key = Some(ind_key);
            }
            if first_apply
                || show_body_changed
                || prev.is_none_or(|s| s.material_alpha != params.material_alpha)
            {
                let mat_alpha = params.material_alpha.clamp(0.0, 1.0);
                self.indicator_fill.setOpacity(mat_alpha);
            }
        }

        self.sync_item_layer_count(params.items.len());
        if size_changed {
            self.resting_items_container.setFrame(local_bounds);
        }

        let active_rgba = params
            .active_rgba
            .unwrap_or_else(|| accent_rgba(params.dark));
        let resting_rgba = if params.dark {
            [255, 255, 255, 224]
        } else {
            [0, 0, 0, 200]
        };
        let disabled_rgba = if params.dark {
            [255, 255, 255, 82]
        } else {
            [0, 0, 0, 76]
        };

        for (i, item) in params.items.iter().enumerate() {
            let cx_x = item.cell_rect.origin.x.to_f64();
            let cx_y = item.cell_rect.origin.y.to_f64();
            let cx_w = item.cell_rect.size.width.to_f64().max(1.0);
            let cx_h = item.cell_rect.size.height.to_f64().max(1.0);
            let cell_arr = [cx_x, cx_y, cx_w, cx_h];
            let cell_frame = NSRect::new(NSPoint::new(cx_x, cx_y), NSSize::new(cx_w, cx_h));

            if params.show_native_body {
                let is_selected_at_rest = i == params.selected_index && !lens_visible;
                let rest_rgba = if item.disabled {
                    disabled_rgba
                } else if is_selected_at_rest {
                    active_rgba
                } else {
                    resting_rgba
                };
                let spec = RasterSpec {
                    label: item.label.as_deref(),
                    icon_path: item.icon_path.as_deref(),
                    icon_size: params.icon_size,
                    font_size: params.font_size,
                    scale,
                    rgba: rest_rgba,
                    semibold: is_selected_at_rest && !item.disabled,
                    cell_w: cx_w,
                    cell_h: cx_h,
                };
                let rest_hash = spec.key();
                let rest_sig = (rest_hash, cell_arr, scale);
                if self.resting_layer_keys[i] != rest_sig {
                    let rest_img = self.rasterize_cached(rest_hash, &spec);
                    let rest_layer = &self.resting_item_layers[i];
                    rest_layer.setFrame(cell_frame);
                    rest_layer.setContentsScale(scale);
                    unsafe {
                        rest_layer.setContents(rest_img.as_deref());
                    }
                    self.resting_layer_keys[i] = rest_sig;
                }
            }

            if lens_visible && i < self.active_item_layers.len() {
                let lensed_rgba = if item.disabled {
                    disabled_rgba
                } else {
                    active_rgba
                };
                let spec = RasterSpec {
                    label: item.label.as_deref(),
                    icon_path: item.icon_path.as_deref(),
                    icon_size: params.icon_size,
                    font_size: params.font_size,
                    scale,
                    rgba: lensed_rgba,
                    semibold: !item.disabled,
                    cell_w: cx_w,
                    cell_h: cx_h,
                };
                let active_hash = spec.key();
                let active_sig = (active_hash, cell_arr, scale);
                if self.active_layer_keys[i] != active_sig {
                    let active_img = self.rasterize_cached(active_hash, &spec);
                    let active_layer = &self.active_item_layers[i];
                    active_layer.setFrame(cell_frame);
                    active_layer.setContentsScale(scale);
                    unsafe {
                        active_layer.setContents(active_img.as_deref());
                    }
                    self.active_layer_keys[i] = active_sig;
                }
            }
        }

        if params.show_native_body && lens_visible {
            if !self.mask_attached || ind_rect_changed || size_changed {
                let hole_radius = ind_w.min(ind_h) * 0.5;
                let path = CGMutablePath::new();
                let outer =
                    NSRect::new(NSPoint::new(-40.0, -40.0), NSSize::new(w + 80.0, h + 80.0));
                unsafe {
                    CGMutablePath::add_rect(Some(&path), ptr::null(), outer);
                    CGMutablePath::add_rounded_rect(
                        Some(&path),
                        ptr::null(),
                        deformed_rect,
                        hole_radius,
                        hole_radius,
                    );
                }
                self.resting_items_mask.setFrame(local_bounds);
                self.resting_items_mask.setPath(Some(path.as_ref()));
                if !self.mask_attached {
                    unsafe {
                        self.resting_items_container
                            .setMask(Some(&self.resting_items_mask));
                    }
                    self.mask_attached = true;
                }
            }
        } else if self.mask_attached {
            unsafe {
                self.resting_items_container.setMask(None);
            }
            self.mask_attached = false;
        }

        if let Some(ref mut lens) = self.lens {
            if lens_visible {
                lens.update_in_container(
                    local_bounds,
                    deformed_rect,
                    params.bloom,
                    params.displacement_progress,
                    params.lens_height_progress,
                    params.lens_settings,
                    params.dark,
                    scale,
                );
            } else {
                lens.hide();
            }
        }

        self.last_state = Some(next);
        CATransaction::commit();
    }

    fn rasterize_cached(&mut self, key: u64, spec: &RasterSpec<'_>) -> Option<Retained<AnyObject>> {
        if let Some(cached) = self.raster_cache.get(&key) {
            return Some(cached.clone());
        }
        if self.raster_cache.len() > 256 {
            self.raster_cache.clear();
        }
        let img = rasterize_segment_item(spec)?;
        self.raster_cache.insert(key, img.clone());
        Some(img)
    }
}

fn find_glass_background_layer(layer: &CALayer) -> Option<(Retained<CALayer>, Retained<NSObject>)> {
    if let Some(raw) = layer.valueForKey(ns_string!("filters"))
        && let Ok(filters) = raw.downcast::<NSArray>()
    {
        for i in 0..filters.count() {
            let item = filters.objectAtIndex(i);
            if let Ok(filter) = item.downcast::<NSObject>()
                && let Some(ftype) = filter.valueForKey(ns_string!("type"))
                && let Ok(s) = ftype.downcast::<NSString>()
                && s.to_string() == "glassBackground"
            {
                return Some((layer.retain(), filter));
            }
        }
    }
    if let Some(subs) = unsafe { layer.sublayers() } {
        for i in 0..subs.count() {
            let sub = subs.objectAtIndex(i);
            if let Some(found) = find_glass_background_layer(&sub) {
                return Some(found);
            }
        }
    }
    None
}

fn find_glass_background_in_view(view: &NSView) -> Option<(Retained<CALayer>, Retained<NSObject>)> {
    if let Some(layer) = view.layer()
        && let Some(found) = find_glass_background_layer(&layer)
    {
        return Some(found);
    }
    let subviews = view.subviews();
    for i in 0..subviews.count() {
        let sub = subviews.objectAtIndex(i);
        if let Some(found) = find_glass_background_in_view(&sub) {
            return Some(found);
        }
    }
    None
}

fn apply_glass_reflection(glass_view: &NSView, reflection: GlassReflection) -> bool {
    let found = find_glass_background_in_view(glass_view).or_else(|| {
        glass_view.layoutSubtreeIfNeeded();
        find_glass_background_in_view(glass_view)
    });
    let Some((layer, filter)) = found else {
        return false;
    };
    let keys = GlassEffectRuntime::filter_input_keys(&filter);
    let amount = f64::from(reflection.refraction_amount.clamp(0.0, 4.0));
    let height = f64::from(reflection.refraction_height.clamp(0.0, 4.0));
    let blur = f64::from(reflection.blur_radius.clamp(0.0, 30.0));
    let blur_fill = f64::from(reflection.blur_fill_radius.clamp(0.0, 40.0));
    let sat = f64::from(reflection.face_saturation.clamp(0.5, 3.0));
    let bleed = f64::from(reflection.bleed_opacity.clamp(0.0, 1.0));

    if GlassEffectRuntime::has_setter(&layer, "marginWidth") {
        let margin = if amount > 1.01 { 20.0 * amount } else { 0.5 };
        let num = NSNumber::new_f64(margin);
        unsafe {
            layer.setValue_forKey(Some(&num), ns_string!("marginWidth"));
        }
    }
    if keys.contains("inputInnerRefractionAmount") {
        set_f64_path(
            &layer,
            ns_string!("filters.glassBackground.inputInnerRefractionAmount"),
            -20.0 * amount,
        );
    }
    if keys.contains("inputInnerRefractionHeight") {
        set_f64_path(
            &layer,
            ns_string!("filters.glassBackground.inputInnerRefractionHeight"),
            10.0 * height,
        );
    }
    if keys.contains("inputBlurRadius") {
        set_f64_path(
            &layer,
            ns_string!("filters.glassBackground.inputBlurRadius"),
            blur,
        );
    }
    if keys.contains("inputBlurFillBlurRadius") {
        set_f64_path(
            &layer,
            ns_string!("filters.glassBackground.inputBlurFillBlurRadius"),
            blur_fill,
        );
    }
    if keys.contains("inputFaceColorMatrixSaturation") {
        set_f64_path(
            &layer,
            ns_string!("filters.glassBackground.inputFaceColorMatrixSaturation"),
            sat,
        );
    }
    if keys.contains("inputBleedOpacity") {
        set_f64_path(
            &layer,
            ns_string!("filters.glassBackground.inputBleedOpacity"),
            bleed,
        );
    }
    if keys.contains("inputBleedAmount") {
        set_f64_path(
            &layer,
            ns_string!("filters.glassBackground.inputBleedAmount"),
            14.0 * amount,
        );
    }
    if keys.contains("inputBleedHeight") {
        set_f64_path(
            &layer,
            ns_string!("filters.glassBackground.inputBleedHeight"),
            14.0 * height,
        );
    }
    if keys.contains("inputBleedBlurRadius") {
        set_f64_path(
            &layer,
            ns_string!("filters.glassBackground.inputBleedBlurRadius"),
            if bleed > 0.001 { blur } else { 0.0 },
        );
    }
    true
}

fn accent_rgba(dark: bool) -> [u8; 4] {
    let accent = NSColor::controlAccentColor();
    let srgb_space = NSColorSpace::sRGBColorSpace();
    let converted = accent.colorUsingColorSpace(&srgb_space).unwrap_or(accent);
    let mut r = converted.redComponent();
    let mut g = converted.greenComponent();
    let mut b = converted.blueComponent();
    if dark {
        r = r + (1.0 - r) * 0.35;
        g = g + (1.0 - g) * 0.35;
        b = b + (1.0 - b) * 0.35;
    }
    [
        (r.clamp(0.0, 1.0) * 255.0).round() as u8,
        (g.clamp(0.0, 1.0) * 255.0).round() as u8,
        (b.clamp(0.0, 1.0) * 255.0).round() as u8,
        255,
    ]
}

fn rasterize_segment_item(spec: &RasterSpec<'_>) -> Option<Retained<AnyObject>> {
    let RasterSpec {
        label,
        icon_path,
        icon_size,
        font_size,
        scale,
        rgba,
        semibold,
        cell_w,
        cell_h,
    } = *spec;
    let px_w = ((cell_w * scale).ceil() as usize).max(1);
    let px_h = ((cell_h * scale).ceil() as usize).max(1);

    if label.is_none()
        && let Some(path) = icon_path
    {
        return rasterize_svg_icon(path, icon_size, scale, rgba);
    }

    let space = CGColorSpace::new_device_rgb()?;
    let bitmap_info = CGImageAlphaInfo::PremultipliedLast.0;
    let ctx = unsafe {
        CGBitmapContextCreate(
            ptr::null_mut(),
            px_w,
            px_h,
            8,
            px_w * 4,
            Some(&space),
            bitmap_info,
        )
    }?;

    objc2_core_graphics::CGContext::scale_ctm(Some(&ctx), scale, scale);

    let text = label.unwrap_or_default();
    if !text.is_empty() {
        let ns_text = NSString::from_str(text);
        let weight = unsafe {
            if semibold {
                NSFontWeightSemibold
            } else {
                NSFontWeightMedium
            }
        };
        let font = NSFont::systemFontOfSize_weight(f64::from(font_size), weight);
        let color = NSColor::colorWithSRGBRed_green_blue_alpha(
            f64::from(rgba[0]) / 255.0,
            f64::from(rgba[1]) / 255.0,
            f64::from(rgba[2]) / 255.0,
            f64::from(rgba[3]) / 255.0,
        );
        let keys = [unsafe { NSFontAttributeName }, unsafe {
            NSForegroundColorAttributeName
        }];
        let font_obj: &AnyObject = &font;
        let color_obj: &AnyObject = &color;
        let values = [font_obj, color_obj];
        let attrs = NSDictionary::from_slices(&keys, &values);

        let prev = NSGraphicsContext::currentContext();
        let ns_ctx = NSGraphicsContext::graphicsContextWithCGContext_flipped(&ctx, false);
        NSGraphicsContext::setCurrentContext(Some(&ns_ctx));

        let text_size = unsafe { ns_text.sizeWithAttributes(Some(&attrs)) };
        let draw_x = ((cell_w - text_size.width) * 0.5).max(0.0);
        let draw_y = ((cell_h - text_size.height) * 0.5).max(0.0);
        let draw_rect = NSRect::new(NSPoint::new(draw_x, draw_y), text_size);
        unsafe {
            ns_text.drawInRect_withAttributes(draw_rect, Some(&attrs));
        }

        NSGraphicsContext::setCurrentContext(prev.as_deref());
    }

    let cg_img = CGBitmapContextCreateImage(Some(&ctx))?;
    let raw_ptr = ptr::from_ref(&*cg_img).cast_mut().cast::<AnyObject>();
    unsafe { Retained::retain(raw_ptr) }
}

fn rasterize_svg_icon(
    path: &str,
    icon_size: f32,
    scale: f64,
    rgba: [u8; 4],
) -> Option<Retained<AnyObject>> {
    let bytes = crate::assets::Assets.load(path).ok().flatten()?;
    let options = resvg::usvg::Options::default();
    let tree = resvg::usvg::Tree::from_data(&bytes, &options).ok()?;
    let px_size = ((f64::from(icon_size) * scale).ceil() as u32).max(1);
    let mut pixmap = resvg::tiny_skia::Pixmap::new(px_size, px_size)?;
    let svg_size = tree.size();
    let sx = px_size as f32 / svg_size.width().max(1.0);
    let sy = px_size as f32 / svg_size.height().max(1.0);
    let s = sx.min(sy);
    let tx = (px_size as f32 - svg_size.width() * s) * 0.5;
    let ty = (px_size as f32 - svg_size.height() * s) * 0.5;
    let transform = resvg::tiny_skia::Transform::from_scale(s, s).post_translate(tx, ty);
    resvg::render(&tree, transform, &mut pixmap.as_mut());

    let data = pixmap.data_mut();
    let tr = f32::from(rgba[0]) / 255.0;
    let tg = f32::from(rgba[1]) / 255.0;
    let tb = f32::from(rgba[2]) / 255.0;
    let ta = f32::from(rgba[3]) / 255.0;
    for chunk in data.chunks_exact_mut(4) {
        let a = (f32::from(chunk[3]) / 255.0) * ta;
        chunk[0] = (tr * a * 255.0).round() as u8;
        chunk[1] = (tg * a * 255.0).round() as u8;
        chunk[2] = (tb * a * 255.0).round() as u8;
        chunk[3] = (a * 255.0).round() as u8;
    }

    let space = CGColorSpace::new_device_rgb()?;
    let bitmap_info = CGImageAlphaInfo::PremultipliedLast.0;
    let ctx = unsafe {
        CGBitmapContextCreate(
            data.as_mut_ptr().cast(),
            px_size as usize,
            px_size as usize,
            8,
            (px_size as usize) * 4,
            Some(&space),
            bitmap_info,
        )
    }?;
    let cg_img = CGBitmapContextCreateImage(Some(&ctx))?;
    let raw_ptr = ptr::from_ref(&*cg_img).cast_mut().cast::<AnyObject>();
    unsafe { Retained::retain(raw_ptr) }
}
