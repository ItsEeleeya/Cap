#![allow(non_snake_case)]

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::ffi::{CStr, CString};
use std::ptr;
use std::rc::Rc;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use block2::RcBlock;
use gpui::{AnyWindowHandle, App, Global, Window};
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, NSObject, Sel};
use objc2::{ClassType, MainThreadOnly, available, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua,
    NSHapticFeedbackManager, NSHapticFeedbackPattern, NSHapticFeedbackPerformanceTime,
    NSHapticFeedbackPerformer, NSView, NSWorkspace,
    NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification,
};
use objc2_core_graphics::{CGColor, CGColorSpace, kCGColorSpaceExtendedSRGB};
use objc2_foundation::{
    MainThreadMarker, NSArray, NSNotification, NSNumber, NSObjectNSKeyValueCoding,
    NSOperationQueue, NSPoint, NSRect, NSSize, NSString, NSValue, ns_string,
};
use objc2_quartz_core::{
    CALayer, CATransaction, CATransform3DIdentity, kCACornerCurveCircular, kCACornerCurveContinuous,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

#[path = "macos_segmented.rs"]
mod macos_segmented;

use macos_segmented::{FloatingSegmentedHost, register_native_host};

use super::{
    FloatingSegmentedParams, GlassEffectPreset, GlassEffectSettings, GlassLensParams,
    NativeFloatingSegmentedConfig,
};

const BACKGROUND_OUTPUT_MAX: f64 = 8.062464498613942;
const FOREGROUND_OUTPUT_MAX: f64 = 1.0;
const MACOS26_FALLBACK_OUTSET: f64 = 24.0;

const REQUIRED_BACKGROUND_INPUTS: &[&str] = &[
    "inputSourceSublayerName",
    "inputInnerRefractionAmount",
    "inputInnerRefractionHeight",
    "inputFaceOpacity",
    "inputShadowOffset",
    "inputShadowAmount",
    "inputShadowOpacity",
    "inputShadowRadius",
];

const REQUIRED_FOREGROUND_INPUTS: &[&str] = &[
    "inputSourceSublayerName",
    "inputAberrationAmount",
    "inputAberrationOffset",
    "inputAberrationAngle",
    "inputEdgeStart",
    "inputEdgeEnd",
    "inputEdgeOpacityStart",
    "inputEdgeOpacityEnd",
];

static LENS_RUNTIME_FAILED: AtomicBool = AtomicBool::new(false);
static GLASS_VIEW_FAILED: AtomicBool = AtomicBool::new(false);

pub fn is_solarium_os() -> bool {
    available!(macos = 26.0)
}

pub(super) fn mark_glass_view_failed(reason: &str) {
    if !GLASS_VIEW_FAILED.swap(true, Ordering::Relaxed) {
        tracing::warn!(
            "Solarium NSGlassEffectView unavailable ({reason}); falling back to non-Solarium rendering"
        );
    }
}

fn mark_lens_runtime_failed(reason: &str) {
    if !LENS_RUNTIME_FAILED.swap(true, Ordering::Relaxed) {
        tracing::warn!(
            "Solarium glass lens unavailable ({reason}); falling back to non-Solarium rendering"
        );
    }
}

struct GlassEffectRuntime {
    backdrop_layer_cls: &'static AnyClass,
    sdf_layer_cls: &'static AnyClass,
    sdf_element_layer_cls: &'static AnyClass,
    output_effect_cls: &'static AnyClass,
    displacement_effect_cls: &'static AnyClass,
    key_fill_highlight_effect_cls: &'static AnyClass,
    filter_cls: &'static AnyClass,
    supports_window_server_aware: bool,
    supports_source_sublayer_defines_bounds: bool,
    supports_margin_width: bool,
}

// Objective-C Class pointers are immutable process-lifetime singletons.
unsafe impl Send for GlassEffectRuntime {}
unsafe impl Sync for GlassEffectRuntime {}

impl GlassEffectRuntime {
    fn shared() -> Option<&'static Self> {
        static RUNTIME: OnceLock<Option<GlassEffectRuntime>> = OnceLock::new();
        RUNTIME.get_or_init(Self::probe).as_ref()
    }

    fn probe() -> Option<Self> {
        if !is_solarium_os() {
            return None;
        }
        let get_class = |name: &'static std::ffi::CStr| -> Option<&'static AnyClass> {
            let cls = AnyClass::get(name);
            if cls.is_none() {
                tracing::warn!(
                    "Solarium glass probe failed: missing class {:?}",
                    name.to_string_lossy()
                );
            }
            cls
        };
        let backdrop = get_class(c"CABackdropLayer")?;
        let sdf = get_class(c"CASDFLayer")?;
        let element = get_class(c"CASDFElementLayer")?;
        let output_eff = get_class(c"CASDFOutputEffect")?;
        let disp_eff = get_class(c"CASDFGlassDisplacementEffect")?;
        let hl_eff = get_class(c"CASDFKeyFillHighlightEffect")?;
        let filter_cls = get_class(c"CAFilter")?;

        if !Self::has_class_method(filter_cls, sel!(filterWithName:)) {
            tracing::warn!("Solarium glass probe failed: CAFilter missing +filterWithName:");
            return None;
        }
        if !Self::supports_setters(filter_cls, &["name"])
            || !Self::supports_setters(backdrop, &["scale"])
            || !Self::supports_setters(sdf, &["effect", "smoothness"])
            || !Self::supports_setters(element, &["mode", "operation"])
            || !Self::supports_setters(output_eff, &["minimum", "maximum"])
            || !Self::supports_setters(disp_eff, &["height", "curvature", "angle", "maskOffset"])
            || !Self::supports_setters(
                hl_eff,
                &[
                    "keyColor",
                    "fillColor",
                    "keyHeight",
                    "fillHeight",
                    "keyAngle",
                    "fillAngle",
                    "keySpread",
                    "fillSpread",
                    "keyAmount",
                    "fillAmount",
                    "curvature",
                ],
            )
        {
            tracing::warn!("Solarium glass probe failed: required CA private setters missing");
            return None;
        }

        let runtime = Self {
            backdrop_layer_cls: backdrop,
            sdf_layer_cls: sdf,
            sdf_element_layer_cls: element,
            output_effect_cls: output_eff,
            displacement_effect_cls: disp_eff,
            key_fill_highlight_effect_cls: hl_eff,
            filter_cls,
            supports_window_server_aware: Self::supports_setters(backdrop, &["windowServerAware"]),
            supports_source_sublayer_defines_bounds: Self::supports_setters(
                backdrop,
                &["sourceSublayerDefinesBounds"],
            ),
            supports_margin_width: Self::supports_setters(backdrop, &["marginWidth"]),
        };

        for (name, inputs) in [
            (
                "displacementMap",
                &["inputAmount", "inputSourceSublayerName"][..],
            ),
            ("glassBackground", REQUIRED_BACKGROUND_INPUTS),
            ("glassForeground", REQUIRED_FOREGROUND_INPUTS),
            (
                "vibrantColorMatrix",
                &["inputColorMatrix", "inputClamp"][..],
            ),
        ] {
            if runtime.make_filter(name, inputs).is_none() {
                tracing::warn!(
                    "Solarium glass probe failed: CAFilter '{name}' missing or incompatible"
                );
                return None;
            }
        }

        Some(runtime)
    }

    fn has_class_method(cls: &AnyClass, selector: Sel) -> bool {
        let method = unsafe {
            objc2::ffi::class_getClassMethod(cls as *const AnyClass as *const _, selector)
        };
        !method.is_null()
    }

    fn setter_selector(key: &str) -> Option<Sel> {
        let mut chars = key.chars();
        let first = chars.next()?;
        let mut name = String::with_capacity(key.len() + 4);
        name.push_str("set");
        for ch in first.to_uppercase() {
            name.push(ch);
        }
        name.push_str(chars.as_str());
        name.push(':');
        let cstr = CString::new(name).ok()?;
        Some(Sel::register(&cstr))
    }

    fn supports_setters(cls: &AnyClass, keys: &[&str]) -> bool {
        keys.iter().all(|key| {
            let Some(selector) = Self::setter_selector(key) else {
                return false;
            };
            let method = unsafe {
                objc2::ffi::class_getInstanceMethod(cls as *const AnyClass as *const _, selector)
            };
            !method.is_null()
        })
    }

    fn has_setter(obj: &NSObject, key: &str) -> bool {
        Self::supports_setters(obj.class(), &[key])
    }

    fn filter_input_keys(filter: &NSObject) -> HashSet<String> {
        let mut keys = HashSet::new();
        let raw: Option<Retained<AnyObject>> = filter.valueForKey(ns_string!("inputKeys"));
        let Some(raw) = raw else {
            return keys;
        };
        let Ok(array) = raw.downcast::<NSArray>() else {
            return keys;
        };
        let count = array.count();
        for i in 0..count {
            let item = array.objectAtIndex(i);
            if let Ok(s) = item.downcast::<NSString>() {
                keys.insert(s.to_string());
            }
        }
        keys
    }

    fn make_filter(&self, name: &str, required_inputs: &[&str]) -> Option<Retained<NSObject>> {
        let ns_name = NSString::from_str(name);
        let filter: Option<Retained<NSObject>> =
            unsafe { msg_send![self.filter_cls, filterWithName: &*ns_name] };
        let filter = filter?;
        let keys = Self::filter_input_keys(&filter);
        if required_inputs.iter().all(|req| keys.contains(*req)) {
            Some(filter)
        } else {
            None
        }
    }

    fn new_layer(cls: &AnyClass) -> Retained<CALayer> {
        unsafe { msg_send![cls, new] }
    }

    fn new_object(cls: &AnyClass) -> Retained<NSObject> {
        unsafe { msg_send![cls, new] }
    }

    fn make_backdrop_layer(&self, name: &str) -> Retained<CALayer> {
        let layer = Self::new_layer(self.backdrop_layer_cls);
        layer.setName(Some(&NSString::from_str(name)));
        layer.setAnchorPoint(NSPoint::ZERO);
        layer.setMasksToBounds(false);
        set_f64(&layer, ns_string!("scale"), 1.0);
        if Self::has_setter(&layer, "zoom") {
            set_f64(&layer, ns_string!("zoom"), 0.0);
        }
        if self.supports_window_server_aware {
            set_bool(&layer, ns_string!("windowServerAware"), true);
        }
        if self.supports_source_sublayer_defines_bounds {
            set_bool(&layer, ns_string!("sourceSublayerDefinesBounds"), true);
        }
        layer
    }

    fn make_sdf_field(
        &self,
        name: &str,
        effect: &NSObject,
    ) -> (Retained<CALayer>, Retained<CALayer>) {
        let field = Self::new_layer(self.sdf_layer_cls);
        field.setName(Some(&NSString::from_str(name)));
        field.setAnchorPoint(NSPoint::ZERO);
        field.setMasksToBounds(false);
        unsafe {
            field.setValue_forKey(Some(effect), ns_string!("effect"));
        }
        set_f64(&field, ns_string!("smoothness"), 0.0);

        let element = Self::new_layer(self.sdf_element_layer_cls);
        element.setAnchorPoint(NSPoint::ZERO);
        element.setMasksToBounds(false);
        unsafe {
            element.setValue_forKey(Some(ns_string!("bounds")), ns_string!("mode"));
            element.setValue_forKey(Some(ns_string!("union")), ns_string!("operation"));
        }
        field.addSublayer(&element);
        (field, element)
    }
}

fn set_f64(obj: &NSObject, key: &NSString, value: f64) {
    let num = NSNumber::new_f64(value);
    unsafe {
        obj.setValue_forKey(Some(&num), key);
    }
}

fn set_f64_path(obj: &NSObject, key_path: &NSString, value: f64) {
    let num = NSNumber::new_f64(value);
    unsafe {
        obj.setValue_forKeyPath(Some(&num), key_path);
    }
}

fn set_bool(obj: &NSObject, key: &NSString, value: bool) {
    let num = NSNumber::new_bool(value);
    unsafe {
        obj.setValue_forKey(Some(&num), key);
    }
}

fn extended_srgb(r: f64, g: f64, b: f64, a: f64) -> Retained<AnyObject> {
    let space = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceExtendedSRGB }))
        .or_else(CGColorSpace::new_device_rgb);
    let components = [r, g, b, a];
    let color = unsafe { CGColor::new(space.as_deref(), components.as_ptr()) }
        .expect("extended sRGB CGColor");
    let ptr = ptr::from_ref(&*color).cast_mut().cast::<AnyObject>();
    unsafe { Retained::retain(ptr).expect("retain CGColor") }
}

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "CapGlassLensView"]
    struct CapGlassLensView;

    impl CapGlassLensView {
        #[unsafe(method(hitTest:))]
        fn hit_test(&self, _point: NSPoint) -> *mut NSView {
            ptr::null_mut()
        }

        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }
    }
);

impl CapGlassLensView {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let view: Retained<Self> =
            unsafe { msg_send![Self::alloc(mtm), initWithFrame: NSRect::ZERO] };
        view.setWantsLayer(true);
        if let Some(layer) = view.layer() {
            layer.setMasksToBounds(false);
        }
        if available!(macos = 14.0) {
            view.setClipsToBounds(false);
        }
        view.setHidden(true);
        view
    }
}

#[derive(Clone, Copy, PartialEq)]
struct LensAppliedState {
    view_frame: [f64; 4],
    lens_frame: [f64; 4],
    progress: f64,
    disp_p: f64,
    height_p: f64,
    settings: GlassEffectSettings,
    dark: bool,
    scale: f64,
    has_content: bool,
}

struct LensStack {
    runtime: &'static GlassEffectRuntime,
    view: Retained<CapGlassLensView>,
    surface: Retained<CALayer>,
    backdrop_layer: Retained<CALayer>,
    background_layer: Retained<CALayer>,
    brightness_layer: Retained<CALayer>,
    content_layer: Retained<CALayer>,
    lensed_content_layer: Retained<CALayer>,
    content_mask: Retained<CALayer>,
    foreground_layer: Retained<CALayer>,
    highlight_layer: Retained<CALayer>,
    backdrop_field: Retained<CALayer>,
    background_field: Retained<CALayer>,
    content_field: Retained<CALayer>,
    foreground_field: Retained<CALayer>,
    elements: [Retained<CALayer>; 5],
    background_output: Retained<NSObject>,
    foreground_output: Retained<NSObject>,
    background_filter_keys: HashSet<String>,
    last_state: Option<LensAppliedState>,
    visible: bool,
    hidden_at: Option<Instant>,
    painted_generation: u64,
}

impl LensStack {
    fn new(mtm: MainThreadMarker, runtime: &'static GlassEffectRuntime) -> Option<Self> {
        let backdrop_filter = runtime.make_filter(
            "displacementMap",
            &["inputAmount", "inputSourceSublayerName"],
        )?;
        let content_filter = runtime.make_filter(
            "displacementMap",
            &["inputAmount", "inputSourceSublayerName"],
        )?;
        let background_filter =
            runtime.make_filter("glassBackground", REQUIRED_BACKGROUND_INPUTS)?;
        let foreground_filter =
            runtime.make_filter("glassForeground", REQUIRED_FOREGROUND_INPUTS)?;
        let highlight_filter =
            runtime.make_filter("vibrantColorMatrix", &["inputColorMatrix", "inputClamp"])?;

        let backdrop_layer = runtime.make_backdrop_layer("@0");
        let background_layer = runtime.make_backdrop_layer("@1");
        let brightness_layer = runtime.make_backdrop_layer("@1b");
        brightness_layer.setMasksToBounds(true);
        brightness_layer.setHidden(true);
        if let Some(brightness_filter) =
            runtime.make_filter("vibrantColorMatrix", &["inputColorMatrix", "inputClamp"])
        {
            unsafe {
                brightness_filter
                    .setValue_forKey(Some(ns_string!("lensBrightness")), ns_string!("name"));
            }
            set_f64(&brightness_filter, ns_string!("inputClamp"), 1.0);
            set_layer_single_filter(&brightness_layer, &brightness_filter);
        }
        let content_layer = CALayer::new();
        content_layer.setName(Some(ns_string!("@2")));
        content_layer.setAnchorPoint(NSPoint::ZERO);
        content_layer.setMasksToBounds(true);
        let lensed_content_layer = CALayer::new();
        lensed_content_layer.setAnchorPoint(NSPoint::ZERO);
        lensed_content_layer.setMasksToBounds(false);
        if let Some(sat_filter) = runtime.make_filter("colorSaturate", &["inputAmount"]) {
            unsafe {
                sat_filter
                    .setValue_forKey(Some(ns_string!("lensedContentSat")), ns_string!("name"));
            }
            set_f64(&sat_filter, ns_string!("inputAmount"), 1.0);
            set_layer_single_filter(&lensed_content_layer, &sat_filter);
        }
        let content_mask = CALayer::new();
        content_mask.setAnchorPoint(NSPoint::ZERO);
        if let Some(space) = CGColorSpace::new_device_rgb() {
            let comps = [1.0, 1.0, 1.0, 1.0];
            let white = unsafe { CGColor::new(Some(&space), comps.as_ptr()) };
            content_mask.setBackgroundColor(white.as_deref());
        }
        let foreground_layer = runtime.make_backdrop_layer("@3");

        let backdrop_effect = GlassEffectRuntime::new_object(runtime.displacement_effect_cls);
        set_f64(&backdrop_effect, ns_string!("curvature"), 1.0);
        set_f64(&backdrop_effect, ns_string!("angle"), 0.0);
        set_f64(&backdrop_effect, ns_string!("maskOffset"), 0.0);
        let (backdrop_field, bd_el) = runtime.make_sdf_field("@0", &backdrop_effect);

        let content_effect = GlassEffectRuntime::new_object(runtime.displacement_effect_cls);
        set_f64(&content_effect, ns_string!("curvature"), 1.0);
        set_f64(&content_effect, ns_string!("angle"), 0.0);
        set_f64(&content_effect, ns_string!("maskOffset"), 0.0);
        let (content_field, ct_el) = runtime.make_sdf_field("@0", &content_effect);

        let background_output = GlassEffectRuntime::new_object(runtime.output_effect_cls);
        set_f64(&background_output, ns_string!("minimum"), -10000.0);
        set_f64(
            &background_output,
            ns_string!("maximum"),
            BACKGROUND_OUTPUT_MAX,
        );
        let (background_field, bg_el) = runtime.make_sdf_field("@0", &background_output);

        let foreground_output = GlassEffectRuntime::new_object(runtime.output_effect_cls);
        set_f64(&foreground_output, ns_string!("minimum"), -10000.0);
        set_f64(
            &foreground_output,
            ns_string!("maximum"),
            FOREGROUND_OUTPUT_MAX,
        );
        let (foreground_field, fg_el) = runtime.make_sdf_field("@0", &foreground_output);

        let hl_effect = GlassEffectRuntime::new_object(runtime.key_fill_highlight_effect_cls);
        let extended_white = extended_srgb(1.0, 1.0, 1.0, 1.0);
        unsafe {
            hl_effect.setValue_forKey(Some(&extended_white), ns_string!("keyColor"));
            hl_effect.setValue_forKey(Some(&extended_white), ns_string!("fillColor"));
        }
        for (key, value) in [
            ("keyHeight", 1.0),
            ("fillHeight", 1.0),
            ("keyAngle", 0.0),
            ("fillAngle", std::f64::consts::PI),
            ("keySpread", 1.396263401595464),
            ("fillSpread", 1.396263401595464),
            ("keyAmount", 0.5),
            ("fillAmount", 0.5),
            ("curvature", 0.75),
            ("diffuseHeightScale", 8.0),
            ("diffuseAmountScale", 0.15),
            ("diffuseSpreadScale", 0.65),
        ] {
            if GlassEffectRuntime::has_setter(&hl_effect, key) {
                set_f64(&hl_effect, &NSString::from_str(key), value);
            }
        }
        let (highlight_layer, hl_el) = runtime.make_sdf_field("@4", &hl_effect);

        let matrix: [f32; 20] = [
            1.1201999, -0.1894, -0.019, 0.0, 0.1471, -0.0563, 0.98709995, -0.0191, 0.0, 0.1471,
            -0.0563, -0.1893, 1.1574, 0.0, 0.1471, 0.0, 0.0, 0.0, 1.0, 0.0,
        ];
        let encoding =
            CStr::from_bytes_with_nul(b"{CAColorMatrix=ffffffffffffffffffff}\0").unwrap();
        let matrix_val = unsafe {
            NSValue::valueWithBytes_objCType(
                ptr::NonNull::new(matrix.as_ptr() as *mut _).unwrap(),
                ptr::NonNull::new(encoding.as_ptr() as *mut _).unwrap(),
            )
        };
        unsafe {
            highlight_filter.setValue_forKey(Some(&matrix_val), ns_string!("inputColorMatrix"));
        }
        set_f64(&highlight_filter, ns_string!("inputClamp"), 1.0);
        set_layer_single_filter(&highlight_layer, &highlight_filter);

        unsafe {
            backdrop_filter.setValue_forKey(Some(ns_string!("lensBackdrop")), ns_string!("name"));
            backdrop_filter.setValue_forKey(
                Some(ns_string!("@0")),
                ns_string!("inputSourceSublayerName"),
            );
            content_filter.setValue_forKey(Some(ns_string!("lensContent")), ns_string!("name"));
            content_filter.setValue_forKey(
                Some(ns_string!("@0")),
                ns_string!("inputSourceSublayerName"),
            );
        }
        set_f64(&backdrop_filter, ns_string!("inputAmount"), 0.0);
        set_f64(&content_filter, ns_string!("inputAmount"), 0.0);

        unsafe {
            background_filter
                .setValue_forKey(Some(ns_string!("lensBackground")), ns_string!("name"));
            background_filter.setValue_forKey(
                Some(ns_string!("@0")),
                ns_string!("inputSourceSublayerName"),
            );
        }
        let bg_keys = GlassEffectRuntime::filter_input_keys(&background_filter);
        let set_bg_f64 = |key: &str, value: f64| {
            if bg_keys.contains(key) {
                set_f64(&background_filter, &NSString::from_str(key), value);
            }
        };
        for zero_key in [
            "inputOuterRefractionAmount",
            "inputOuterRefractionHeight",
            "inputRefractionOpacity",
            "inputBlurRadius",
            "inputBlurOpacity0",
            "inputBlurOpacity1",
            "inputBlurOpacity2",
            "inputBlurOpacity3",
            "inputBlurDistance1",
            "inputBlurDistance2",
            "inputBlurDistance3",
            "inputFaceColorMatrixBlack",
            "inputBleedAmount",
            "inputBleedHeight",
            "inputBleedBlurRadius",
            "inputBleedDistance1",
            "inputBleedOpacity",
            "inputBleedColorMatrixBlack",
            "inputShadowHeight",
            "inputShadowColorMatrixBlack",
            "inputShadowDistanceOffset",
            "inputShadowBlurRadius",
            "inputRingShadowMask",
            "inputBlurFillBlurRadius",
            "inputBlurFillLightenOpacity",
            "inputBlurFillDarkenOpacity",
            "inputBlurFillNormalOpacity",
            "inputSDRHoldingToneEnabled",
            "inputSDRGradientDistance0",
            "inputSDRGradientDistance1",
            "inputSDRShadowOpacity",
            "inputShadowVibrancyContribution",
        ] {
            set_bg_f64(zero_key, 0.0);
        }
        for one_key in [
            "inputFaceOpacity",
            "inputFaceColorMatrixWhite",
            "inputFaceColorMatrixSaturation",
            "inputFaceColorMatrixMaxLuma",
            "inputFaceColorMatrixMaxLumaSDR",
            "inputBleedColorMatrixWhite",
            "inputBleedColorMatrixSaturation",
            "inputShadowColorMatrixWhite",
            "inputShadowColorMatrixSaturation",
            "inputSDRHoldingToneWhite",
        ] {
            set_bg_f64(one_key, 1.0);
        }
        if bg_keys.contains("inputFaceColorMatrixFillColor") {
            let c = extended_srgb(1.0, 1.0, 1.0, 0.0);
            unsafe {
                background_filter
                    .setValue_forKey(Some(&c), ns_string!("inputFaceColorMatrixFillColor"));
            }
        }
        if bg_keys.contains("inputBleedColorMatrixFillColor") {
            let c = extended_srgb(0.0, 0.0, 0.0, 0.0);
            unsafe {
                background_filter
                    .setValue_forKey(Some(&c), ns_string!("inputBleedColorMatrixFillColor"));
            }
        }
        if bg_keys.contains("inputShadowColorMatrixFillColor") {
            let c = extended_srgb(0.0, 0.0, 0.0, 1.0);
            unsafe {
                background_filter
                    .setValue_forKey(Some(&c), ns_string!("inputShadowColorMatrixFillColor"));
            }
        }
        if bg_keys.contains("inputShadowOffset") {
            let sz: Retained<NSValue> =
                unsafe { msg_send![NSValue::class(), valueWithSize: NSSize::new(0.0, 7.0)] };
            unsafe {
                background_filter.setValue_forKey(Some(&sz), ns_string!("inputShadowOffset"));
            }
        }
        for (k, v) in [
            ("inputRefractionDistance0", -1.0),
            ("inputRefractionDistance1", 0.0),
            ("inputBlurDistance0", -10.0),
            ("inputBleedDistance0", 1.0),
            ("inputShadowOpacity", 0.001),
            ("inputShadowRadius", 8.0),
            ("inputRingShadowOffset", 8.0),
            ("inputRingShadowStrokeWidth", 4.0),
            ("inputRingShadowBlurRadius", 3.0),
            ("inputRingShadowOpacity", 0.1),
            ("inputKeyFillHighlightHeight", 1.0),
            ("inputKeyFillHighlightAngle", std::f64::consts::FRAC_PI_2),
            ("inputKeyFillHighlightSpread", std::f64::consts::FRAC_PI_2),
            (
                "inputKeyFillHighlightSpreadSDR",
                std::f64::consts::PI * 2.0 / 3.0,
            ),
            ("inputKeyFillHighlightAmount", 0.5),
            ("inputKeyFillHighlightEffectOffset", -1.0),
            ("inputKeyFillHighlightColorBias", -0.3),
            ("inputMaxHeadroom", 9999.0),
        ] {
            set_bg_f64(k, v);
        }

        unsafe {
            foreground_filter
                .setValue_forKey(Some(ns_string!("lensForeground")), ns_string!("name"));
            foreground_filter.setValue_forKey(
                Some(ns_string!("@0")),
                ns_string!("inputSourceSublayerName"),
            );
        }
        let fg_keys = GlassEffectRuntime::filter_input_keys(&foreground_filter);
        for (k, v) in [
            ("inputRefractionAmount", 0.0),
            ("inputRefractionHeight", 0.0),
            ("inputRefractionOffset", 0.0),
            ("inputAberrationHeight", 0.0),
            ("inputAberrationAngle", -std::f64::consts::PI / 12.0),
            ("inputEdgeEnd", 0.0),
            ("inputEdgeOpacityStart", 1.0),
            ("inputEdgeOpacityEnd", 0.0),
        ] {
            if fg_keys.contains(k) {
                set_f64(&foreground_filter, &NSString::from_str(k), v);
            }
        }

        set_layer_single_filter(&backdrop_layer, &backdrop_filter);
        set_layer_single_filter(&background_layer, &background_filter);
        set_layer_single_filter(&content_layer, &content_filter);
        unsafe {
            content_layer.setMask(Some(&content_mask));
        }
        content_layer.addSublayer(&lensed_content_layer);
        content_layer.addSublayer(&content_field);
        set_layer_single_filter(&foreground_layer, &foreground_filter);

        backdrop_layer.addSublayer(&backdrop_field);
        background_layer.addSublayer(&background_field);
        foreground_layer.addSublayer(&foreground_field);

        let surface = CALayer::new();
        surface.setAnchorPoint(NSPoint::ZERO);
        surface.setMasksToBounds(false);
        surface.addSublayer(&backdrop_layer);
        surface.addSublayer(&background_layer);
        surface.addSublayer(&brightness_layer);
        surface.addSublayer(&content_layer);
        surface.addSublayer(&foreground_layer);
        surface.addSublayer(&highlight_layer);

        let view = CapGlassLensView::new(mtm);
        if let Some(root_layer) = view.layer() {
            root_layer.addSublayer(&surface);
        }

        Some(Self {
            runtime,
            view,
            surface,
            backdrop_layer,
            background_layer,
            brightness_layer,
            content_layer,
            lensed_content_layer,
            content_mask,
            foreground_layer,
            highlight_layer,
            backdrop_field,
            background_field,
            content_field,
            foreground_field,
            elements: [bd_el, bg_el, ct_el, fg_el, hl_el],
            background_output,
            foreground_output,
            background_filter_keys: bg_keys,
            last_state: None,
            visible: false,
            hidden_at: None,
            painted_generation: 0,
        })
    }

    fn hide(&mut self) {
        if self.visible {
            self.view.setHidden(true);
            self.visible = false;
            self.hidden_at = Some(Instant::now());
        }
    }

    fn update(&mut self, host_view: &NSView, params: &GlassLensParams, backing_scale: f64) {
        let p = f64::from(params.progress).clamp(0.0, 1.0);
        if p <= 0.001 {
            self.hide();
            return;
        }
        let w = params.bounds.size.width.to_f64();
        let h = params.bounds.size.height.to_f64();
        if w <= 0.5 || h <= 0.5 {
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
        let local = NSRect::new(NSPoint::ZERO, NSSize::new(w, h));
        self.update_in_container(
            host_rect,
            local,
            params.progress,
            params.displacement_progress,
            params.lens_height_progress,
            params.settings,
            params.dark,
            backing_scale,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn update_in_container(
        &mut self,
        view_frame: NSRect,
        lens_frame: NSRect,
        progress: f32,
        displacement_progress: f32,
        lens_height_progress: f32,
        settings: GlassEffectSettings,
        dark: bool,
        backing_scale: f64,
    ) {
        let p = f64::from(progress).clamp(0.0, 1.0);
        if p <= 0.001 {
            self.hide();
            return;
        }
        let disp_p = f64::from(displacement_progress).max(0.0);
        let height_p = f64::from(lens_height_progress).max(0.05);

        let w = lens_frame.size.width;
        let h = lens_frame.size.height;
        if w <= 0.5 || h <= 0.5 {
            self.hide();
            return;
        }

        let min_side = w.min(h);
        let radius = min_side * 0.5;
        let local_bounds = NSRect::new(NSPoint::ZERO, NSSize::new(w, h));
        let scale = backing_scale.max(1.0);
        let effective_outset = if self.runtime.supports_source_sublayer_defines_bounds {
            0.0
        } else {
            MACOS26_FALLBACK_OUTSET
        };
        let field_bounds = NSRect::new(
            NSPoint::new(-effective_outset, -effective_outset),
            NSSize::new(w + effective_outset * 2.0, h + effective_outset * 2.0),
        );

        let curve = unsafe {
            if settings.continuous_corners {
                kCACornerCurveContinuous
            } else {
                kCACornerCurveCircular
            }
        };

        let has_content =
            unsafe { self.lensed_content_layer.sublayers() }.is_some_and(|subs| subs.count() > 0);
        let next = LensAppliedState {
            view_frame: [
                view_frame.origin.x,
                view_frame.origin.y,
                view_frame.size.width,
                view_frame.size.height,
            ],
            lens_frame: [lens_frame.origin.x, lens_frame.origin.y, w, h],
            progress: p,
            disp_p,
            height_p,
            settings,
            dark,
            scale,
            has_content,
        };
        if self.visible && self.last_state == Some(next) {
            return;
        }
        let prev = self.last_state;
        let first_apply = prev.is_none();
        let appearance_changed = prev.is_none_or(|s| s.dark != dark);
        let view_frame_changed = prev.is_none_or(|s| s.view_frame != next.view_frame);
        let lens_frame_changed = prev.is_none_or(|s| s.lens_frame != next.lens_frame);
        let size_changed = prev.is_none_or(|s| s.lens_frame[2] != w || s.lens_frame[3] != h);
        let scale_changed = prev.is_none_or(|s| s.scale != scale);
        let curve_changed =
            prev.is_none_or(|s| s.settings.continuous_corners != settings.continuous_corners);
        let settings_changed = prev.is_none_or(|s| s.settings != settings);
        let opacity_changed = prev
            .is_none_or(|s| s.progress != p || s.settings.rim_highlight != settings.rim_highlight);
        let content_visibility_changed = prev.is_none_or(|s| {
            s.has_content != has_content
                || s.settings.use_backdrop_displacement != settings.use_backdrop_displacement
        });
        let content_transform_changed = lens_frame_changed
            || view_frame_changed
            || prev.is_none_or(|s| s.settings.content_scale != settings.content_scale);
        let content_sat_changed =
            prev.is_none_or(|s| s.settings.content_saturation != settings.content_saturation);
        let brightness_changed =
            prev.is_none_or(|s| s.settings.lens_brightness != settings.lens_brightness);
        let backdrop_amount_changed = size_changed
            || prev.is_none_or(|s| {
                s.disp_p != disp_p
                    || s.settings.backdrop_displacement != settings.backdrop_displacement
            });
        let content_amount_changed = size_changed
            || prev.is_none_or(|s| {
                s.disp_p != disp_p
                    || s.settings.content_displacement != settings.content_displacement
            });
        let backdrop_height_changed = size_changed
            || prev.is_none_or(|s| {
                s.height_p != height_p
                    || s.settings.backdrop_height_scale != settings.backdrop_height_scale
                    || s.settings.spring_lens_height != settings.spring_lens_height
            });

        CATransaction::begin();
        CATransaction::setDisableActions(true);

        if appearance_changed
            && let Some(appearance_name) = Some(unsafe {
                if dark {
                    NSAppearanceNameDarkAqua
                } else {
                    NSAppearanceNameAqua
                }
            })
            && let Some(appearance) = NSAppearance::appearanceNamed(appearance_name)
        {
            self.view.setAppearance(Some(&appearance));
        }

        if view_frame_changed {
            self.view.setFrame(view_frame);
        }
        if !self.visible {
            self.view.setHidden(false);
            self.visible = true;
            self.hidden_at = None;
        }

        if lens_frame_changed {
            self.surface.setFrame(lens_frame);
        }
        if size_changed {
            self.surface.setBounds(local_bounds);
        }

        if content_visibility_changed {
            self.backdrop_layer
                .setHidden(!settings.use_backdrop_displacement);
            self.content_layer.setHidden(!has_content);
        }
        if opacity_changed {
            let opacity = p as f32;
            self.backdrop_layer.setOpacity(opacity);
            self.background_layer.setOpacity(opacity);
            self.brightness_layer.setOpacity(opacity);
            self.content_layer.setOpacity(opacity);
            self.foreground_layer.setOpacity(opacity);
            self.highlight_layer
                .setOpacity((p * settings.rim_highlight).clamp(0.0, 1.0) as f32);
        }

        if size_changed {
            for layer in [
                &self.backdrop_layer,
                &self.background_layer,
                &self.foreground_layer,
            ] {
                layer.setFrame(field_bounds);
                layer.setBounds(field_bounds);
            }
            self.brightness_layer.setFrame(local_bounds);
            self.brightness_layer.setBounds(local_bounds);
            self.brightness_layer.setCornerRadius(radius);
            self.content_layer.setFrame(local_bounds);
            self.content_layer.setBounds(local_bounds);
            self.content_mask.setFrame(local_bounds);
            self.content_mask.setCornerRadius(radius);
            for field in [
                &self.backdrop_field,
                &self.background_field,
                &self.foreground_field,
                &self.highlight_layer,
            ] {
                field.setFrame(field_bounds);
                field.setBounds(field_bounds);
            }
            self.content_field.setFrame(local_bounds);
            self.content_field.setBounds(local_bounds);
            for element in &self.elements {
                element.setFrame(local_bounds);
                element.setBounds(local_bounds);
                element.setCornerRadius(radius);
            }
        }
        if curve_changed {
            self.brightness_layer.setCornerCurve(curve);
            self.content_mask.setCornerCurve(curve);
            for element in &self.elements {
                element.setCornerCurve(curve);
            }
        }
        if scale_changed {
            for layer in [
                &self.backdrop_layer,
                &self.background_layer,
                &self.brightness_layer,
                &self.foreground_layer,
                &self.content_layer,
                &self.content_mask,
                &self.lensed_content_layer,
                &self.backdrop_field,
                &self.background_field,
                &self.foreground_field,
                &self.highlight_layer,
                &self.content_field,
            ] {
                layer.setContentsScale(scale);
            }
            for element in &self.elements {
                element.setContentsScale(scale);
            }
        }
        if brightness_changed {
            let b = settings.lens_brightness.clamp(0.5, 2.0) as f32;
            let active = (b - 1.0).abs() > 1e-4;
            self.brightness_layer.setHidden(!active);
            if active {
                let matrix: [f32; 20] = [
                    b, 0.0, 0.0, 0.0, 0.0, 0.0, b, 0.0, 0.0, 0.0, 0.0, 0.0, b, 0.0, 0.0, 0.0, 0.0,
                    0.0, 1.0, 0.0,
                ];
                let encoding =
                    CStr::from_bytes_with_nul(b"{CAColorMatrix=ffffffffffffffffffff}\0").unwrap();
                let matrix_val = unsafe {
                    NSValue::valueWithBytes_objCType(
                        ptr::NonNull::new(matrix.as_ptr() as *mut _).unwrap(),
                        ptr::NonNull::new(encoding.as_ptr() as *mut _).unwrap(),
                    )
                };
                unsafe {
                    self.brightness_layer.setValue_forKeyPath(
                        Some(&matrix_val),
                        ns_string!("filters.lensBrightness.inputColorMatrix"),
                    );
                }
            }
        }

        if content_transform_changed {
            let content_scale = settings.content_scale.clamp(0.75, 1.35);
            self.lensed_content_layer
                .setTransform(unsafe { CATransform3DIdentity });
            self.lensed_content_layer.setFrame(NSRect::new(
                NSPoint::new(-lens_frame.origin.x, -lens_frame.origin.y),
                view_frame.size,
            ));
            if (content_scale - 1.0).abs() > 1e-4 {
                let cx = lens_frame.origin.x + w * 0.5;
                let cy = lens_frame.origin.y + h * 0.5;
                let mut t = unsafe { CATransform3DIdentity };
                t.m11 = content_scale;
                t.m22 = content_scale;
                t.m41 = cx * (1.0 - content_scale);
                t.m42 = cy * (1.0 - content_scale);
                self.lensed_content_layer.setTransform(t);
            }
        }
        if content_sat_changed {
            set_f64_path(
                &self.lensed_content_layer,
                ns_string!("filters.lensedContentSat.inputAmount"),
                settings.content_saturation.clamp(0.0, 3.0),
            );
        }

        if first_apply {
            if self.runtime.supports_margin_width {
                set_f64(&self.background_layer, ns_string!("marginWidth"), 1.0);
                set_f64(&self.foreground_layer, ns_string!("marginWidth"), 0.0);
            }
            set_f64(
                &self.background_output,
                ns_string!("maximum"),
                BACKGROUND_OUTPUT_MAX.max(effective_outset),
            );
            set_f64(
                &self.foreground_output,
                ns_string!("maximum"),
                FOREGROUND_OUTPUT_MAX.max(effective_outset),
            );
            set_f64_path(
                &self.foreground_layer,
                ns_string!("filters.lensForeground.inputEdgeEnd"),
                0.0,
            );
            set_f64_path(
                &self.foreground_layer,
                ns_string!("filters.lensForeground.inputEdgeOpacityStart"),
                1.0,
            );
            set_f64_path(
                &self.foreground_layer,
                ns_string!("filters.lensForeground.inputEdgeOpacityEnd"),
                0.0,
            );
        }

        if backdrop_amount_changed {
            let backdrop_amount = 0.5 * radius * disp_p * settings.backdrop_displacement;
            if self.runtime.supports_margin_width {
                set_f64(
                    &self.backdrop_layer,
                    ns_string!("marginWidth"),
                    backdrop_amount,
                );
            }
            set_f64_path(
                &self.backdrop_layer,
                ns_string!("filters.lensBackdrop.inputAmount"),
                backdrop_amount,
            );
        }
        if backdrop_height_changed {
            let effective_height_scale = (settings.backdrop_height_scale
                * if settings.spring_lens_height {
                    height_p
                } else {
                    1.0
                })
            .max(0.05);
            set_f64_path(
                &self.backdrop_field,
                ns_string!("effect.height"),
                min_side * effective_height_scale,
            );
        }

        if content_amount_changed {
            set_f64_path(
                &self.content_layer,
                ns_string!("filters.lensContent.inputAmount"),
                -0.4 * radius * disp_p * settings.content_displacement,
            );
        }

        if appearance_changed
            && self
                .background_filter_keys
                .contains("inputBleedDarkenBlend")
        {
            set_f64_path(
                &self.background_layer,
                ns_string!("filters.lensBackground.inputBleedDarkenBlend"),
                if dark { 0.0 } else { 1.0 },
            );
        }

        if size_changed || settings_changed {
            set_f64_path(
                &self.backdrop_field,
                ns_string!("effect.curvature"),
                settings.backdrop_curvature.max(0.05),
            );
            set_f64_path(
                &self.content_field,
                ns_string!("effect.height"),
                0.32 * radius * settings.content_height_scale.max(0.05),
            );
            set_f64_path(
                &self.content_field,
                ns_string!("effect.curvature"),
                settings.content_curvature.max(0.05),
            );
            set_f64_path(
                &self.background_layer,
                ns_string!("filters.lensBackground.inputInnerRefractionAmount"),
                -0.3 * radius * settings.inner_refraction,
            );
            set_f64_path(
                &self.background_layer,
                ns_string!("filters.lensBackground.inputInnerRefractionHeight"),
                0.2 * radius * settings.inner_refraction_height.max(0.05),
            );
            set_f64_path(
                &self.background_layer,
                ns_string!("filters.lensBackground.inputShadowAmount"),
                0.5 * radius * settings.shadow,
            );
            if self
                .background_filter_keys
                .contains("inputRingShadowOpacity")
            {
                set_f64_path(
                    &self.background_layer,
                    ns_string!("filters.lensBackground.inputRingShadowOpacity"),
                    0.1 * settings.shadow,
                );
            }
            set_f64_path(
                &self.foreground_layer,
                ns_string!("filters.lensForeground.inputAberrationAmount"),
                (min_side / 19.0) * settings.aberration,
            );
            match settings.preset {
                GlassEffectPreset::MacOS => {
                    set_f64_path(
                        &self.foreground_layer,
                        ns_string!("filters.lensForeground.inputAberrationOffset"),
                        (radius / 0.9) * settings.aberration_offset,
                    );
                    set_f64_path(
                        &self.foreground_layer,
                        ns_string!("filters.lensForeground.inputAberrationAngle"),
                        -std::f64::consts::PI / 12.0,
                    );
                    set_f64_path(
                        &self.foreground_layer,
                        ns_string!("filters.lensForeground.inputEdgeStart"),
                        -0.4 * radius * settings.edge_start,
                    );
                }
                GlassEffectPreset::IOS => {
                    set_f64_path(
                        &self.foreground_layer,
                        ns_string!("filters.lensForeground.inputAberrationOffset"),
                        min_side * (4.0 / 17.0) * settings.aberration_offset,
                    );
                    set_f64_path(
                        &self.foreground_layer,
                        ns_string!("filters.lensForeground.inputAberrationAngle"),
                        0.2007128639793479,
                    );
                    set_f64_path(
                        &self.foreground_layer,
                        ns_string!("filters.lensForeground.inputEdgeStart"),
                        -0.35 * radius * settings.edge_start,
                    );
                }
            }
        }

        self.last_state = Some(next);
        CATransaction::commit();
    }
}

fn set_layer_single_filter(layer: &CALayer, filter: &NSObject) {
    let array = NSArray::from_slice(&[filter]);
    unsafe {
        layer.setValue_forKey(Some(&array), ns_string!("filters"));
    }
}

fn gpui_view(window: &Window) -> Option<Retained<NSView>> {
    let handle = HasWindowHandle::window_handle(window).ok()?;
    let RawWindowHandle::AppKit(appkit) = handle.as_raw() else {
        return None;
    };
    let ptr = appkit.ns_view.as_ptr().cast::<NSView>();
    unsafe { Retained::retain(ptr) }
}

const IDLE_LENS_TTL: Duration = Duration::from_secs(30);
const IDLE_PRUNE_INTERVAL: Duration = Duration::from_secs(10);

struct WindowLenses {
    lenses: HashMap<u64, LensStack>,
    floating_segmented: HashMap<u64, Rc<RefCell<FloatingSegmentedHost>>>,
    frame_generation: u64,
    draw_sweep_scheduled: bool,
    #[cfg(not(feature = "gpui-native-host"))]
    ca_sync_active: bool,
    last_prune: Option<Instant>,
}

impl Default for WindowLenses {
    fn default() -> Self {
        Self {
            lenses: HashMap::new(),
            floating_segmented: HashMap::new(),
            frame_generation: 0,
            draw_sweep_scheduled: false,
            #[cfg(not(feature = "gpui-native-host"))]
            ca_sync_active: false,
            last_prune: None,
        }
    }
}

impl WindowLenses {
    fn has_active_ca(&self) -> bool {
        self.lenses.values().any(|s| s.visible)
            || self
                .floating_segmented
                .values()
                .any(|s| s.borrow().needs_ca_sync())
    }
}

fn apply_glass_ca_sync(window: &Window, has_active_ca: bool, cx: &mut App) {
    #[cfg(feature = "gpui-native-host")]
    {
        cap_native_host::set_ca_transaction_sync(
            window,
            cap_native_host::CA_SYNC_GLASS_LENS,
            has_active_ca,
            cx,
        );
    }
    #[cfg(not(feature = "gpui-native-host"))]
    {
        let handle = Window::window_handle(window);
        if let Some(win_lenses) = cx.default_global::<GlassLenses>().0.get_mut(&handle) {
            if has_active_ca {
                win_lenses.ca_sync_active = true;
                window.set_presents_with_transaction(true);
            } else if win_lenses.ca_sync_active {
                win_lenses.ca_sync_active = false;
                window.set_presents_with_transaction(false);
            }
        }
    }
}

#[derive(Default)]
struct GlassLenses(HashMap<AnyWindowHandle, WindowLenses>);
impl Global for GlassLenses {}

fn ensure_window_close_hook(cx: &mut App) {
    if cx.try_global::<GlassLenses>().is_none() {
        cx.on_window_closed(|cx, closed| {
            cx.default_global::<GlassLenses>()
                .0
                .retain(|handle, win_lenses| {
                    let open = handle.window_id() != closed;
                    if !open {
                        for stack in win_lenses.lenses.values() {
                            stack.view.removeFromSuperview();
                        }
                        for host in win_lenses.floating_segmented.values() {
                            host.borrow().view.removeFromSuperview();
                        }
                    }
                    open
                });
        })
        .detach();
    }
}

fn schedule_draw_sweep_if_needed(
    window: &mut Window,
    handle: AnyWindowHandle,
    expected_gen: Option<u64>,
    cx: &mut App,
) {
    let Some(expected_gen) = expected_gen else {
        return;
    };
    let window_cx = RefCell::new(Some(window.to_async(cx)));
    let block = RcBlock::new(move || {
        let Some(mut window_cx) = window_cx.borrow_mut().take() else {
            return;
        };
        let _ = window_cx.update(|window, cx| {
            let has_active_ca = if cx.has_global::<GlassLenses>()
                && let Some(win_lenses) = cx.global_mut::<GlassLenses>().0.get_mut(&handle)
            {
                win_lenses.draw_sweep_scheduled = false;
                for stack in win_lenses.lenses.values_mut() {
                    if stack.painted_generation != expected_gen {
                        stack.hide();
                    }
                }
                for host in win_lenses.floating_segmented.values() {
                    let mut host = host.borrow_mut();
                    if host.painted_generation != expected_gen {
                        host.hide();
                    }
                    host.clear_frame_moved();
                }
                let now = Instant::now();
                if win_lenses
                    .last_prune
                    .is_none_or(|t| now.saturating_duration_since(t) >= IDLE_PRUNE_INTERVAL)
                {
                    win_lenses.last_prune = Some(now);
                    win_lenses.lenses.retain(|_, stack| {
                        let stale = !stack.visible
                            && stack
                                .hidden_at
                                .is_some_and(|t| now.saturating_duration_since(t) >= IDLE_LENS_TTL);
                        if stale {
                            stack.view.removeFromSuperview();
                        }
                        !stale
                    });
                }
                Some(win_lenses.has_active_ca())
            } else {
                None
            };
            if let Some(has_active_ca) = has_active_ca {
                apply_glass_ca_sync(window, has_active_ca, cx);
            }
        });
    });
    unsafe {
        NSOperationQueue::mainQueue().addOperationWithBlock(&block);
    }
}

pub fn is_glass_lens_available() -> bool {
    !LENS_RUNTIME_FAILED.load(Ordering::Relaxed) && GlassEffectRuntime::shared().is_some()
}

#[cfg_attr(not(feature = "solarium-controls-test"), allow(dead_code))]
pub fn is_floating_glass_available() -> bool {
    is_solarium_os()
        && !GLASS_VIEW_FAILED.load(Ordering::Relaxed)
        && is_glass_lens_available()
        && AnyClass::get(c"NSGlassEffectView").is_some()
}

fn with_window_lenses(
    window: &mut Window,
    cx: &mut App,
    f: impl FnOnce(MainThreadMarker, &NSView, f64, &mut WindowLenses) -> bool,
) -> bool {
    let Some(mtm) = MainThreadMarker::new() else {
        return false;
    };
    let Some(host_view) = gpui_view(window) else {
        return false;
    };
    let handle = Window::window_handle(window);
    ensure_window_close_hook(cx);

    let backing_scale = f64::from(window.scale_factor());
    let win_lenses = cx
        .default_global::<GlassLenses>()
        .0
        .entry(handle)
        .or_default();

    // GPUI runs `window.on_next_frame` callbacks even on non-dirty vsyncs where `draw()` is
    // skipped; bump the generation only during an actual draw and sweep once that draw finishes.
    let schedule_sweep = if !win_lenses.draw_sweep_scheduled {
        win_lenses.draw_sweep_scheduled = true;
        win_lenses.frame_generation = win_lenses.frame_generation.wrapping_add(1);
        Some(win_lenses.frame_generation)
    } else {
        None
    };

    let ok = f(mtm, &host_view, backing_scale, win_lenses);
    let has_active_ca = win_lenses.has_active_ca();
    apply_glass_ca_sync(window, has_active_ca, cx);
    schedule_draw_sweep_if_needed(window, handle, schedule_sweep, cx);
    ok
}

pub fn paint_glass_lens(window: &mut Window, params: GlassLensParams, cx: &mut App) -> bool {
    let Some(runtime) = GlassEffectRuntime::shared() else {
        return false;
    };
    with_window_lenses(window, cx, |mtm, host_view, backing_scale, win_lenses| {
        if !win_lenses.lenses.contains_key(&params.lens_id) {
            let Some(stack) = LensStack::new(mtm, runtime) else {
                mark_lens_runtime_failed("LensStack::new returned None");
                return false;
            };
            host_view.addSubview(&stack.view);
            win_lenses.lenses.insert(params.lens_id, stack);
        }
        let frame_gen = win_lenses.frame_generation;
        let Some(stack) = win_lenses.lenses.get_mut(&params.lens_id) else {
            return false;
        };
        if unsafe { stack.view.superview() }.is_none() {
            host_view.addSubview(&stack.view);
        }
        stack.update(host_view, &params, backing_scale);
        stack.painted_generation = frame_gen;
        true
    })
}

pub fn hide_glass_lens(window: &Window, lens_id: u64, cx: &mut App) {
    if !cx.has_global::<GlassLenses>() {
        return;
    }
    let handle = Window::window_handle(window);
    let has_active_ca = cx
        .global_mut::<GlassLenses>()
        .0
        .get_mut(&handle)
        .map(|win_lenses| {
            if let Some(stack) = win_lenses.lenses.get_mut(&lens_id) {
                stack.hide();
            }
            win_lenses.has_active_ca()
        });
    if let Some(has_active_ca) = has_active_ca {
        apply_glass_ca_sync(window, has_active_ca, cx);
    }
}

#[cfg_attr(not(feature = "solarium-controls-test"), allow(dead_code))]
pub fn paint_floating_segmented(
    window: &mut Window,
    params: FloatingSegmentedParams,
    cx: &mut App,
) -> bool {
    let runtime = GlassEffectRuntime::shared();
    with_window_lenses(window, cx, |mtm, host_view, backing_scale, win_lenses| {
        let host_rc = win_lenses
            .floating_segmented
            .entry(params.host_id)
            .or_insert_with(|| {
                let host = Rc::new(RefCell::new(FloatingSegmentedHost::new(
                    mtm,
                    params.host_id,
                    runtime,
                )));
                register_native_host(params.host_id, &host);
                host_view.addSubview(&host.borrow().view);
                host
            })
            .clone();
        let frame_gen = win_lenses.frame_generation;
        let mut host = host_rc.borrow_mut();
        if unsafe { host.view.superview() }.is_none() {
            host_view.addSubview(&host.view);
        }
        host.update(host_view, &params, backing_scale);
        host.painted_generation = frame_gen;
        true
    })
}

#[cfg_attr(not(feature = "solarium-controls-test"), allow(dead_code))]
pub fn sync_native_floating_segmented(
    window: &mut Window,
    config: NativeFloatingSegmentedConfig,
    cx: &mut App,
) -> bool {
    let runtime = GlassEffectRuntime::shared();
    let host_id = config.host_id;
    with_window_lenses(window, cx, |mtm, host_view, backing_scale, win_lenses| {
        if !win_lenses.floating_segmented.contains_key(&host_id) {
            let host = Rc::new(RefCell::new(FloatingSegmentedHost::new(
                mtm, host_id, runtime,
            )));
            if !host.borrow().has_native_glass() {
                mark_glass_view_failed("native glass or lens stack failed to initialize");
                return false;
            }
            register_native_host(host_id, &host);
            host_view.addSubview(&host.borrow().view);
            win_lenses.floating_segmented.insert(host_id, host);
        }
        let frame_gen = win_lenses.frame_generation;
        let Some(host_rc) = win_lenses.floating_segmented.get(&host_id).cloned() else {
            return false;
        };
        let mut host = host_rc.borrow_mut();
        if unsafe { host.view.superview() }.is_none() {
            host_view.addSubview(&host.view);
        }
        host.sync_native_config(host_view, config, backing_scale);
        host.painted_generation = frame_gen;
        true
    })
}

#[cfg_attr(not(feature = "solarium-controls-test"), allow(dead_code))]
pub fn hide_floating_segmented(window: &Window, host_id: u64, cx: &mut App) {
    if !cx.has_global::<GlassLenses>() {
        return;
    }
    let handle = Window::window_handle(window);
    let has_active_ca = cx
        .global_mut::<GlassLenses>()
        .0
        .get_mut(&handle)
        .map(|win_lenses| {
            if let Some(host) = win_lenses.floating_segmented.get(&host_id) {
                host.borrow_mut().hide();
            }
            win_lenses.has_active_ca()
        });
    if let Some(has_active_ca) = has_active_ca {
        apply_glass_ca_sync(window, has_active_ca, cx);
    }
}

#[cfg_attr(not(feature = "solarium-controls-test"), allow(dead_code))]
pub fn hide_all_lenses(window: &Window, cx: &mut App) {
    if !cx.has_global::<GlassLenses>() {
        return;
    }
    let handle = Window::window_handle(window);
    let has_active_ca = cx
        .global_mut::<GlassLenses>()
        .0
        .get_mut(&handle)
        .map(|win_lenses| {
            for stack in win_lenses.lenses.values_mut() {
                stack.hide();
            }
            for host in win_lenses.floating_segmented.values() {
                host.borrow_mut().hide();
            }
            win_lenses.has_active_ca()
        });
    if let Some(has_active_ca) = has_active_ca {
        apply_glass_ca_sync(window, has_active_ca, cx);
    }
}

pub fn reduce_motion() -> bool {
    NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}

pub fn differentiate_without_color() -> bool {
    NSWorkspace::sharedWorkspace().accessibilityDisplayShouldDifferentiateWithoutColor()
}

pub fn ensure_accessibility_observer(cx: &App) {
    thread_local! {
        static INSTALLED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }
    if INSTALLED.with(|c| c.replace(true)) {
        return;
    }
    let async_app = cx.to_async();
    let block = RcBlock::new(move |_notification: ptr::NonNull<NSNotification>| {
        let _ = async_app.update(|cx| cx.refresh_windows());
    });
    let center = NSWorkspace::sharedWorkspace().notificationCenter();
    let queue = NSOperationQueue::mainQueue();
    let _token = unsafe {
        center.addObserverForName_object_queue_usingBlock(
            Some(NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification),
            None,
            Some(&queue),
            &block,
        )
    };
    std::mem::forget(_token);
}

pub fn perform_alignment_haptic() {
    let performer = NSHapticFeedbackManager::defaultPerformer();
    performer.performFeedbackPattern_performanceTime(
        NSHapticFeedbackPattern::Alignment,
        NSHapticFeedbackPerformanceTime::Now,
    );
}

pub fn perform_level_change_haptic() {
    let performer = NSHapticFeedbackManager::defaultPerformer();
    performer.performFeedbackPattern_performanceTime(
        NSHapticFeedbackPattern::LevelChange,
        NSHapticFeedbackPerformanceTime::Now,
    );
}
