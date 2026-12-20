use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    App, Bounds, Context, Entity, FontWeight, Hsla, IntoElement, ParentElement, Render,
    ScrollHandle, SharedString, Styled, Subscription, TitlebarOptions, Window, WindowBounds,
    WindowOptions, div, point, prelude::*, px, rgb, size,
};

use crate::platform::glass_lens::{
    self, GlassControlsTuning, GlassEffectPreset, GlassEffectSettings, SPRING_PRESETS,
};
use crate::theme::Theme;
use crate::ui::solarium_segmented::SolariumSegmentedControl;
use crate::ui::{
    self, SegmentItem as SolariumSegmentItem, SegmentSizing, SegmentedOrientation, SliderTrack,
    TabBar, TextInput, TextInputEvent, TextInputState, ToggleSize,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum ElementTab {
    Switch,
    Slider,
    Segmented,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum InspectorSubTab {
    Optics,
    Dimensions,
    Physics,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SpringTarget {
    SwitchLensHeight,
    SwitchJelly,
    SliderJelly,
    SliderOvershoot,
    SegmentedTravel,
    SegmentedJelly,
}

impl SpringTarget {
    fn get(self, tuning: &GlassControlsTuning) -> (f32, f32) {
        match self {
            Self::SwitchLensHeight => (
                tuning.switch_lens_height_response,
                tuning.switch_lens_height_bounce,
            ),
            Self::SwitchJelly => (tuning.switch_jelly_response, tuning.switch_jelly_bounce),
            Self::SliderJelly => (tuning.slider_jelly_response, tuning.slider_jelly_bounce),
            Self::SliderOvershoot => (
                tuning.slider_overshoot_settle_secs,
                tuning.slider_overshoot_bounce,
            ),
            Self::SegmentedTravel => (tuning.segmented_travel_secs, tuning.segmented_travel_bounce),
            Self::SegmentedJelly => (
                tuning.segmented_jelly_response,
                tuning.segmented_jelly_bounce,
            ),
        }
    }

    fn apply(self, tuning: &mut GlassControlsTuning, response: f32, bounce: f32) {
        match self {
            Self::SwitchLensHeight => {
                tuning.switch_lens_height_response = response;
                tuning.switch_lens_height_bounce = bounce;
            }
            Self::SwitchJelly => {
                tuning.switch_jelly_response = response;
                tuning.switch_jelly_bounce = bounce;
            }
            Self::SliderJelly => {
                tuning.slider_jelly_response = response;
                tuning.slider_jelly_bounce = bounce;
            }
            Self::SliderOvershoot => {
                tuning.slider_overshoot_settle_secs = response;
                tuning.slider_overshoot_bounce = bounce;
            }
            Self::SegmentedTravel => {
                tuning.segmented_travel_secs = response;
                tuning.segmented_travel_bounce = bounce;
            }
            Self::SegmentedJelly => {
                tuning.segmented_jelly_response = response;
                tuning.segmented_jelly_bounce = bounce;
            }
        }
    }
}

struct TuningSliderSpec {
    id: &'static str,
    label: &'static str,
    description: &'static str,
    min: f32,
    max: f32,
    step: f32,
    unit: &'static str,
    get: fn(&GlassControlsTuning, ElementTab) -> f32,
    set: fn(&mut GlassControlsTuning, ElementTab, f32),
}

#[derive(Clone, Copy)]
struct SpecGroup {
    id: &'static str,
    title: &'static str,
    spring: Option<SpringTarget>,
    specs: &'static [TuningSliderSpec],
}

fn lens_ref(tuning: &GlassControlsTuning, tab: ElementTab) -> &GlassEffectSettings {
    match tab {
        ElementTab::Switch => &tuning.switch_lens,
        ElementTab::Slider => &tuning.slider_lens,
        ElementTab::Segmented => &tuning.segmented_lens,
    }
}

fn lens_mut(tuning: &mut GlassControlsTuning, tab: ElementTab) -> &mut GlassEffectSettings {
    match tab {
        ElementTab::Switch => &mut tuning.switch_lens,
        ElementTab::Slider => &mut tuning.slider_lens,
        ElementTab::Segmented => &mut tuning.segmented_lens,
    }
}

const OPTICS_GROUPS: &[SpecGroup] = &[
    SpecGroup {
        id: "grp-opt-backdrop",
        title: "Backdrop & Lens Geometry",
        spring: None,
        specs: &[
            TuningSliderSpec {
                id: "opt-backdrop-disp",
                label: "Backdrop displacement",
                description: "Magnification warp strength applied to content behind the lens.",
                min: 0.0,
                max: 2.0,
                step: 0.02,
                unit: "×",
                get: |t, tab| lens_ref(t, tab).backdrop_displacement as f32,
                set: |t, tab, v| lens_mut(t, tab).backdrop_displacement = f64::from(v),
            },
            TuningSliderSpec {
                id: "opt-curvature",
                label: "Backdrop curvature",
                description: "Convexity profile of the lens surface driving displacement falloff.",
                min: 0.2,
                max: 2.0,
                step: 0.05,
                unit: "×",
                get: |t, tab| lens_ref(t, tab).backdrop_curvature as f32,
                set: |t, tab, v| lens_mut(t, tab).backdrop_curvature = f64::from(v),
            },
            TuningSliderSpec {
                id: "opt-height-scale",
                label: "Lens height",
                description: "Virtual thickness of the glass dome relative to the thumb height.",
                min: 0.2,
                max: 2.0,
                step: 0.05,
                unit: "×",
                get: |t, tab| lens_ref(t, tab).backdrop_height_scale as f32,
                set: |t, tab, v| lens_mut(t, tab).backdrop_height_scale = f64::from(v),
            },
        ],
    },
    SpecGroup {
        id: "grp-opt-refract",
        title: "Refraction & Dispersion",
        spring: None,
        specs: &[
            TuningSliderSpec {
                id: "opt-inner-refract",
                label: "Inner refraction",
                description: "Intensity of edge refraction bending light around the glass bevel.",
                min: 0.0,
                max: 2.5,
                step: 0.05,
                unit: "×",
                get: |t, tab| lens_ref(t, tab).inner_refraction as f32,
                set: |t, tab, v| lens_mut(t, tab).inner_refraction = f64::from(v),
            },
            TuningSliderSpec {
                id: "opt-refract-height",
                label: "Refraction height",
                description: "Width of the inner refracting rim band inside the lens perimeter.",
                min: 0.2,
                max: 2.5,
                step: 0.05,
                unit: "×",
                get: |t, tab| lens_ref(t, tab).inner_refraction_height as f32,
                set: |t, tab, v| lens_mut(t, tab).inner_refraction_height = f64::from(v),
            },
            TuningSliderSpec {
                id: "opt-aberration",
                label: "Chromatic aberration",
                description: "RGB color fringing strength along the refracted glass edge.",
                min: 0.0,
                max: 2.5,
                step: 0.05,
                unit: "×",
                get: |t, tab| lens_ref(t, tab).aberration as f32,
                set: |t, tab, v| lens_mut(t, tab).aberration = f64::from(v),
            },
            TuningSliderSpec {
                id: "opt-aberration-offset",
                label: "Aberration offset",
                description: "Radial distance where chromatic dispersion begins near the rim.",
                min: 0.0,
                max: 2.0,
                step: 0.05,
                unit: "×",
                get: |t, tab| lens_ref(t, tab).aberration_offset as f32,
                set: |t, tab, v| lens_mut(t, tab).aberration_offset = f64::from(v),
            },
            TuningSliderSpec {
                id: "opt-edge-start",
                label: "Edge start",
                description: "Inward start point of the foreground edge-brightening gradient.",
                min: 0.0,
                max: 2.0,
                step: 0.05,
                unit: "×",
                get: |t, tab| lens_ref(t, tab).edge_start as f32,
                set: |t, tab, v| lens_mut(t, tab).edge_start = f64::from(v),
            },
        ],
    },
    SpecGroup {
        id: "grp-opt-light",
        title: "Lighting & Shadow",
        spring: None,
        specs: &[
            TuningSliderSpec {
                id: "opt-rim",
                label: "Rim highlight",
                description: "Opacity of the top-left and bottom-right specular key/fill rim.",
                min: 0.0,
                max: 2.5,
                step: 0.05,
                unit: "×",
                get: |t, tab| lens_ref(t, tab).rim_highlight as f32,
                set: |t, tab, v| lens_mut(t, tab).rim_highlight = f64::from(v),
            },
            TuningSliderSpec {
                id: "opt-shadow",
                label: "Shadow",
                description: "Intensity of the lifted drop and ring shadow beneath the lens.",
                min: 0.0,
                max: 2.5,
                step: 0.05,
                unit: "×",
                get: |t, tab| lens_ref(t, tab).shadow as f32,
                set: |t, tab, v| lens_mut(t, tab).shadow = f64::from(v),
            },
            TuningSliderSpec {
                id: "opt-lens-brightness",
                label: "Lens brightness",
                description: "Multiplicative brightness filter applied inside the lens (1.10 = 110%).",
                min: 0.50,
                max: 1.60,
                step: 0.02,
                unit: "×",
                get: |t, tab| lens_ref(t, tab).lens_brightness as f32,
                set: |t, tab, v| lens_mut(t, tab).lens_brightness = f64::from(v),
            },
        ],
    },
];

const SWITCH_OPTICS_GROUPS: &[SpecGroup] = OPTICS_GROUPS;

const SLIDER_OPTICS_GROUPS: &[SpecGroup] = &[OPTICS_GROUPS[1], OPTICS_GROUPS[2]];

const SEGMENTED_OPTICS_GROUPS: &[SpecGroup] = &[
    SpecGroup {
        id: "grp-opt-content",
        title: "Content Lensing (@2 Lensed Content)",
        spring: None,
        specs: &[
            TuningSliderSpec {
                id: "opt-content-disp",
                label: "Content displacement",
                description: "Convex rim magnification applied to active icons/labels inside @2 lensedContentLayer.",
                min: 0.0,
                max: 3.0,
                step: 0.05,
                unit: "×",
                get: |t, tab| lens_ref(t, tab).content_displacement as f32,
                set: |t, tab, v| lens_mut(t, tab).content_displacement = f64::from(v),
            },
            TuningSliderSpec {
                id: "opt-content-height",
                label: "Content rim width",
                description: "Width of the @2 convex rim band; lower keeps more of the center flat and crisp.",
                min: 0.2,
                max: 2.5,
                step: 0.05,
                unit: "×",
                get: |t, tab| lens_ref(t, tab).content_height_scale as f32,
                set: |t, tab, v| lens_mut(t, tab).content_height_scale = f64::from(v),
            },
            TuningSliderSpec {
                id: "opt-content-curve",
                label: "Content curvature",
                description: "Curvature steepness of the @2 content lensing dome.",
                min: 0.1,
                max: 3.0,
                step: 0.05,
                unit: "",
                get: |t, tab| lens_ref(t, tab).content_curvature as f32,
                set: |t, tab, v| lens_mut(t, tab).content_curvature = f64::from(v),
            },
            TuningSliderSpec {
                id: "opt-content-scale",
                label: "Content scale",
                description: "Uniform magnification of icons/labels inside the lensed content layer.",
                min: 0.85,
                max: 1.25,
                step: 0.01,
                unit: "×",
                get: |t, tab| lens_ref(t, tab).content_scale as f32,
                set: |t, tab, v| lens_mut(t, tab).content_scale = f64::from(v),
            },
            TuningSliderSpec {
                id: "opt-content-sat",
                label: "Content saturation",
                description: "Color saturation applied directly to active icons/labels inside @2 lensedContentLayer.",
                min: 0.0,
                max: 3.0,
                step: 0.05,
                unit: "×",
                get: |t, tab| lens_ref(t, tab).content_saturation as f32,
                set: |t, tab, v| lens_mut(t, tab).content_saturation = f64::from(v),
            },
        ],
    },
    OPTICS_GROUPS[0],
    OPTICS_GROUPS[1],
    OPTICS_GROUPS[2],
];

const SEGMENTED_DIM_GROUPS: &[SpecGroup] = &[SpecGroup {
    id: "grp-seg-dims",
    title: "Segmented Geometry & Expansion",
    spring: None,
    specs: &[
        TuningSliderSpec {
            id: "dim-seg-thickness",
            label: "Thickness",
            description: "Cross-axis thickness of the segmented control capsule.",
            min: 32.0,
            max: 64.0,
            step: 1.0,
            unit: "px",
            get: |t, _| t.segmented_thickness,
            set: |t, _, v| t.segmented_thickness = v,
        },
        TuningSliderSpec {
            id: "dim-seg-scale",
            label: "Total scale",
            description: "Uniform scale multiplier applied to the segmented demos.",
            min: 0.6,
            max: 1.5,
            step: 0.05,
            unit: "×",
            get: |t, _| t.segmented_total_scale,
            set: |t, _, v| t.segmented_total_scale = v,
        },
        TuningSliderSpec {
            id: "dim-seg-inset",
            label: "Track inset",
            description: "Padding between the outer track capsule and the resting indicator pill.",
            min: 0.0,
            max: 8.0,
            step: 0.5,
            unit: "px",
            get: |t, _| t.segmented_inset,
            set: |t, _, v| t.segmented_inset = v,
        },
        TuningSliderSpec {
            id: "dim-seg-spacing",
            label: "Segment spacing",
            description: "Gap between adjacent segments along the main axis.",
            min: 0.0,
            max: 12.0,
            step: 0.5,
            unit: "px",
            get: |t, _| t.segmented_spacing,
            set: |t, _, v| t.segmented_spacing = v,
        },
        TuningSliderSpec {
            id: "dim-seg-exp-main",
            label: "Lift expansion (main)",
            description: "Extra main-axis pill growth while the glass lens is bloomed.",
            min: 0.0,
            max: 24.0,
            step: 1.0,
            unit: "px",
            get: |t, _| t.segmented_expansion_main,
            set: |t, _, v| t.segmented_expansion_main = v,
        },
        TuningSliderSpec {
            id: "dim-seg-exp-cross",
            label: "Lift expansion (cross)",
            description: "Extra cross-axis pill growth while the glass lens is bloomed.",
            min: 0.0,
            max: 16.0,
            step: 0.5,
            unit: "px",
            get: |t, _| t.segmented_expansion_cross,
            set: |t, _, v| t.segmented_expansion_cross = v,
        },
    ],
}];

const SEGMENTED_PHYSICS_GROUPS: &[SpecGroup] = &[
    SpecGroup {
        id: "grp-seg-travel",
        title: "Indicator Travel & Bloom",
        spring: Some(SpringTarget::SegmentedTravel),
        specs: &[
            TuningSliderSpec {
                id: "phy-seg-travel-secs",
                label: "Travel response",
                description: "Spring duration for indicator travel between segments.",
                min: 0.08,
                max: 0.80,
                step: 0.01,
                unit: "s",
                get: |t, _| t.segmented_travel_secs,
                set: |t, _, v| t.segmented_travel_secs = v,
            },
            TuningSliderSpec {
                id: "phy-seg-travel-bounce",
                label: "Travel bounce",
                description: "Spring bounce when landing on a segment.",
                min: 0.0,
                max: 0.60,
                step: 0.02,
                unit: "",
                get: |t, _| t.segmented_travel_bounce,
                set: |t, _, v| t.segmented_travel_bounce = v,
            },
            TuningSliderSpec {
                id: "phy-seg-bloom-secs",
                label: "Bloom duration",
                description: "Spring duration for indicator glass lift and settle.",
                min: 0.08,
                max: 0.60,
                step: 0.01,
                unit: "s",
                get: |t, _| t.segmented_bloom_secs,
                set: |t, _, v| t.segmented_bloom_secs = v,
            },
            TuningSliderSpec {
                id: "phy-seg-bloom-speed",
                label: "Bloom speed",
                description: "Playback speed multiplier for segmented glass bloom.",
                min: 0.25,
                max: 2.5,
                step: 0.05,
                unit: "x",
                get: |t, _| t.segmented_bloom_speed,
                set: |t, _, v| t.segmented_bloom_speed = v,
            },
            TuningSliderSpec {
                id: "phy-seg-mat-fade",
                label: "Material fade rate",
                description: "How quickly the resting solid pill fades out as the glass lens blooms.",
                min: 0.5,
                max: 3.0,
                step: 0.05,
                unit: "x",
                get: |t, _| t.segmented_material_fade_rate,
                set: |t, _, v| t.segmented_material_fade_rate = v,
            },
        ],
    },
    SpecGroup {
        id: "grp-seg-glow",
        title: "Touch Glow & Resting Selection Filter (Floating)",
        spring: None,
        specs: &[
            TuningSliderSpec {
                id: "phy-seg-sel-darken-dark",
                label: "Selection darken (dark)",
                description: "plusD darken filter strength on the resting Tab Bar selection pill in dark mode.",
                min: 0.0,
                max: 0.50,
                step: 0.01,
                unit: "",
                get: |t, _| t.segmented_selection_darken_dark,
                set: |t, _, v| t.segmented_selection_darken_dark = v,
            },
            TuningSliderSpec {
                id: "phy-seg-sel-darken-light",
                label: "Selection darken (light)",
                description: "plusD darken filter strength on the resting Tab Bar selection pill in light mode.",
                min: 0.0,
                max: 0.50,
                step: 0.01,
                unit: "",
                get: |t, _| t.segmented_selection_darken_light,
                set: |t, _, v| t.segmented_selection_darken_light = v,
            },
            TuningSliderSpec {
                id: "phy-seg-glow",
                label: "Glow opacity",
                description: "Pointer-tracking radial GlassGlow intensity (0 = off).",
                min: 0.0,
                max: 0.80,
                step: 0.02,
                unit: "",
                get: |t, _| t.segmented_glow_opacity,
                set: |t, _, v| t.segmented_glow_opacity = v,
            },
            TuningSliderSpec {
                id: "phy-seg-glow-rad",
                label: "Glow radius scale",
                description: "Multiplier for the radial glow diameter across the glass body.",
                min: 0.3,
                max: 3.0,
                step: 0.05,
                unit: "×",
                get: |t, _| t.segmented_glow_radius_scale,
                set: |t, _, v| t.segmented_glow_radius_scale = v,
            },
            TuningSliderSpec {
                id: "phy-seg-glow-hdr",
                label: "Glow HDR boost",
                description: "Extended-sRGB luminance multiplier for additive plusL brightening.",
                min: 1.0,
                max: 3.0,
                step: 0.05,
                unit: "×",
                get: |t, _| t.segmented_glow_hdr_boost,
                set: |t, _, v| t.segmented_glow_hdr_boost = v,
            },
            TuningSliderSpec {
                id: "phy-seg-glow-in",
                label: "Glow fade-in",
                description: "Spring duration for the touch glow to fade in on press.",
                min: 0.04,
                max: 0.50,
                step: 0.02,
                unit: "s",
                get: |t, _| t.segmented_glow_fade_in_secs,
                set: |t, _, v| t.segmented_glow_fade_in_secs = v,
            },
            TuningSliderSpec {
                id: "phy-seg-glow-out",
                label: "Glow fade-out",
                description: "Spring duration for the touch glow to fade out on release.",
                min: 0.06,
                max: 0.80,
                step: 0.02,
                unit: "s",
                get: |t, _| t.segmented_glow_fade_out_secs,
                set: |t, _, v| t.segmented_glow_fade_out_secs = v,
            },
        ],
    },
    SpecGroup {
        id: "grp-seg-glass-reflection",
        title: "NSGlassEffectView Edge Sampling & Blur",
        spring: None,
        specs: &[
            TuningSliderSpec {
                id: "phy-glass-refr-amount",
                label: "Edge sample reach",
                description: "Multiplier for inputInnerRefractionAmount (-20pt default) & backdrop marginWidth — pulls surrounding colors further into the glass edge.",
                min: 0.0,
                max: 4.0,
                step: 0.05,
                unit: "×",
                get: |t, _| t.glass_reflection.refraction_amount,
                set: |t, _, v| t.glass_reflection.refraction_amount = v,
            },
            TuningSliderSpec {
                id: "phy-glass-refr-height",
                label: "Edge band depth",
                description: "Multiplier for inputInnerRefractionHeight (10pt default) — how deep inward from the rim the sampled color band extends.",
                min: 0.0,
                max: 4.0,
                step: 0.05,
                unit: "×",
                get: |t, _| t.glass_reflection.refraction_height,
                set: |t, _, v| t.glass_reflection.refraction_height = v,
            },
            TuningSliderSpec {
                id: "phy-glass-blur-rad",
                label: "Glass blur radius",
                description: "NSGlassEffectView glassBackground inputBlurRadius (5px default).",
                min: 0.0,
                max: 30.0,
                step: 0.5,
                unit: "px",
                get: |t, _| t.glass_reflection.blur_radius,
                set: |t, _, v| t.glass_reflection.blur_radius = v,
            },
            TuningSliderSpec {
                id: "phy-glass-blur-fill-rad",
                label: "Blur fill radius",
                description: "NSGlassEffectView inputBlurFillBlurRadius (8px default) — wide soft color fill blur.",
                min: 0.0,
                max: 40.0,
                step: 0.5,
                unit: "px",
                get: |t, _| t.glass_reflection.blur_fill_radius,
                set: |t, _, v| t.glass_reflection.blur_fill_radius = v,
            },
            TuningSliderSpec {
                id: "phy-glass-face-sat",
                label: "Face color saturation",
                description: "NSGlassEffectView inputFaceColorMatrixSaturation (1.3× default) — intensifies sampled surrounding colors.",
                min: 0.5,
                max: 3.0,
                step: 0.05,
                unit: "×",
                get: |t, _| t.glass_reflection.face_saturation,
                set: |t, _, v| t.glass_reflection.face_saturation = v,
            },
            TuningSliderSpec {
                id: "phy-glass-bleed-op",
                label: "Color bleed opacity",
                description: "NSGlassEffectView inputBleedOpacity (0 = default) — additional surrounding color bleed pass.",
                min: 0.0,
                max: 1.0,
                step: 0.02,
                unit: "",
                get: |t, _| t.glass_reflection.bleed_opacity,
                set: |t, _, v| t.glass_reflection.bleed_opacity = v,
            },
        ],
    },
    SpecGroup {
        id: "grp-seg-jelly",
        title: "Indicator Elastic Jelly",
        spring: Some(SpringTarget::SegmentedJelly),
        specs: &[
            TuningSliderSpec {
                id: "phy-seg-jelly-dist",
                label: "Jelly distortion",
                description: "Overall squash/stretch amplitude of the indicator pill.",
                min: 0.0,
                max: 2.0,
                step: 0.02,
                unit: "",
                get: |t, _| t.segmented_jelly_distortion,
                set: |t, _, v| t.segmented_jelly_distortion = v,
            },
            TuningSliderSpec {
                id: "phy-seg-jelly-main",
                label: "Max drag stretch",
                description: "Soft-limited horizontal drag stretch (iOS 27 native: 0.12).",
                min: 0.0,
                max: 0.40,
                step: 0.01,
                unit: "",
                get: |t, _| t.segmented_jelly_main_axis,
                set: |t, _, v| t.segmented_jelly_main_axis = v,
            },
            TuningSliderSpec {
                id: "phy-seg-jelly-cross",
                label: "Travel thinning",
                description: "Vertical thinning per unit of travel stretch (iOS 27 native: 0.55).",
                min: 0.0,
                max: 1.50,
                step: 0.05,
                unit: "",
                get: |t, _| t.segmented_jelly_cross_axis,
                set: |t, _, v| t.segmented_jelly_cross_axis = v,
            },
            TuningSliderSpec {
                id: "phy-seg-jelly-resp",
                label: "Trailing duration",
                description: "Duration of the trailing-edge spring (iOS 27 native: 0.66s).",
                min: 0.08,
                max: 1.50,
                step: 0.01,
                unit: "s",
                get: |t, _| t.segmented_jelly_response,
                set: |t, _, v| t.segmented_jelly_response = v,
            },
            TuningSliderSpec {
                id: "phy-seg-jelly-bounce",
                label: "Trailing bounce",
                description: "Bounce of the trailing-edge spring driving landing squish (iOS 27 native: 0.31).",
                min: 0.0,
                max: 0.90,
                step: 0.01,
                unit: "",
                get: |t, _| t.segmented_jelly_bounce,
                set: |t, _, v| t.segmented_jelly_bounce = v,
            },
            TuningSliderSpec {
                id: "phy-seg-jelly-pulse",
                label: "Travel stretch",
                description: "Forward travel stretch target after a tap (iOS 27 native: 0.19).",
                min: 0.0,
                max: 0.50,
                step: 0.01,
                unit: "",
                get: |t, _| t.segmented_jelly_travel_pulse,
                set: |t, _, v| t.segmented_jelly_travel_pulse = v,
            },
            TuningSliderSpec {
                id: "phy-seg-jelly-launch",
                label: "Travel stretch duration",
                description: "Spring duration that raises the travel stretch (iOS 27 native: 0.41s).",
                min: 0.05,
                max: 0.80,
                step: 0.01,
                unit: "s",
                get: |t, _| t.segmented_jelly_launch_secs,
                set: |t, _, v| t.segmented_jelly_launch_secs = v,
            },
            TuningSliderSpec {
                id: "phy-seg-jelly-hold",
                label: "Travel stretch hold",
                description: "Delay before travel stretch relaxes (iOS 27 native: 0.12s).",
                min: 0.0,
                max: 0.40,
                step: 0.005,
                unit: "s",
                get: |t, _| t.segmented_jelly_hold_secs,
                set: |t, _, v| t.segmented_jelly_hold_secs = v,
            },
            TuningSliderSpec {
                id: "phy-seg-jelly-kick",
                label: "Compression bulge",
                description: "Vertical bulge per unit of landing squish (iOS 27 native: 1.15).",
                min: 0.0,
                max: 2.50,
                step: 0.05,
                unit: "",
                get: |t, _| t.segmented_jelly_landing_kick,
                set: |t, _, v| t.segmented_jelly_landing_kick = v,
            },
            TuningSliderSpec {
                id: "phy-seg-jelly-vel",
                label: "Drag high-pass tau",
                description: "High-pass time constant for the drag oscillator (iOS 27 native: 0.14s).",
                min: 0.03,
                max: 0.50,
                step: 0.01,
                unit: "s",
                get: |t, _| t.segmented_jelly_velocity_scale,
                set: |t, _, v| t.segmented_jelly_velocity_scale = v,
            },
        ],
    },
    SpecGroup {
        id: "grp-seg-stretch",
        title: "Rubber-Band & Floating Body Stretch",
        spring: None,
        specs: &[
            TuningSliderSpec {
                id: "phy-seg-rb-max",
                label: "Rubber-band max",
                description: "Maximum asymptotic travel past the first/last segment.",
                min: 0.0,
                max: 32.0,
                step: 1.0,
                unit: "px",
                get: |t, _| t.segmented_rubber_band_max,
                set: |t, _, v| t.segmented_rubber_band_max = v,
            },
            TuningSliderSpec {
                id: "phy-seg-rb-res",
                label: "Rubber-band resistance",
                description: "Asymptotic resistance curve when over-dragging past either edge.",
                min: 0.05,
                max: 1.2,
                step: 0.05,
                unit: "",
                get: |t, _| t.segmented_rubber_band_resistance,
                set: |t, _, v| t.segmented_rubber_band_resistance = v,
            },
            TuningSliderSpec {
                id: "phy-seg-flex",
                label: "Edge flex stretch",
                description: "Extra pill elongation when pulling against either end of the track.",
                min: 0.0,
                max: 0.25,
                step: 0.005,
                unit: "",
                get: |t, _| t.segmented_flex_stretch,
                set: |t, _, v| t.segmented_flex_stretch = v,
            },
            TuningSliderSpec {
                id: "phy-seg-body-int",
                label: "Body stretch intensity",
                description: "Opposite-edge anchored LiquidStretch scale factor (Floating mode).",
                min: 0.0,
                max: 0.25,
                step: 0.005,
                unit: "",
                get: |t, _| t.segmented_body_stretch_intensity,
                set: |t, _, v| t.segmented_body_stretch_intensity = v,
            },
            TuningSliderSpec {
                id: "phy-seg-body-squash",
                label: "Body stretch squash",
                description: "Cross-axis volume-preserving squash during body stretch (Floating).",
                min: 0.0,
                max: 1.0,
                step: 0.05,
                unit: "",
                get: |t, _| t.segmented_body_stretch_squash,
                set: |t, _, v| t.segmented_body_stretch_squash = v,
            },
            TuningSliderSpec {
                id: "phy-seg-body-drift",
                label: "Body stretch drift",
                description: "Subtle translation drift of the Floating capsule while dragging.",
                min: 0.0,
                max: 0.08,
                step: 0.002,
                unit: "",
                get: |t, _| t.segmented_body_stretch_drift,
                set: |t, _, v| t.segmented_body_stretch_drift = v,
            },
            TuningSliderSpec {
                id: "phy-seg-body-bounce",
                label: "Body stretch bounce",
                description: "Spring bounce when the Floating capsule snaps back on release.",
                min: 0.0,
                max: 0.60,
                step: 0.02,
                unit: "",
                get: |t, _| t.segmented_body_stretch_bounce,
                set: |t, _, v| t.segmented_body_stretch_bounce = v,
            },
            TuningSliderSpec {
                id: "phy-seg-body-curve",
                label: "Body stretch curve",
                description: "Progressive distance exponent (higher = milder near element, stronger further away).",
                min: 1.0,
                max: 3.5,
                step: 0.05,
                unit: "",
                get: |t, _| t.segmented_body_stretch_curve,
                set: |t, _, v| t.segmented_body_stretch_curve = v,
            },
            TuningSliderSpec {
                id: "phy-seg-body-reach",
                label: "Body stretch reach",
                description: "Pointer distance scale (in control lengths) to reach strong stretch.",
                min: 0.4,
                max: 3.0,
                step: 0.05,
                unit: "×",
                get: |t, _| t.segmented_body_stretch_reach,
                set: |t, _, v| t.segmented_body_stretch_reach = v,
            },
            TuningSliderSpec {
                id: "phy-seg-float-scale",
                label: "Floating press scale",
                description: "Whole-control scale-up multiplier while the Floating glass lens blooms.",
                min: 1.0,
                max: 1.15,
                step: 0.005,
                unit: "×",
                get: |t, _| t.segmented_floating_press_scale,
                set: |t, _, v| t.segmented_floating_press_scale = v,
            },
            TuningSliderSpec {
                id: "phy-seg-fallback-scale",
                label: "No-glass press scale delta",
                description: "Signed scale change on press in Integrated no-glass fallback (- shrinks, + grows).",
                min: -0.25,
                max: 0.25,
                step: 0.01,
                unit: "",
                get: |t, _| t.segmented_fallback_press_scale,
                set: |t, _, v| t.segmented_fallback_press_scale = v,
            },
        ],
    },
];

const SWITCH_DIM_GROUPS: &[SpecGroup] = &[SpecGroup {
    id: "grp-sw-dims",
    title: "Switch Track & Thumb Geometry",
    spring: None,
    specs: &[
        TuningSliderSpec {
            id: "dim-sw-track-w",
            label: "Track width",
            description: "Outer pill width of the canonical Solarium switch.",
            min: 36.0,
            max: 96.0,
            step: 1.0,
            unit: "px",
            get: |t, _| t.switch_track_width,
            set: |t, _, v| t.switch_track_width = v,
        },
        TuningSliderSpec {
            id: "dim-sw-track-h",
            label: "Track height",
            description: "Outer pill height; all switch sizes scale uniformly from this ratio.",
            min: 16.0,
            max: 44.0,
            step: 1.0,
            unit: "px",
            get: |t, _| t.switch_track_height,
            set: |t, _, v| t.switch_track_height = v,
        },
        TuningSliderSpec {
            id: "dim-sw-thumb-w",
            label: "Thumb width",
            description: "Resting width of the white capsule knob inside the track.",
            min: 18.0,
            max: 60.0,
            step: 1.0,
            unit: "px",
            get: |t, _| t.switch_thumb_width,
            set: |t, _, v| t.switch_thumb_width = v,
        },
        TuningSliderSpec {
            id: "dim-sw-thumb-h",
            label: "Thumb height",
            description: "Resting height of the knob; padding is (track height - thumb height) / 2.",
            min: 12.0,
            max: 38.0,
            step: 1.0,
            unit: "px",
            get: |t, _| t.switch_thumb_height,
            set: |t, _, v| t.switch_thumb_height = v,
        },
    ],
}];

const SLIDER_DIM_GROUPS: &[SpecGroup] = &[SpecGroup {
    id: "grp-sl-dims",
    title: "Slider Track & Thumb Geometry",
    spring: None,
    specs: &[
        TuningSliderSpec {
            id: "dim-sl-track-w",
            label: "Track width",
            description: "Width of the continuous and discrete demo slider tracks.",
            min: 120.0,
            max: 420.0,
            step: 4.0,
            unit: "px",
            get: |t, _| t.slider_track_width,
            set: |t, _, v| t.slider_track_width = v,
        },
        TuningSliderSpec {
            id: "dim-sl-track-h",
            label: "Track thickness",
            description: "Cross-axis thickness of the rounded track capsule.",
            min: 3.0,
            max: 14.0,
            step: 0.5,
            unit: "px",
            get: |t, _| t.slider_track_height,
            set: |t, _, v| t.slider_track_height = v,
        },
        TuningSliderSpec {
            id: "dim-sl-thumb-w",
            label: "Thumb width",
            description: "Resting major-axis length of the pill thumb.",
            min: 14.0,
            max: 56.0,
            step: 1.0,
            unit: "px",
            get: |t, _| t.slider_thumb_width,
            set: |t, _, v| t.slider_thumb_width = v,
        },
        TuningSliderSpec {
            id: "dim-sl-thumb-h",
            label: "Thumb height",
            description: "Resting cross-axis height of the pill thumb.",
            min: 12.0,
            max: 36.0,
            step: 1.0,
            unit: "px",
            get: |t, _| t.slider_thumb_height,
            set: |t, _, v| t.slider_thumb_height = v,
        },
    ],
}];

const SWITCH_PHYSICS_GROUPS: &[SpecGroup] = &[
    SpecGroup {
        id: "grp-sw-timing",
        title: "Timing & Bloom",
        spring: None,
        specs: &[
            TuningSliderSpec {
                id: "sw-bloom-speed",
                label: "Bloom speed",
                description: "Global time multiplier for switch press lift and deflate curves.",
                min: 0.25,
                max: 2.5,
                step: 0.05,
                unit: "×",
                get: |t, _| t.switch_bloom_speed,
                set: |t, _, v| t.switch_bloom_speed = v,
            },
            TuningSliderSpec {
                id: "sw-travel-speed",
                label: "Travel speed",
                description: "Global time multiplier for thumb sliding and track color fades.",
                min: 0.25,
                max: 2.5,
                step: 0.05,
                unit: "×",
                get: |t, _| t.switch_travel_speed,
                set: |t, _, v| t.switch_travel_speed = v,
            },
            TuningSliderSpec {
                id: "sw-tap-travel",
                label: "Tap travel duration",
                description: "Slide duration when toggling the switch with a single click.",
                min: 0.08,
                max: 0.80,
                step: 0.02,
                unit: "s",
                get: |t, _| t.switch_tap_travel_secs,
                set: |t, _, v| t.switch_tap_travel_secs = v,
            },
            TuningSliderSpec {
                id: "sw-drag-travel",
                label: "Drag settle duration",
                description: "Slide duration when releasing the thumb to snap to ON or OFF.",
                min: 0.08,
                max: 0.80,
                step: 0.02,
                unit: "s",
                get: |t, _| t.switch_drag_travel_secs,
                set: |t, _, v| t.switch_drag_travel_secs = v,
            },
            TuningSliderSpec {
                id: "sw-total-bloom",
                label: "Deflate bloom duration",
                description: "How long the glass lens takes to deflate back to the resting pill.",
                min: 0.12,
                max: 1.0,
                step: 0.02,
                unit: "s",
                get: |t, _| t.switch_total_bloom_secs,
                set: |t, _, v| t.switch_total_bloom_secs = v,
            },
            TuningSliderSpec {
                id: "sw-white-fade",
                label: "White pill fade rate",
                description: "How quickly the opaque white thumb fades out as the glass lens blooms.",
                min: 0.5,
                max: 5.0,
                step: 0.1,
                unit: "×",
                get: |t, _| t.switch_material_fade_rate,
                set: |t, _, v| t.switch_material_fade_rate = v,
            },
        ],
    },
    SpecGroup {
        id: "grp-sw-lens-spring",
        title: "Lens Height Spring",
        spring: Some(SpringTarget::SwitchLensHeight),
        specs: &[
            TuningSliderSpec {
                id: "sw-lens-h-resp",
                label: "Response",
                description: "Natural period of the spring animating the glass dome height.",
                min: 0.05,
                max: 0.80,
                step: 0.01,
                unit: "s",
                get: |t, _| t.switch_lens_height_response,
                set: |t, _, v| t.switch_lens_height_response = v,
            },
            TuningSliderSpec {
                id: "sw-lens-h-bounce",
                label: "Bounce",
                description: "Bounciness of the dome height spring (0 = critically damped, >0 = overshoot).",
                min: -0.5,
                max: 0.90,
                step: 0.02,
                unit: "",
                get: |t, _| t.switch_lens_height_bounce,
                set: |t, _, v| t.switch_lens_height_bounce = v,
            },
            TuningSliderSpec {
                id: "sw-lens-h-min",
                label: "Height floor",
                description: "Minimum dome height multiplier when the spring is at rest.",
                min: 0.05,
                max: 1.0,
                step: 0.05,
                unit: "×",
                get: |t, _| t.switch_lens_height_min,
                set: |t, _, v| t.switch_lens_height_min = v,
            },
        ],
    },
    SpecGroup {
        id: "grp-sw-jelly",
        title: "Jelly Spring",
        spring: Some(SpringTarget::SwitchJelly),
        specs: &[
            TuningSliderSpec {
                id: "sw-jelly",
                label: "Jelly distortion",
                description: "Peak top-and-bottom squash and horizontal stretch during fast motion.",
                min: 0.0,
                max: 1.0,
                step: 0.02,
                unit: "",
                get: |t, _| t.switch_jelly_distortion,
                set: |t, _, v| t.switch_jelly_distortion = v,
            },
            TuningSliderSpec {
                id: "sw-jelly-resp",
                label: "Response",
                description: "Natural period of the velocity spring driving jelly squash/stretch.",
                min: 0.06,
                max: 0.80,
                step: 0.01,
                unit: "s",
                get: |t, _| t.switch_jelly_response,
                set: |t, _, v| t.switch_jelly_response = v,
            },
            TuningSliderSpec {
                id: "sw-jelly-bounce",
                label: "Bounce",
                description: "Bounciness of the jelly spring after sudden velocity changes.",
                min: -0.5,
                max: 0.90,
                step: 0.02,
                unit: "",
                get: |t, _| t.switch_jelly_bounce,
                set: |t, _, v| t.switch_jelly_bounce = v,
            },
            TuningSliderSpec {
                id: "sw-jelly-vel",
                label: "Velocity scale",
                description: "Speed threshold at which jelly distortion approaches its peak.",
                min: 1.0,
                max: 24.0,
                step: 0.5,
                unit: "",
                get: |t, _| t.switch_jelly_velocity_scale,
                set: |t, _, v| t.switch_jelly_velocity_scale = v,
            },
            TuningSliderSpec {
                id: "sw-jelly-main",
                label: "Jelly main axis",
                description: "Signed deformation along the switch travel axis (+ stretches, - squashes).",
                min: -0.60,
                max: 0.60,
                step: 0.01,
                unit: "",
                get: |t, _| t.switch_jelly_main_axis,
                set: |t, _, v| t.switch_jelly_main_axis = v,
            },
            TuningSliderSpec {
                id: "sw-jelly-cross",
                label: "Jelly cross axis",
                description: "Signed deformation perpendicular to the switch travel axis (+ squashes, - stretches).",
                min: -0.60,
                max: 0.60,
                step: 0.01,
                unit: "",
                get: |t, _| t.switch_jelly_cross_axis,
                set: |t, _, v| t.switch_jelly_cross_axis = v,
            },
        ],
    },
    SpecGroup {
        id: "grp-sw-drag",
        title: "Drag, Rubber Band & Fallback",
        spring: None,
        specs: &[
            TuningSliderSpec {
                id: "sw-edge-magnet",
                label: "Edge magnet",
                description: "Magnetic detent at both ends (0 = silky smooth iOS drag, 1 = strong macOS snap).",
                min: 0.0,
                max: 1.0,
                step: 0.05,
                unit: "",
                get: |t, _| t.switch_edge_magnet,
                set: |t, _, v| t.switch_edge_magnet = v,
            },
            TuningSliderSpec {
                id: "sw-drag-resistance",
                label: "Drag detent resistance",
                description: "Tactile resistance when pulling the knob off its resting side before 50%.",
                min: 0.0,
                max: 0.95,
                step: 0.05,
                unit: "",
                get: |t, _| t.switch_drag_resistance,
                set: |t, _, v| t.switch_drag_resistance = v,
            },
            TuningSliderSpec {
                id: "sw-rubber-max",
                label: "Rubber band max",
                description: "Maximum pixel displacement when dragging past the track ends.",
                min: 0.0,
                max: 28.0,
                step: 1.0,
                unit: "px",
                get: |t, _| t.switch_rubber_band_max,
                set: |t, _, v| t.switch_rubber_band_max = v,
            },
            TuningSliderSpec {
                id: "sw-rubber-res",
                label: "Rubber band resistance",
                description: "Stiffness curve of the edge rubber-band pull.",
                min: 0.1,
                max: 1.2,
                step: 0.05,
                unit: "",
                get: |t, _| t.switch_rubber_band_resistance,
                set: |t, _, v| t.switch_rubber_band_resistance = v,
            },
            TuningSliderSpec {
                id: "sw-overshoot-settle",
                label: "Overshoot settle",
                description: "Time for edge overdrag offset to relax back to 0 on release.",
                min: 0.06,
                max: 0.80,
                step: 0.02,
                unit: "s",
                get: |t, _| t.switch_overshoot_settle_secs,
                set: |t, _, v| t.switch_overshoot_settle_secs = v,
            },
            TuningSliderSpec {
                id: "sw-flex-stretch",
                label: "Overdrag flex stretch",
                description: "Extra horizontal elongation of the lens when pulled into the edge stop.",
                min: 0.0,
                max: 0.15,
                step: 0.005,
                unit: "",
                get: |t, _| t.switch_flex_stretch,
                set: |t, _, v| t.switch_flex_stretch = v,
            },
            TuningSliderSpec {
                id: "sw-fallback-scale",
                label: "No-glass press scale",
                description: "Thumb scale factor on press when glass lens is unavailable (macOS < 26).",
                min: 0.78,
                max: 1.0,
                step: 0.01,
                unit: "×",
                get: |t, _| t.fallback_press_scale,
                set: |t, _, v| t.fallback_press_scale = v,
            },
        ],
    },
];

const SLIDER_PHYSICS_GROUPS: &[SpecGroup] = &[
    SpecGroup {
        id: "grp-sl-timing",
        title: "Timing & Expansion",
        spring: None,
        specs: &[
            TuningSliderSpec {
                id: "sl-bloom-speed",
                label: "Bloom speed",
                description: "Global time multiplier for slider thumb scale and glass bloom.",
                min: 0.25,
                max: 2.5,
                step: 0.05,
                unit: "×",
                get: |t, _| t.slider_bloom_speed,
                set: |t, _, v| t.slider_bloom_speed = v,
            },
            TuningSliderSpec {
                id: "sl-expansion",
                label: "Thumb expansion",
                description: "Scale factor of the lifted glass thumb while dragging.",
                min: 1.1,
                max: 2.0,
                step: 0.05,
                unit: "×",
                get: |t, _| t.slider_expansion,
                set: |t, _, v| t.slider_expansion = v,
            },
            TuningSliderSpec {
                id: "sl-scale-secs",
                label: "Scale duration",
                description: "Duration of the thumb size expand/shrink animation.",
                min: 0.04,
                max: 0.60,
                step: 0.01,
                unit: "s",
                get: |t, _| t.slider_scale_secs,
                set: |t, _, v| t.slider_scale_secs = v,
            },
            TuningSliderSpec {
                id: "sl-thickness-secs",
                label: "Thickness duration",
                description: "Duration of the glass lens opacity/thickness fade-in and fade-out.",
                min: 0.04,
                max: 0.80,
                step: 0.02,
                unit: "s",
                get: |t, _| t.slider_thickness_secs,
                set: |t, _, v| t.slider_thickness_secs = v,
            },
            TuningSliderSpec {
                id: "sl-white-fade",
                label: "White pill fade rate",
                description: "How fast the opaque white thumb fades out as the glass lens appears.",
                min: 0.5,
                max: 5.0,
                step: 0.1,
                unit: "×",
                get: |t, _| t.slider_material_fade_rate,
                set: |t, _, v| t.slider_material_fade_rate = v,
            },
        ],
    },
    SpecGroup {
        id: "grp-sl-jelly",
        title: "Jelly Spring",
        spring: Some(SpringTarget::SliderJelly),
        specs: &[
            TuningSliderSpec {
                id: "sl-jelly",
                label: "Jelly distortion",
                description: "Overall amplitude of the iOS 27 drag oscillator (native: 1.0).",
                min: 0.0,
                max: 2.0,
                step: 0.05,
                unit: "",
                get: |t, _| t.slider_jelly_distortion,
                set: |t, _, v| t.slider_jelly_distortion = v,
            },
            TuningSliderSpec {
                id: "sl-jelly-resp",
                label: "Response",
                description: "Unused by drag oscillator (kept for spring preview).",
                min: 0.06,
                max: 0.80,
                step: 0.01,
                unit: "s",
                get: |t, _| t.slider_jelly_response,
                set: |t, _, v| t.slider_jelly_response = v,
            },
            TuningSliderSpec {
                id: "sl-jelly-bounce",
                label: "Bounce",
                description: "Unused by drag oscillator (kept for spring preview).",
                min: -0.5,
                max: 0.90,
                step: 0.02,
                unit: "",
                get: |t, _| t.slider_jelly_bounce,
                set: |t, _, v| t.slider_jelly_bounce = v,
            },
            TuningSliderSpec {
                id: "sl-jelly-vel",
                label: "Drag high-pass tau",
                description: "High-pass time constant for the drag oscillator (iOS 27 native: 0.14s).",
                min: 0.03,
                max: 0.50,
                step: 0.01,
                unit: "s",
                get: |t, _| t.slider_jelly_velocity_scale,
                set: |t, _, v| t.slider_jelly_velocity_scale = v,
            },
            TuningSliderSpec {
                id: "sl-jelly-main",
                label: "Max drag stretch",
                description: "Soft-limited stretch along travel on acceleration (iOS 27 native: 0.12).",
                min: 0.0,
                max: 0.40,
                step: 0.01,
                unit: "",
                get: |t, _| t.slider_jelly_main_axis,
                set: |t, _, v| t.slider_jelly_main_axis = v,
            },
            TuningSliderSpec {
                id: "sl-jelly-cross",
                label: "Drag thinning",
                description: "Cross-axis thinning per unit of drag stretch (iOS 27 native: 0.65).",
                min: 0.0,
                max: 1.50,
                step: 0.05,
                unit: "",
                get: |t, _| t.slider_jelly_cross_axis,
                set: |t, _, v| t.slider_jelly_cross_axis = v,
            },
        ],
    },
    SpecGroup {
        id: "grp-sl-overshoot",
        title: "Edge Rubber Band & Overshoot Spring",
        spring: Some(SpringTarget::SliderOvershoot),
        specs: &[
            TuningSliderSpec {
                id: "sl-rubber-max",
                label: "Edge rubber band max",
                description: "Maximum virtual overdrag distance past 0% or 100%.",
                min: 0.0,
                max: 32.0,
                step: 1.0,
                unit: "px",
                get: |t, _| t.slider_rubber_band_max,
                set: |t, _, v| t.slider_rubber_band_max = v,
            },
            TuningSliderSpec {
                id: "sl-rubber-res",
                label: "Edge resistance",
                description: "Damping curve of the rubber-band pull past the track ends.",
                min: 0.1,
                max: 1.2,
                step: 0.05,
                unit: "",
                get: |t, _| t.slider_rubber_band_resistance,
                set: |t, _, v| t.slider_rubber_band_resistance = v,
            },
            TuningSliderSpec {
                id: "sl-overshoot-settle",
                label: "Response",
                description: "Natural period of the spring snapping the overdragged slider back.",
                min: 0.06,
                max: 0.80,
                step: 0.02,
                unit: "s",
                get: |t, _| t.slider_overshoot_settle_secs,
                set: |t, _, v| t.slider_overshoot_settle_secs = v,
            },
            TuningSliderSpec {
                id: "sl-overshoot-bounce",
                label: "Bounce",
                description: "Bounciness when releasing an overdragged slider from an edge.",
                min: -0.5,
                max: 0.90,
                step: 0.02,
                unit: "",
                get: |t, _| t.slider_overshoot_bounce,
                set: |t, _, v| t.slider_overshoot_bounce = v,
            },
        ],
    },
    SpecGroup {
        id: "grp-sl-body",
        title: "Body Stretch & Fallback",
        spring: None,
        specs: &[
            TuningSliderSpec {
                id: "sl-body-intensity",
                label: "Body stretch intensity",
                description: "How much the whole slider body elongates when pulled past an end.",
                min: 0.0,
                max: 0.15,
                step: 0.005,
                unit: "",
                get: |t, _| t.slider_body_stretch_intensity,
                set: |t, _, v| t.slider_body_stretch_intensity = v,
            },
            TuningSliderSpec {
                id: "sl-body-squash",
                label: "Body stretch squash",
                description: "Cross-axis thinning applied to track and thumb as the body stretches.",
                min: 0.0,
                max: 0.6,
                step: 0.02,
                unit: "",
                get: |t, _| t.slider_body_stretch_squash,
                set: |t, _, v| t.slider_body_stretch_squash = v,
            },
            TuningSliderSpec {
                id: "sl-body-drift",
                label: "Body stretch drift",
                description: "Subtle translation drift of the whole slider and side icons on overdrag.",
                min: 0.0,
                max: 0.05,
                step: 0.002,
                unit: "",
                get: |t, _| t.slider_body_stretch_drift,
                set: |t, _, v| t.slider_body_stretch_drift = v,
            },
            TuningSliderSpec {
                id: "sl-fallback-scale",
                label: "No-glass press scale",
                description: "Thumb scale factor on press when glass lens is unavailable (macOS < 26).",
                min: 0.78,
                max: 1.0,
                step: 0.01,
                unit: "×",
                get: |t, _| t.fallback_press_scale,
                set: |t, _, v| t.fallback_press_scale = v,
            },
        ],
    },
];

fn count_specs(groups: &[SpecGroup]) -> usize {
    groups.iter().map(|g| g.specs.len()).sum()
}

fn format_spec_value(value: f32, step: f32, unit: &str) -> String {
    if step >= 1.0 {
        format!("{:.0}{unit}", value)
    } else if step >= 0.1 {
        format!("{:.1}{unit}", value)
    } else if step >= 0.01 {
        format!("{:.2}{unit}", value)
    } else {
        format!("{:.3}{unit}", value)
    }
}

fn format_editable_number(value: f32, step: f32) -> String {
    if step >= 1.0 {
        format!("{:.0}", value)
    } else if step >= 0.1 {
        format!("{:.1}", value)
    } else if step >= 0.01 {
        format!("{:.2}", value)
    } else {
        format!("{:.3}", value)
    }
}

fn slider_edge_icon(symbol: &'static str, dark: bool) -> impl IntoElement {
    let color = if dark {
        gpui::hsla(0., 0., 0.72, 0.85)
    } else {
        gpui::hsla(0., 0., 0.35, 0.85)
    };
    div()
        .w(px(14.))
        .h(px(14.))
        .flex()
        .items_center()
        .justify_center()
        .text_xs()
        .text_color(color)
        .child(symbol)
}

const ACCENT_PRESETS: &[(&str, &str, u32)] = &[
    ("blue", "Blue", 0x0a84ff),
    ("indigo", "Indigo", 0x5e5ce6),
    ("purple", "Purple", 0xbf5af2),
    ("pink", "Pink", 0xff375f),
    ("red", "Red", 0xff453a),
    ("orange", "Orange", 0xff9f0a),
    ("yellow", "Yellow", 0xffd60a),
    ("green", "Green", 0x30d158),
    ("teal", "Teal", 0x40c8e0),
    ("graphite", "Graphite", 0x8e8e93),
];

struct WorkbenchStage {
    dark: bool,
    hold_lifted: bool,
    hold_rubber_band: bool,
    striped_backdrop: bool,
    seg_fit_content: bool,
    switch_on: bool,
    slider_value: f32,
    discrete_value: f32,
    vertical_value: f32,
    seg_tab_bar_mode: bool,
    seg_short_idx: usize,
    seg_long_idx: usize,
    seg_vertical_idx: usize,
    accent: Hsla,
    compact_slider_track: SliderTrack,
    continuous_track: SliderTrack,
    discrete_track: SliderTrack,
    vertical_track: SliderTrack,
    element_tab: ElementTab,
    tuning: GlassControlsTuning,
}

impl WorkbenchStage {
    fn accent_color(&self) -> Hsla {
        self.accent
    }

    fn toggle_button(
        id: impl Into<SharedString>,
        label: &'static str,
        active: bool,
        dark: bool,
        accent: Hsla,
        on_click: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        toggle_button_el(id, label, active, dark, accent, on_click, cx)
    }
}

impl Render for WorkbenchStage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = if self.dark {
            Theme::dark()
        } else {
            Theme::light()
        };
        div()
            .id("wb-stage-scroll")
            .size_full()
            .overflow_y_scroll()
            .child(match self.element_tab {
                ElementTab::Switch => self.render_switch_stage(&theme, cx).into_any_element(),
                ElementTab::Slider => self.render_slider_stage(cx).into_any_element(),
                ElementTab::Segmented => self.render_segmented_stage(cx).into_any_element(),
            })
    }
}

struct WorkbenchInspector {
    workbench: Entity<SolariumControlsWorkbench>,
}

impl Render for WorkbenchInspector {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dark = self.workbench.read(cx).dark;
        let theme = if dark { Theme::dark() } else { Theme::light() };
        self.workbench
            .update(cx, |wb, cx| wb.render_inspector(&theme, cx))
    }
}

pub struct SolariumControlsWorkbench {
    dark: bool,
    hold_lifted: bool,
    hold_rubber_band: bool,
    striped_backdrop: bool,
    squircle_corners: bool,
    copied_feedback: bool,
    accent_hue: f32,
    accent_sat: f32,
    accent_light: f32,
    custom_color_open: bool,
    color_h_track: SliderTrack,
    color_s_track: SliderTrack,
    color_l_track: SliderTrack,
    tuning_tracks: Vec<SliderTrack>,
    element_tab: ElementTab,
    sub_tab: InspectorSubTab,
    inspector_scroll: ScrollHandle,
    tuning: GlassControlsTuning,
    editing_spec_id: Option<&'static str>,
    edit_input: Entity<TextInputState>,
    stage: Entity<WorkbenchStage>,
    inspector_view: Entity<WorkbenchInspector>,
    _subscriptions: Vec<Subscription>,
}

impl SolariumControlsWorkbench {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let tuning = glass_lens::tuning(cx);
        cx.set_global(tuning);
        let squircle_corners = true;
        crate::experimental::sync_redesign_defaults(squircle_corners);
        let max_specs = count_specs(OPTICS_GROUPS)
            .max(count_specs(SEGMENTED_OPTICS_GROUPS))
            .max(count_specs(SWITCH_DIM_GROUPS))
            .max(count_specs(SLIDER_DIM_GROUPS))
            .max(count_specs(SEGMENTED_DIM_GROUPS))
            .max(count_specs(SWITCH_PHYSICS_GROUPS))
            .max(count_specs(SLIDER_PHYSICS_GROUPS))
            .max(count_specs(SEGMENTED_PHYSICS_GROUPS));

        let edit_input = cx.new(|cx| TextInputState::single_line(window, cx));
        let edit_sub =
            cx.subscribe(
                &edit_input,
                |this, input, event: &TextInputEvent, cx| match event {
                    TextInputEvent::Confirmed | TextInputEvent::Blurred => {
                        let raw = input.read(cx).text().trim().to_string();
                        this.commit_edit(&raw, cx);
                    }
                    TextInputEvent::Cancelled => {
                        this.editing_spec_id = None;
                        this.notify_all(cx);
                    }
                    TextInputEvent::Changed => {}
                },
            );
        let nav_sub =
            ui::keyboard_nav::install(window, cx, |this, _| this.editing_spec_id.is_some());

        let default_accent: Hsla = rgb(0x0a84ff).into();
        let wb_entity = cx.entity();
        let stage = cx.new(|_| WorkbenchStage {
            dark: true,
            hold_lifted: false,
            hold_rubber_band: false,
            striped_backdrop: true,
            seg_fit_content: false,
            switch_on: true,
            slider_value: 0.55,
            discrete_value: 0.6,
            vertical_value: 0.65,
            seg_tab_bar_mode: false,
            seg_short_idx: 0,
            seg_long_idx: 1,
            seg_vertical_idx: 0,
            accent: default_accent,
            compact_slider_track: Rc::new(Cell::new(None)),
            continuous_track: Rc::new(Cell::new(None)),
            discrete_track: Rc::new(Cell::new(None)),
            vertical_track: Rc::new(Cell::new(None)),
            element_tab: ElementTab::Switch,
            tuning,
        });
        let inspector_view = cx.new(|_| WorkbenchInspector {
            workbench: wb_entity,
        });

        Self {
            dark: true,
            hold_lifted: false,
            hold_rubber_band: false,
            striped_backdrop: true,
            squircle_corners,
            copied_feedback: false,
            accent_hue: default_accent.h,
            accent_sat: default_accent.s,
            accent_light: default_accent.l,
            custom_color_open: false,
            color_h_track: Rc::new(Cell::new(None)),
            color_s_track: Rc::new(Cell::new(None)),
            color_l_track: Rc::new(Cell::new(None)),
            tuning_tracks: (0..max_specs).map(|_| Rc::new(Cell::new(None))).collect(),
            element_tab: ElementTab::Switch,
            sub_tab: InspectorSubTab::Physics,
            inspector_scroll: ScrollHandle::new(),
            tuning,
            editing_spec_id: None,
            edit_input,
            stage,
            inspector_view,
            _subscriptions: vec![edit_sub, nav_sub],
        }
    }

    fn accent_color(&self) -> Hsla {
        gpui::hsla(self.accent_hue, self.accent_sat, self.accent_light, 1.0)
    }

    fn accent_hex(&self) -> String {
        let rgba = gpui::Rgba::from(self.accent_color());
        format!(
            "#{:02X}{:02X}{:02X}",
            (rgba.r.clamp(0.0, 1.0) * 255.0).round() as u8,
            (rgba.g.clamp(0.0, 1.0) * 255.0).round() as u8,
            (rgba.b.clamp(0.0, 1.0) * 255.0).round() as u8,
        )
    }

    fn active_groups(&self) -> &'static [SpecGroup] {
        match (self.element_tab, self.sub_tab) {
            (ElementTab::Switch, InspectorSubTab::Optics) => SWITCH_OPTICS_GROUPS,
            (ElementTab::Slider, InspectorSubTab::Optics) => SLIDER_OPTICS_GROUPS,
            (ElementTab::Segmented, InspectorSubTab::Optics) => SEGMENTED_OPTICS_GROUPS,
            (ElementTab::Switch, InspectorSubTab::Dimensions) => SWITCH_DIM_GROUPS,
            (ElementTab::Slider, InspectorSubTab::Dimensions) => SLIDER_DIM_GROUPS,
            (ElementTab::Segmented, InspectorSubTab::Dimensions) => SEGMENTED_DIM_GROUPS,
            (ElementTab::Switch, InspectorSubTab::Physics) => SWITCH_PHYSICS_GROUPS,
            (ElementTab::Slider, InspectorSubTab::Physics) => SLIDER_PHYSICS_GROUPS,
            (ElementTab::Segmented, InspectorSubTab::Physics) => SEGMENTED_PHYSICS_GROUPS,
        }
    }

    fn begin_edit(
        &mut self,
        spec: &'static TuningSliderSpec,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let current = (spec.get)(&self.tuning, self.element_tab);
        let text = format_editable_number(current, spec.step);
        self.editing_spec_id = Some(spec.id);
        let focus = self.edit_input.update(cx, |input, cx| {
            input.set_text(text, cx);
            input.select_all_text(cx);
            input.focus_handle()
        });
        window.focus(&focus, cx);
        self.notify_all(cx);
    }

    fn commit_edit(&mut self, raw: &str, cx: &mut Context<Self>) {
        let Some(spec_id) = self.editing_spec_id.take() else {
            return;
        };
        let cleaned = raw
            .trim()
            .trim_end_matches("px")
            .trim_end_matches('×')
            .trim_end_matches('x')
            .trim_end_matches('s')
            .trim();
        if let Ok(parsed) = cleaned.parse::<f32>()
            && parsed.is_finite()
        {
            let all_group_sets: [&[SpecGroup]; 5] = [
                OPTICS_GROUPS,
                SWITCH_DIM_GROUPS,
                SLIDER_DIM_GROUPS,
                SWITCH_PHYSICS_GROUPS,
                SLIDER_PHYSICS_GROUPS,
            ];
            for groups in all_group_sets {
                for group in groups {
                    if let Some(spec) = group.specs.iter().find(|s| s.id == spec_id) {
                        let clamped = parsed.clamp(spec.min, spec.max);
                        (spec.set)(&mut self.tuning, self.element_tab, clamped);
                        self.sync_tuning(cx);
                        return;
                    }
                }
            }
        }
        self.notify_all(cx);
    }

    fn notify_all(&mut self, cx: &mut Context<Self>) {
        let dark = self.dark;
        let hold_lifted = self.hold_lifted;
        let hold_rubber_band = self.hold_rubber_band;
        let striped_backdrop = self.striped_backdrop;
        let element_tab = self.element_tab;
        let accent = self.accent_color();
        let tuning = self.tuning;
        self.stage.update(cx, |stage, cx| {
            stage.dark = dark;
            stage.hold_lifted = hold_lifted;
            stage.hold_rubber_band = hold_rubber_band;
            stage.striped_backdrop = striped_backdrop;
            stage.element_tab = element_tab;
            stage.accent = accent;
            stage.tuning = tuning;
            cx.notify();
        });
        self.inspector_view.update(cx, |_, cx| cx.notify());
        cx.notify();
    }

    fn sync_tuning(&mut self, cx: &mut Context<Self>) {
        self.copied_feedback = false;
        cx.set_global(self.tuning);
        self.notify_all(cx);
    }

    fn toggle_button(
        id: impl Into<SharedString>,
        label: &'static str,
        active: bool,
        dark: bool,
        accent: Hsla,
        on_click: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        toggle_button_el(id, label, active, dark, accent, on_click, cx)
    }

    fn pill_button(
        id: impl Into<SharedString>,
        label: &'static str,
        active: bool,
        dark: bool,
        on_click: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let bg = if active {
            Hsla::from(rgb(0x0a84ff))
        } else if dark {
            gpui::hsla(0., 0., 1., 0.09)
        } else {
            gpui::hsla(0., 0., 0., 0.07)
        };
        let fg = if active {
            gpui::white()
        } else if dark {
            gpui::hsla(0., 0., 0.92, 1.0)
        } else {
            gpui::hsla(0., 0., 0.14, 1.0)
        };
        div()
            .id(id.into())
            .px(px(9.))
            .py(px(4.))
            .rounded(px(7.))
            .bg(bg)
            .text_color(fg)
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .cursor_pointer()
            .flex_shrink_0()
            .child(label)
            .on_click(cx.listener(move |this, _, window, cx| on_click(this, window, cx)))
    }
}

fn toggle_button_el<V: 'static>(
    id: impl Into<SharedString>,
    label: &'static str,
    active: bool,
    dark: bool,
    accent: Hsla,
    on_click: impl Fn(&mut V, &mut Window, &mut Context<V>) + 'static,
    cx: &mut Context<V>,
) -> gpui::Stateful<gpui::Div> {
    let bg = if active {
        gpui::hsla(accent.h, accent.s, accent.l, if dark { 0.18 } else { 0.12 })
    } else if dark {
        gpui::hsla(0., 0., 1., 0.05)
    } else {
        gpui::hsla(0., 0., 0., 0.04)
    };
    let border = if active {
        gpui::hsla(accent.h, accent.s, accent.l, 0.55)
    } else if dark {
        gpui::hsla(0., 0., 1., 0.12)
    } else {
        gpui::hsla(0., 0., 0., 0.12)
    };
    let fg = if active {
        if dark {
            gpui::white()
        } else {
            gpui::hsla(0., 0., 0.10, 1.0)
        }
    } else if dark {
        gpui::hsla(0., 0., 0.72, 1.0)
    } else {
        gpui::hsla(0., 0., 0.36, 1.0)
    };
    let dot_bg = if active {
        accent
    } else if dark {
        gpui::hsla(0., 0., 1., 0.24)
    } else {
        gpui::hsla(0., 0., 0., 0.22)
    };
    div()
        .id(id.into())
        .px(px(8.))
        .py(px(4.))
        .rounded(px(999.))
        .border_1()
        .border_color(border)
        .bg(bg)
        .text_color(fg)
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .flex_shrink_0()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(6.))
        .child(div().w(px(7.)).h(px(7.)).rounded_full().bg(dot_bg))
        .child(label)
        .on_click(cx.listener(move |this, _, window, cx| on_click(this, window, cx)))
}

impl WorkbenchStage {
    fn render_backdrop_stripes(&self) -> impl IntoElement {
        let colors = if self.dark {
            [0x1d2536, 0x263248, 0x1b2b34, 0x2d233a, 0x222938, 0x1c303a]
        } else {
            [0xdde7f7, 0xf2e4f8, 0xdcf2ec, 0xf9ecd8, 0xe2e8f4, 0xf4e0e6]
        };
        div()
            .absolute()
            .inset_0()
            .flex()
            .flex_row()
            .overflow_hidden()
            .rounded(px(12.))
            .children((0..18).map(|i| div().flex_1().h_full().bg(rgb(colors[i % colors.len()]))))
    }

    fn render_switch_stage(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let card_bg = if self.dark {
            gpui::hsla(0., 0., 1., 0.05)
        } else {
            gpui::hsla(0., 0., 0., 0.04)
        };
        let card_border = if self.dark {
            gpui::hsla(0., 0., 1., 0.10)
        } else {
            gpui::hsla(0., 0., 0., 0.10)
        };
        let muted = if self.dark {
            gpui::hsla(0., 0., 0.68, 1.0)
        } else {
            gpui::hsla(0., 0., 0.40, 1.0)
        };
        let accent = self.accent_color();
        let track_inactive = if self.dark {
            gpui::hsla(0., 0., 1., 0.20)
        } else {
            gpui::hsla(0., 0., 0., 0.14)
        };
        let switch_on = self.switch_on;

        div()
            .relative()
            .rounded(px(12.))
            .border_1()
            .border_color(card_border)
            .bg(card_bg)
            .p(px(20.))
            .when(self.striped_backdrop, |this| {
                this.child(self.render_backdrop_stripes())
            })
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .gap(px(22.))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("Switch A/B — Drag, Tap, or Tab + Space / ← →"),
                            )
                            .child(div().text_xs().text_color(muted).child(if switch_on {
                                "ON"
                            } else {
                                "OFF"
                            })),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_center()
                            .gap(px(36.))
                            .py(px(12.))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .items_center()
                                    .gap(px(8.))
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(muted)
                                            .child("GPUI Solarium (1×)"),
                                    )
                                    .child(
                                        ui::Toggle::plain(theme, "wb-solarium-switch", switch_on)
                                            .solarium(true)
                                            .size(ToggleSize::Solarium)
                                            .custom_dimensions(
                                                self.tuning.switch_track_width,
                                                self.tuning.switch_track_height,
                                                self.tuning.switch_thumb_width,
                                                self.tuning.switch_thumb_height,
                                            )
                                            .dark(self.dark)
                                            .on_fill(accent)
                                            .off_fill(track_inactive)
                                            .keep_active(self.hold_lifted)
                                            .hold_rubber_band(self.hold_rubber_band)
                                            .on_change(cx.listener(|this, next, _, cx| {
                                                this.switch_on = *next;
                                                cx.notify();
                                            })),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .items_center()
                                    .gap(px(8.))
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(muted)
                                            .child("GPUI Solarium (1.5×)"),
                                    )
                                    .child(
                                        ui::Toggle::plain(
                                            theme,
                                            "wb-solarium-switch-zoom",
                                            switch_on,
                                        )
                                        .solarium(true)
                                        .size(ToggleSize::Solarium)
                                        .custom_dimensions(
                                            self.tuning.switch_track_width,
                                            self.tuning.switch_track_height,
                                            self.tuning.switch_thumb_width,
                                            self.tuning.switch_thumb_height,
                                        )
                                        .zoom(1.5)
                                        .dark(self.dark)
                                        .on_fill(accent)
                                        .off_fill(track_inactive)
                                        .keep_active(self.hold_lifted)
                                        .hold_rubber_band(self.hold_rubber_band)
                                        .on_change(
                                            cx.listener(|this, next, _, cx| {
                                                this.switch_on = *next;
                                                cx.notify();
                                            }),
                                        ),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .items_center()
                                    .gap(px(8.))
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(muted)
                                            .child("Native AppKit NSSwitch"),
                                    )
                                    .child({
                                        #[cfg(target_os = "macos")]
                                        {
                                            cap_native_host::native_switch(
                                                "workbench-native-switch",
                                                self.switch_on,
                                            )
                                            .control_size(cap_native_host::ControlSize::Large)
                                            .tint_color(accent)
                                            .on_change(cx.listener(|this, next, _, cx| {
                                                this.switch_on = *next;
                                                cx.notify();
                                            }))
                                            .into_any_element()
                                        }
                                        #[cfg(not(target_os = "macos"))]
                                        {
                                            div()
                                                .text_xs()
                                                .text_color(muted)
                                                .child("(macOS only)")
                                                .into_any_element()
                                        }
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_center()
                            .gap(px(28.))
                            .pt(px(16.))
                            .border_t_1()
                            .border_color(card_border)
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .items_center()
                                    .gap(px(6.))
                                    .child(div().text_xs().text_color(muted).child("Mini"))
                                    .child(
                                        ui::Toggle::settings(theme, "wb-cap-mini", switch_on)
                                            .solarium(true)
                                            .dark(self.dark)
                                            .on_fill(accent)
                                            .off_fill(track_inactive)
                                            .keep_active(self.hold_lifted)
                                            .hold_rubber_band(self.hold_rubber_band)
                                            .on_change(cx.listener(|this, next, _, cx| {
                                                this.switch_on = *next;
                                                cx.notify();
                                            })),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .items_center()
                                    .gap(px(6.))
                                    .child(div().text_xs().text_color(muted).child("Sm"))
                                    .child(
                                        ui::Toggle::plain(theme, "wb-cap-sm", switch_on)
                                            .solarium(true)
                                            .size(ToggleSize::Sm)
                                            .dark(self.dark)
                                            .on_fill(accent)
                                            .off_fill(track_inactive)
                                            .keep_active(self.hold_lifted)
                                            .hold_rubber_band(self.hold_rubber_band)
                                            .on_change(cx.listener(|this, next, _, cx| {
                                                this.switch_on = *next;
                                                cx.notify();
                                            })),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .items_center()
                                    .gap(px(6.))
                                    .child(div().text_xs().text_color(muted).child("Md"))
                                    .child(
                                        ui::Toggle::plain(theme, "wb-cap-md", switch_on)
                                            .solarium(true)
                                            .size(ToggleSize::Md)
                                            .dark(self.dark)
                                            .on_fill(accent)
                                            .off_fill(track_inactive)
                                            .keep_active(self.hold_lifted)
                                            .hold_rubber_band(self.hold_rubber_band)
                                            .on_change(cx.listener(|this, next, _, cx| {
                                                this.switch_on = *next;
                                                cx.notify();
                                            })),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .items_center()
                                    .gap(px(6.))
                                    .child(div().text_xs().text_color(muted).child("Lg"))
                                    .child(
                                        ui::Toggle::plain(theme, "wb-cap-lg", switch_on)
                                            .solarium(true)
                                            .size(ToggleSize::Lg)
                                            .dark(self.dark)
                                            .on_fill(accent)
                                            .off_fill(track_inactive)
                                            .keep_active(self.hold_lifted)
                                            .hold_rubber_band(self.hold_rubber_band)
                                            .on_change(cx.listener(|this, next, _, cx| {
                                                this.switch_on = *next;
                                                cx.notify();
                                            })),
                                    ),
                            ),
                    ),
            )
    }

    fn render_slider_stage(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let card_bg = if self.dark {
            gpui::hsla(0., 0., 1., 0.05)
        } else {
            gpui::hsla(0., 0., 0., 0.04)
        };
        let card_border = if self.dark {
            gpui::hsla(0., 0., 1., 0.10)
        } else {
            gpui::hsla(0., 0., 0., 0.10)
        };
        let muted = if self.dark {
            gpui::hsla(0., 0., 0.68, 1.0)
        } else {
            gpui::hsla(0., 0., 0.40, 1.0)
        };
        let slider_accent = self.accent_color();
        let track_inactive = if self.dark {
            gpui::hsla(0., 0., 1., 0.20)
        } else {
            gpui::hsla(0., 0., 0., 0.14)
        };
        let slider_value = self.slider_value;
        let discrete_value = self.discrete_value;
        let vertical_value = self.vertical_value;

        div()
            .relative()
            .rounded(px(12.))
            .border_1()
            .border_color(card_border)
            .bg(card_bg)
            .p(px(20.))
            .when(self.striped_backdrop, |this| {
                this.child(self.render_backdrop_stripes())
            })
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .gap(px(18.))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("Slider A/B — Drag Past Ends or Tab + Arrows"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(muted)
                                    .child(format!("{:.0}%", slider_value * 100.0)),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(6.))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(muted)
                                    .child("GPUI Solarium Continuous"),
                            )
                            .child(
                                ui::Slider::new(
                                    "wb-solarium-slider",
                                    slider_value,
                                    self.continuous_track.clone(),
                                )
                                .solarium(true)
                                .row_width(px(self.tuning.slider_track_width))
                                .row_height(px(self.tuning.slider_thumb_height + 16.0))
                                .track(px(self.tuning.slider_track_height), track_inactive)
                                .fill(slider_accent)
                                .pill_thumb(
                                    px(self.tuning.slider_thumb_width),
                                    px(self.tuning.slider_thumb_height),
                                    gpui::white(),
                                    None,
                                )
                                .thumb_shadow()
                                .dark(self.dark)
                                .hold_lifted(self.hold_lifted)
                                .hold_rubber_band(self.hold_rubber_band)
                                .keyboard_step(0.05)
                                .on_change(cx.listener(
                                    |this, frac: &f32, _, cx| {
                                        this.slider_value = *frac;
                                        cx.notify();
                                    },
                                )),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(6.))
                            .child(div().text_xs().text_color(muted).child(format!(
                                "GPUI Solarium Stepper (5 steps + drifting icons: {:.0}%)",
                                discrete_value * 100.0
                            )))
                            .child(
                                ui::Slider::new(
                                    "wb-solarium-discrete",
                                    discrete_value,
                                    self.discrete_track.clone(),
                                )
                                .solarium(true)
                                .row_width(px(self.tuning.slider_track_width))
                                .row_height(px(self.tuning.slider_thumb_height + 18.0))
                                .track(px(self.tuning.slider_track_height), track_inactive)
                                .fill(slider_accent)
                                .pill_thumb(
                                    px(self.tuning.slider_thumb_width),
                                    px(self.tuning.slider_thumb_height),
                                    gpui::white(),
                                    None,
                                )
                                .ticks(5)
                                .leading_icon(slider_edge_icon("△", self.dark))
                                .trailing_icon(slider_edge_icon("■", self.dark))
                                .thumb_shadow()
                                .dark(self.dark)
                                .hold_lifted(self.hold_lifted)
                                .hold_rubber_band(self.hold_rubber_band)
                                .keyboard_step(0.2)
                                .on_change(cx.listener(
                                    |this, frac: &f32, _, cx| {
                                        let snapped = (*frac * 5.0).round() / 5.0;
                                        if (snapped - this.discrete_value).abs() > 1e-4 {
                                            this.discrete_value = snapped;
                                            cx.notify();
                                        }
                                    },
                                )),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_center()
                            .gap(px(36.))
                            .pt(px(14.))
                            .border_t_1()
                            .border_color(card_border)
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(16.))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(4.))
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(muted)
                                                    .child("Compact (Cap Settings size)"),
                                            )
                                            .child(
                                                ui::Slider::new(
                                                    "wb-solarium-compact",
                                                    slider_value,
                                                    self.compact_slider_track.clone(),
                                                )
                                                .solarium(true)
                                                .row_width(px(180.))
                                                .row_height(px(24.))
                                                .track(px(4.), track_inactive)
                                                .fill(slider_accent)
                                                .pill_thumb(px(20.), px(14.), gpui::white(), None)
                                                .thumb_shadow()
                                                .dark(self.dark)
                                                .hold_lifted(self.hold_lifted)
                                                .hold_rubber_band(self.hold_rubber_band)
                                                .zoom(0.75)
                                                .on_change(cx.listener(
                                                    |this, frac: &f32, _, cx| {
                                                        this.slider_value = *frac;
                                                        cx.notify();
                                                    },
                                                )),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(4.))
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(muted)
                                                    .child("Native AppKit NSSlider (baseline)"),
                                            )
                                            .child({
                                                #[cfg(target_os = "macos")]
                                                {
                                                    cap_native_host::native_slider(
                                                        "workbench-native-slider",
                                                        f64::from(slider_value),
                                                    )
                                                    .range(0.0, 1.0)
                                                    .control_size(
                                                        cap_native_host::ControlSize::Regular,
                                                    )
                                                    .tint_color(slider_accent)
                                                    .on_change(cx.listener(|this, value, _, cx| {
                                                        this.slider_value = *value as f32;
                                                        cx.notify();
                                                    }))
                                                    .into_any_element()
                                                }
                                                #[cfg(not(target_os = "macos"))]
                                                {
                                                    div()
                                                        .text_xs()
                                                        .text_color(muted)
                                                        .child("(macOS only)")
                                                        .into_any_element()
                                                }
                                            }),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .items_center()
                                    .gap(px(8.))
                                    .pl(px(24.))
                                    .border_l_1()
                                    .border_color(card_border)
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(muted)
                                            .child(format!(
                                                "Vertical — {:.0}%",
                                                vertical_value * 100.0
                                            )),
                                    )
                                    .child(
                                        ui::Slider::new(
                                            "wb-solarium-vertical",
                                            vertical_value,
                                            self.vertical_track.clone(),
                                        )
                                        .solarium(true)
                                        .vertical()
                                        .row_width(px(self.tuning.slider_thumb_height + 16.0))
                                        .row_height(px(164.))
                                        .track(px(self.tuning.slider_track_height), track_inactive)
                                        .fill(slider_accent)
                                        .pill_thumb(
                                            px(self.tuning.slider_thumb_height),
                                            px(self.tuning.slider_thumb_width),
                                            gpui::white(),
                                            None,
                                        )
                                        .thumb_shadow()
                                        .dark(self.dark)
                                        .hold_lifted(self.hold_lifted)
                                        .hold_rubber_band(self.hold_rubber_band)
                                        .keyboard_step(0.05)
                                        .on_change(
                                            cx.listener(|this, frac: &f32, _, cx| {
                                                this.vertical_value = *frac;
                                                cx.notify();
                                            }),
                                        ),
                                    ),
                            ),
                    ),
            )
    }

    fn render_segmented_stage(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = if self.dark {
            gpui::hsla(0., 0., 1., 0.62)
        } else {
            gpui::hsla(0., 0., 0., 0.56)
        };
        let is_tab_bar = self.seg_tab_bar_mode;
        let hold_lifted = self.hold_lifted;

        let sizing = if self.seg_fit_content {
            SegmentSizing::FitContent
        } else {
            SegmentSizing::Equal
        };

        let short_labels = ["Style", "Transcript", "Clips"];
        let short_items: Vec<SolariumSegmentItem> = short_labels
            .iter()
            .map(|l| SolariumSegmentItem::label(*l))
            .collect();

        let long_labels = ["Overview", "Style", "Transcript", "Clips", "Export"];
        let long_items: Vec<SolariumSegmentItem> = long_labels
            .iter()
            .enumerate()
            .map(|(i, l)| SolariumSegmentItem::label(*l).disabled(i == 4))
            .collect();

        let vertical_tabs = [
            ("Background", "icons/image.svg"),
            ("Camera", "icons/camera.svg"),
            ("Audio", "icons/audio-on.svg"),
            ("Cursor", "icons/cursor.svg"),
            ("Keyboard", "icons/keyboard.svg"),
            ("Captions", "icons/message-bubble.svg"),
        ];
        let vertical_items: Vec<SolariumSegmentItem> = vertical_tabs
            .iter()
            .enumerate()
            .map(|(i, (_, icon))| SolariumSegmentItem::icon(*icon).disabled(i == 4))
            .collect();

        let short_idx = self.seg_short_idx.min(short_items.len() - 1);
        let long_idx = self.seg_long_idx.min(long_items.len() - 1);
        let vert_idx = self.seg_vertical_idx.min(vertical_items.len() - 1);

        let on_short = cx.listener(|this, idx: &usize, _, cx| {
            this.seg_short_idx = *idx;
            cx.notify();
        });
        let on_long = cx.listener(|this, idx: &usize, _, cx| {
            this.seg_long_idx = *idx;
            cx.notify();
        });
        let on_vertical = cx.listener(|this, idx: &usize, _, cx| {
            this.seg_vertical_idx = *idx;
            cx.notify();
        });
        let on_seg_mode = cx.listener(|this, idx: &usize, window, cx| {
            let want_floating = *idx == 1;
            if this.seg_tab_bar_mode != want_floating {
                glass_lens::hide_all_lenses(window, cx);
                this.seg_tab_bar_mode = want_floating;
                cx.notify();
            }
        });

        let accent = self.accent_color();
        let mode_bar = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_center()
            .gap(px(10.))
            .child(
                SolariumSegmentedControl::new(
                    "wb-seg-mode-control",
                    vec![
                        SolariumSegmentItem::label("Segmented Control (Integrated)"),
                        SolariumSegmentItem::label("Tab Bar (Floating)"),
                    ],
                    usize::from(is_tab_bar),
                )
                .length(px(380.))
                .thickness(px(32.))
                .font_size(px(12.))
                .dark(self.dark)
                .active_color(accent)
                .on_select(move |idx, window, cx| on_seg_mode(&idx, window, cx)),
            )
            .child(Self::toggle_button(
                "seg-fit-content",
                "Size to Content",
                self.seg_fit_content,
                self.dark,
                accent,
                |this, _, cx| {
                    this.seg_fit_content = !this.seg_fit_content;
                    cx.notify();
                },
                cx,
            ));

        let card_bg = if self.dark {
            gpui::hsla(0., 0., 1., 0.05)
        } else {
            gpui::hsla(0., 0., 0., 0.04)
        };
        let card_border = if self.dark {
            gpui::hsla(0., 0., 1., 0.10)
        } else {
            gpui::hsla(0., 0., 0., 0.10)
        };
        let dark = self.dark;
        let scale = self.tuning.segmented_total_scale;
        let thick = self.tuning.segmented_thickness * scale;
        let short_len = 264.0 * scale;
        let long_len = 440.0 * scale;
        let vert_len = 268.0 * scale;
        let vert_thick = (self.tuning.segmented_thickness + 4.0) * scale;

        div()
            .relative()
            .rounded(px(12.))
            .border_1()
            .border_color(card_border)
            .bg(card_bg)
            .p(px(20.))
            .when(self.striped_backdrop, |this| {
                this.child(self.render_backdrop_stripes())
            })
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(22.))
                    .child(mode_bar)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(muted)
                                    .child(format!("Short — {}", short_labels[short_idx])),
                            )
                            .child(if is_tab_bar {
                                TabBar::new("wb-solarium-seg-short", short_items, short_idx)
                                    .orientation(SegmentedOrientation::Horizontal)
                                    .length(px(short_len))
                                    .thickness(px(thick))
                                    .dark(dark)
                                    .active_color(accent)
                                    .sizing(sizing)
                                    .keep_active(hold_lifted)
                                    .on_select(move |idx, window, cx| {
                                        on_short(&idx, window, cx);
                                    })
                                    .into_any_element()
                            } else {
                                SolariumSegmentedControl::new(
                                    "wb-solarium-seg-short",
                                    short_items,
                                    short_idx,
                                )
                                .orientation(SegmentedOrientation::Horizontal)
                                .length(px(short_len))
                                .thickness(px(thick))
                                .dark(dark)
                                .active_color(accent)
                                .sizing(sizing)
                                .keep_active(hold_lifted)
                                .on_select(move |idx, window, cx| {
                                    on_short(&idx, window, cx);
                                })
                                .into_any_element()
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(muted)
                                    .child(format!("Long — {}", long_labels[long_idx])),
                            )
                            .child(if is_tab_bar {
                                TabBar::new("wb-solarium-seg-long", long_items, long_idx)
                                    .orientation(SegmentedOrientation::Horizontal)
                                    .length(px(long_len))
                                    .thickness(px(thick))
                                    .dark(dark)
                                    .active_color(accent)
                                    .sizing(sizing)
                                    .keep_active(hold_lifted)
                                    .on_select(move |idx, window, cx| {
                                        on_long(&idx, window, cx);
                                    })
                                    .into_any_element()
                            } else {
                                SolariumSegmentedControl::new(
                                    "wb-solarium-seg-long",
                                    long_items,
                                    long_idx,
                                )
                                .orientation(SegmentedOrientation::Horizontal)
                                .length(px(long_len))
                                .thickness(px(thick))
                                .dark(dark)
                                .active_color(accent)
                                .sizing(sizing)
                                .keep_active(hold_lifted)
                                .on_select(move |idx, window, cx| {
                                    on_long(&idx, window, cx);
                                })
                                .into_any_element()
                            }),
                    )
                    .child(
                        div()
                            .w_full()
                            .pt(px(14.))
                            .border_t_1()
                            .border_color(card_border)
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(muted)
                                    .child(format!("Vertical — {}", vertical_tabs[vert_idx].0)),
                            )
                            .child(if is_tab_bar {
                                TabBar::new("wb-solarium-seg-vertical", vertical_items, vert_idx)
                                    .orientation(SegmentedOrientation::Vertical)
                                    .length(px(vert_len))
                                    .thickness(px(vert_thick))
                                    .icon_size(px(18. * scale))
                                    .dark(dark)
                                    .active_color(accent)
                                    .sizing(sizing)
                                    .keep_active(hold_lifted)
                                    .on_select(move |idx, window, cx| {
                                        on_vertical(&idx, window, cx);
                                    })
                                    .into_any_element()
                            } else {
                                SolariumSegmentedControl::new(
                                    "wb-solarium-seg-vertical",
                                    vertical_items,
                                    vert_idx,
                                )
                                .orientation(SegmentedOrientation::Vertical)
                                .length(px(vert_len))
                                .thickness(px(vert_thick))
                                .icon_size(px(18. * scale))
                                .dark(dark)
                                .active_color(accent)
                                .sizing(sizing)
                                .keep_active(hold_lifted)
                                .on_select(move |idx, window, cx| {
                                    on_vertical(&idx, window, cx);
                                })
                                .into_any_element()
                            }),
                    ),
            )
    }
}

impl SolariumControlsWorkbench {
    fn render_inspector(&self, theme: &Theme, cx: &mut Context<Self>) -> gpui::Div {
        let card_bg = if self.dark {
            gpui::hsla(0., 0., 1., 0.04)
        } else {
            gpui::hsla(0., 0., 0., 0.03)
        };
        let group_bg = if self.dark {
            gpui::hsla(0., 0., 1., 0.03)
        } else {
            gpui::hsla(0., 0., 0., 0.025)
        };
        let card_border = if self.dark {
            gpui::hsla(0., 0., 1., 0.10)
        } else {
            gpui::hsla(0., 0., 0., 0.10)
        };
        let muted = if self.dark {
            gpui::hsla(0., 0., 0.65, 1.0)
        } else {
            gpui::hsla(0., 0., 0.42, 1.0)
        };
        let desc_color = if self.dark {
            gpui::hsla(0., 0., 0.52, 1.0)
        } else {
            gpui::hsla(0., 0., 0.50, 1.0)
        };
        let value_bg = if self.dark {
            gpui::hsla(0., 0., 1., 0.08)
        } else {
            gpui::hsla(0., 0., 0., 0.06)
        };
        let track_inactive = if self.dark {
            gpui::hsla(0., 0., 1., 0.18)
        } else {
            gpui::hsla(0., 0., 0., 0.14)
        };
        let accent = self.accent_color();
        let active_lens = *lens_ref(&self.tuning, self.element_tab);
        let defaults = GlassControlsTuning::default();
        let groups = self.active_groups();

        let mut track_idx = 0usize;
        let mut group_elements = Vec::with_capacity(groups.len());
        for group in groups {
            let mut rows = Vec::with_capacity(group.specs.len());
            for spec in group.specs {
                let idx = track_idx;
                track_idx += 1;
                let value = (spec.get)(&self.tuning, self.element_tab);
                let default_val = (spec.get)(&defaults, self.element_tab);
                let modified = (value - default_val).abs() > spec.step * 0.25;
                let frac = ((value - spec.min) / (spec.max - spec.min)).clamp(0.0, 1.0);
                let track = self.tuning_tracks[idx].clone();
                let tab = self.element_tab;
                let set_fn = spec.set;
                let min = spec.min;
                let max = spec.max;
                let step = spec.step;
                let is_editing = self.editing_spec_id == Some(spec.id);
                let value_label: SharedString =
                    format_spec_value(value, spec.step, spec.unit).into();
                let default_label: SharedString = format!(
                    "def {}",
                    format_spec_value(default_val, spec.step, spec.unit)
                )
                .into();

                rows.push(
                    div()
                        .w_full()
                        .flex_shrink_0()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .pb(px(4.))
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .gap(px(8.))
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .child(spec.label),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(6.))
                                        .child(if is_editing {
                                            div()
                                                .w(px(64.))
                                                .flex_shrink_0()
                                                .rounded(px(5.))
                                                .border_1()
                                                .border_color(accent)
                                                .bg(value_bg)
                                                .px(px(5.))
                                                .py(px(2.))
                                                .child(
                                                    TextInput::bare(
                                                        theme,
                                                        "wb-edit-input",
                                                        &self.edit_input,
                                                    )
                                                    .text_size(px(12.)),
                                                )
                                                .into_any_element()
                                        } else {
                                            div()
                                                .id(SharedString::from(format!("{}-val", spec.id)))
                                                .w(px(64.))
                                                .flex_shrink_0()
                                                .rounded(px(5.))
                                                .bg(value_bg)
                                                .px(px(6.))
                                                .py(px(2.))
                                                .text_xs()
                                                .text_right()
                                                .cursor_text()
                                                .child(value_label)
                                                .on_click(cx.listener(
                                                    move |this, _, window, cx| {
                                                        this.begin_edit(spec, window, cx);
                                                    },
                                                ))
                                                .into_any_element()
                                        })
                                        .child(
                                            div()
                                                .w(px(64.))
                                                .flex_shrink_0()
                                                .text_xs()
                                                .text_right()
                                                .text_color(muted)
                                                .child(default_label),
                                        )
                                        .child(
                                            div()
                                                .id(SharedString::from(format!(
                                                    "{}-reset",
                                                    spec.id
                                                )))
                                                .w(px(22.))
                                                .h(px(22.))
                                                .flex_shrink_0()
                                                .rounded(px(5.))
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .text_xs()
                                                .bg(if modified {
                                                    gpui::hsla(accent.h, accent.s, accent.l, 0.22)
                                                } else {
                                                    value_bg
                                                })
                                                .text_color(if modified { accent } else { muted })
                                                .opacity(if modified { 1.0 } else { 0.45 })
                                                .cursor_pointer()
                                                .child("↺")
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    if this.editing_spec_id == Some(spec.id) {
                                                        this.editing_spec_id = None;
                                                    }
                                                    set_fn(&mut this.tuning, tab, default_val);
                                                    this.sync_tuning(cx);
                                                })),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(desc_color)
                                .child(spec.description),
                        )
                        .child(
                            ui::Slider::new(spec.id, frac, track)
                                .solarium(true)
                                .row_width(px(386.))
                                .row_height(px(22.))
                                .track(px(4.), track_inactive)
                                .fill(accent)
                                .pill_thumb(px(18.), px(13.), gpui::white(), None)
                                .thumb_shadow()
                                .dark(self.dark)
                                .zoom(0.75)
                                .on_change(cx.listener(move |this, next_frac: &f32, _, cx| {
                                    let raw = min + *next_frac * (max - min);
                                    let snapped = ((raw / step).round() * step).clamp(min, max);
                                    set_fn(&mut this.tuning, tab, snapped);
                                    this.sync_tuning(cx);
                                })),
                        ),
                );
            }

            let spring_bar = group.spring.map(|target| {
                let (cur_resp, cur_bounce) = target.get(&self.tuning);
                let mut chips = Vec::with_capacity(SPRING_PRESETS.len());
                for preset in SPRING_PRESETS {
                    let active = (cur_resp - preset.response).abs() < 0.015
                        && (cur_bounce - preset.bounce).abs() < 0.025;
                    let resp = preset.response;
                    let bounce = preset.bounce;
                    chips.push(Self::pill_button(
                        format!("{}-{}", group.id, preset.id),
                        preset.label,
                        active,
                        self.dark,
                        move |this, _, cx| {
                            target.apply(&mut this.tuning, resp, bounce);
                            this.sync_tuning(cx);
                        },
                        cx,
                    ));
                }
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(4.))
                    .flex_shrink_0()
                    .children(chips)
            });

            group_elements.push(
                div()
                    .w_full()
                    .flex_shrink_0()
                    .rounded(px(9.))
                    .border_1()
                    .border_color(card_border)
                    .bg(group_bg)
                    .p(px(10.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        div()
                            .w_full()
                            .flex_shrink_0()
                            .flex()
                            .flex_col()
                            .gap(px(6.))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(muted)
                                    .child(group.title),
                            )
                            .children(spring_bar),
                    )
                    .children(rows),
            );
        }

        let on_sub_tab = cx.listener(|this, idx: &usize, _, cx| {
            this.editing_spec_id = None;
            this.sub_tab = match *idx {
                0 => InspectorSubTab::Physics,
                1 => InspectorSubTab::Optics,
                _ => InspectorSubTab::Dimensions,
            };
            this.notify_all(cx);
        });
        let sub_tab_idx = match self.sub_tab {
            InspectorSubTab::Physics => 0,
            InspectorSubTab::Optics => 1,
            InspectorSubTab::Dimensions => 2,
        };
        let accent_hex = self.accent_hex();
        let swatches: Vec<_> = ACCENT_PRESETS
            .iter()
            .map(|(id, _name, hex)| {
                let swatch_color: Hsla = rgb(*hex).into();
                let selected = (swatch_color.h - self.accent_hue).abs() < 0.015
                    && (swatch_color.s - self.accent_sat).abs() < 0.05
                    && (swatch_color.l - self.accent_light).abs() < 0.05;
                let ring_color = if selected {
                    if self.dark {
                        gpui::white()
                    } else {
                        gpui::hsla(0., 0., 0.12, 1.0)
                    }
                } else {
                    gpui::transparent_black()
                };
                let c = swatch_color;
                div()
                    .id(SharedString::from(format!("wb-swatch-{id}")))
                    .w(px(20.))
                    .h(px(20.))
                    .rounded_full()
                    .p(px(2.))
                    .border_1()
                    .border_color(ring_color)
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(div().size_full().rounded_full().bg(swatch_color))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.accent_hue = c.h;
                        this.accent_sat = c.s;
                        this.accent_light = c.l;
                        this.notify_all(cx);
                    }))
            })
            .collect();

        div()
            .w(px(440.))
            .flex_shrink_0()
            .h_full()
            .min_h_0()
            .rounded(px(12.))
            .border_1()
            .border_color(card_border)
            .bg(card_bg)
            .p(px(14.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .child(
                        div().w_full().flex().justify_center().child(
                            SolariumSegmentedControl::new(
                                "wb-inspector-sub-tabs",
                                vec![
                                    SolariumSegmentItem::label("Physics"),
                                    SolariumSegmentItem::label("Optics"),
                                    SolariumSegmentItem::label("Dimensions"),
                                ],
                                sub_tab_idx,
                            )
                            .length(px(410.))
                            .thickness(px(30.))
                            .font_size(px(12.))
                            .dark(self.dark)
                            .active_color(accent)
                            .on_select(move |idx, window, cx| on_sub_tab(&idx, window, cx)),
                        ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.))
                            .pt(px(6.))
                            .border_t_1()
                            .border_color(card_border)
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .gap(px(6.))
                                            .child(
                                                div()
                                                    .text_size(px(11.))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(muted)
                                                    .child("Selection Color"),
                                            )
                                            .child(
                                                div()
                                                    .w(px(10.))
                                                    .h(px(10.))
                                                    .rounded_full()
                                                    .bg(accent),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(11.))
                                                    .text_color(desc_color)
                                                    .child(accent_hex),
                                            ),
                                    )
                                    .child(Self::toggle_button(
                                        "wb-custom-color",
                                        "Custom",
                                        self.custom_color_open,
                                        self.dark,
                                        accent,
                                        |this, _, cx| {
                                            this.custom_color_open = !this.custom_color_open;
                                            this.notify_all(cx);
                                        },
                                        cx,
                                    )),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(5.))
                                    .h(px(22.))
                                    .flex_shrink_0()
                                    .children(swatches),
                            )
                            .when(self.custom_color_open, |this| {
                                this.child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(4.))
                                        .pt(px(4.))
                                        .child(
                                            div()
                                                .flex()
                                                .flex_row()
                                                .items_center()
                                                .gap(px(8.))
                                                .child(
                                                    div()
                                                        .w(px(28.))
                                                        .text_size(px(11.))
                                                        .text_color(muted)
                                                        .child("Hue"),
                                                )
                                                .child(
                                                    ui::Slider::new(
                                                        "wb-color-hue",
                                                        self.accent_hue,
                                                        self.color_h_track.clone(),
                                                    )
                                                    .solarium(true)
                                                    .flex()
                                                    .row_height(px(20.))
                                                    .track(px(4.), track_inactive)
                                                    .fill(accent)
                                                    .pill_thumb(
                                                        px(16.),
                                                        px(12.),
                                                        gpui::white(),
                                                        None,
                                                    )
                                                    .thumb_shadow()
                                                    .dark(self.dark)
                                                    .zoom(0.75)
                                                    .on_change(cx.listener(
                                                        |this, frac: &f32, _, cx| {
                                                            this.accent_hue = frac.clamp(0.0, 1.0);
                                                            this.notify_all(cx);
                                                        },
                                                    )),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .flex_row()
                                                .items_center()
                                                .gap(px(8.))
                                                .child(
                                                    div()
                                                        .w(px(28.))
                                                        .text_size(px(11.))
                                                        .text_color(muted)
                                                        .child("Sat"),
                                                )
                                                .child(
                                                    ui::Slider::new(
                                                        "wb-color-sat",
                                                        self.accent_sat,
                                                        self.color_s_track.clone(),
                                                    )
                                                    .solarium(true)
                                                    .flex()
                                                    .row_height(px(20.))
                                                    .track(px(4.), track_inactive)
                                                    .fill(accent)
                                                    .pill_thumb(
                                                        px(16.),
                                                        px(12.),
                                                        gpui::white(),
                                                        None,
                                                    )
                                                    .thumb_shadow()
                                                    .dark(self.dark)
                                                    .zoom(0.75)
                                                    .on_change(cx.listener(
                                                        |this, frac: &f32, _, cx| {
                                                            this.accent_sat = frac.clamp(0.0, 1.0);
                                                            this.notify_all(cx);
                                                        },
                                                    )),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .flex_row()
                                                .items_center()
                                                .gap(px(8.))
                                                .child(
                                                    div()
                                                        .w(px(28.))
                                                        .text_size(px(11.))
                                                        .text_color(muted)
                                                        .child("Lit"),
                                                )
                                                .child(
                                                    ui::Slider::new(
                                                        "wb-color-light",
                                                        self.accent_light,
                                                        self.color_l_track.clone(),
                                                    )
                                                    .solarium(true)
                                                    .flex()
                                                    .row_height(px(20.))
                                                    .track(px(4.), track_inactive)
                                                    .fill(accent)
                                                    .pill_thumb(
                                                        px(16.),
                                                        px(12.),
                                                        gpui::white(),
                                                        None,
                                                    )
                                                    .thumb_shadow()
                                                    .dark(self.dark)
                                                    .zoom(0.75)
                                                    .on_change(cx.listener(
                                                        |this, frac: &f32, _, cx| {
                                                            this.accent_light =
                                                                frac.clamp(0.15, 0.90);
                                                            this.notify_all(cx);
                                                        },
                                                    )),
                                                ),
                                        ),
                                )
                            }),
                    )
                    .when(self.sub_tab == InspectorSubTab::Optics, |this| {
                        this.child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(6.))
                                .flex_shrink_0()
                                .pt(px(6.))
                                .border_t_1()
                                .border_color(card_border)
                                .child(Self::pill_button(
                                    "preset-macos",
                                    "macOS",
                                    active_lens.preset == GlassEffectPreset::MacOS,
                                    self.dark,
                                    |this, _, cx| {
                                        let mut next = if this.element_tab == ElementTab::Segmented
                                        {
                                            GlassEffectSettings::for_segmented_preset(
                                                GlassEffectPreset::MacOS,
                                            )
                                        } else {
                                            let mut s = GlassEffectSettings::for_preset(
                                                GlassEffectPreset::MacOS,
                                            );
                                            s.backdrop_height_scale = 0.7;
                                            if this.element_tab == ElementTab::Slider {
                                                s.use_backdrop_displacement = false;
                                                s.spring_lens_height = false;
                                            }
                                            s
                                        };
                                        let _ = &mut next;
                                        *lens_mut(&mut this.tuning, this.element_tab) = next;
                                        this.sync_tuning(cx);
                                    },
                                    cx,
                                ))
                                .child(Self::pill_button(
                                    "preset-ios",
                                    "iOS",
                                    active_lens.preset == GlassEffectPreset::IOS,
                                    self.dark,
                                    |this, _, cx| {
                                        let next = if this.element_tab == ElementTab::Segmented {
                                            GlassEffectSettings::for_segmented_preset(
                                                GlassEffectPreset::IOS,
                                            )
                                        } else {
                                            let mut s = GlassEffectSettings::for_preset(
                                                GlassEffectPreset::IOS,
                                            );
                                            s.backdrop_height_scale = 0.7;
                                            if this.element_tab == ElementTab::Slider {
                                                s.use_backdrop_displacement = false;
                                                s.spring_lens_height = false;
                                            }
                                            s
                                        };
                                        *lens_mut(&mut this.tuning, this.element_tab) = next;
                                        this.sync_tuning(cx);
                                    },
                                    cx,
                                ))
                                .when(
                                    self.element_tab == ElementTab::Switch
                                        || self.element_tab == ElementTab::Segmented,
                                    |this| {
                                        this.child(Self::toggle_button(
                                            "opt-use-backdrop",
                                            "Backdrop Disp",
                                            active_lens.use_backdrop_displacement,
                                            self.dark,
                                            accent,
                                            |this, _, cx| {
                                                let lens =
                                                    lens_mut(&mut this.tuning, this.element_tab);
                                                lens.use_backdrop_displacement =
                                                    !lens.use_backdrop_displacement;
                                                this.sync_tuning(cx);
                                            },
                                            cx,
                                        ))
                                        .child(
                                            Self::toggle_button(
                                                "opt-spring-h",
                                                "Spring Height",
                                                active_lens.spring_lens_height,
                                                self.dark,
                                                accent,
                                                |this, _, cx| {
                                                    let lens = lens_mut(
                                                        &mut this.tuning,
                                                        this.element_tab,
                                                    );
                                                    lens.spring_lens_height =
                                                        !lens.spring_lens_height;
                                                    this.sync_tuning(cx);
                                                },
                                                cx,
                                            ),
                                        )
                                    },
                                )
                                .child(Self::toggle_button(
                                    "opt-corners",
                                    "Continuous",
                                    active_lens.continuous_corners,
                                    self.dark,
                                    accent,
                                    |this, _, cx| {
                                        let lens = lens_mut(&mut this.tuning, this.element_tab);
                                        lens.continuous_corners = !lens.continuous_corners;
                                        this.sync_tuning(cx);
                                    },
                                    cx,
                                )),
                        )
                    })
                    .when(self.sub_tab == InspectorSubTab::Physics, |this| {
                        this.child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(6.))
                                .flex_shrink_0()
                                .pt(px(6.))
                                .border_t_1()
                                .border_color(card_border)
                                .child(Self::toggle_button(
                                    "phys-elastic",
                                    "Elastic",
                                    self.tuning.elastic_physics,
                                    self.dark,
                                    accent,
                                    |this, _, cx| {
                                        this.tuning.elastic_physics = !this.tuning.elastic_physics;
                                        this.sync_tuning(cx);
                                    },
                                    cx,
                                ))
                                .child(Self::toggle_button(
                                    "phys-haptics",
                                    "Haptics",
                                    self.tuning.haptics,
                                    self.dark,
                                    accent,
                                    |this, _, cx| {
                                        this.tuning.haptics = !this.tuning.haptics;
                                        this.sync_tuning(cx);
                                    },
                                    cx,
                                ))
                                .when(self.element_tab == ElementTab::Segmented, |this| {
                                    this.child(Self::toggle_button(
                                        "phys-seg-body-stretch",
                                        "Body Stretch (Floating)",
                                        self.tuning.segmented_body_stretch_enabled,
                                        self.dark,
                                        accent,
                                        |this, _, cx| {
                                            this.tuning.segmented_body_stretch_enabled =
                                                !this.tuning.segmented_body_stretch_enabled;
                                            this.sync_tuning(cx);
                                        },
                                        cx,
                                    ))
                                })
                                .when(self.element_tab == ElementTab::Switch, |this| {
                                    let diff_active = self
                                        .tuning
                                        .differentiate_without_color_override
                                        .unwrap_or_else(glass_lens::differentiate_without_color);
                                    this.child(Self::toggle_button(
                                        "phys-diff-color",
                                        "Differentiate w/o color",
                                        diff_active,
                                        self.dark,
                                        accent,
                                        |this, _, cx| {
                                            let current = this
                                                .tuning
                                                .differentiate_without_color_override
                                                .unwrap_or_else(
                                                    glass_lens::differentiate_without_color,
                                                );
                                            this.tuning.differentiate_without_color_override =
                                                Some(!current);
                                            this.sync_tuning(cx);
                                        },
                                        cx,
                                    ))
                                }),
                        )
                    }),
            )
            .child(
                div()
                    .id("wb-inspector-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.inspector_scroll)
                    .pr(px(4.))
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .children(group_elements),
            )
    }
}

impl Render for SolariumControlsWorkbench {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let bg = if self.dark {
            Hsla::from(rgb(0x14171f))
        } else {
            Hsla::from(rgb(0xf4f5f7))
        };
        let fg = if self.dark {
            gpui::hsla(0., 0., 0.94, 1.0)
        } else {
            gpui::hsla(0., 0., 0.12, 1.0)
        };
        let muted = if self.dark {
            gpui::hsla(0., 0., 0.65, 1.0)
        } else {
            gpui::hsla(0., 0., 0.42, 1.0)
        };
        let on_el_tab = cx.listener(|this, idx: &usize, window, cx| {
            let next = match *idx {
                0 => ElementTab::Switch,
                1 => ElementTab::Slider,
                _ => ElementTab::Segmented,
            };
            if this.element_tab != next {
                glass_lens::hide_all_lenses(window, cx);
                this.editing_spec_id = None;
                this.element_tab = next;
                this.notify_all(cx);
            }
        });
        let el_tab_idx = match self.element_tab {
            ElementTab::Switch => 0,
            ElementTab::Slider => 1,
            ElementTab::Segmented => 2,
        };

        let glass_status = if self.tuning.simulate_no_glass_lens {
            "No-Glass Fallback (Simulated)"
        } else if glass_lens::is_glass_lens_available() {
            "Native CA SDF Lens Active (CA Sync)"
        } else {
            "Fallback (macOS < 26 / Non-macOS)"
        };

        let accent = self.accent_color();
        let content = div()
            .relative()
            .size_full()
            .bg(bg)
            .text_color(fg)
            .pt(px(36.))
            .px(px(16.))
            .pb(px(14.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(ui::keyboard_nav::pointer_watcher())
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(12.))
                    .child(
                        TabBar::new(
                            "wb-top-element-tabs",
                            vec![
                                SolariumSegmentItem::label("Switch"),
                                SolariumSegmentItem::label("Slider"),
                                SolariumSegmentItem::label("Segmented"),
                            ],
                            el_tab_idx,
                        )
                        .length(px(280.))
                        .thickness(px(32.))
                        .font_size(px(12.))
                        .dark(self.dark)
                        .active_color(accent)
                        .on_select(move |idx, window, cx| on_el_tab(&idx, window, cx)),
                    )
                    .child(div().text_xs().text_color(muted).child(glass_status)),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.))
                    .h(px(30.))
                    .flex_shrink_0()
                    .child(Self::toggle_button(
                        "wb-hold",
                        "Hold Lifted",
                        self.hold_lifted,
                        self.dark,
                        accent,
                        |this, _, cx| {
                            this.hold_lifted = !this.hold_lifted;
                            this.notify_all(cx);
                        },
                        cx,
                    ))
                    .child(Self::toggle_button(
                        "wb-hold-rb",
                        "Hold Rubber Band",
                        self.hold_rubber_band,
                        self.dark,
                        accent,
                        |this, _, cx| {
                            this.hold_rubber_band = !this.hold_rubber_band;
                            this.notify_all(cx);
                        },
                        cx,
                    ))
                    .child(Self::toggle_button(
                        "wb-no-glass",
                        "No-Glass Fallback",
                        self.tuning.simulate_no_glass_lens,
                        self.dark,
                        accent,
                        |this, window, cx| {
                            this.tuning.simulate_no_glass_lens =
                                !this.tuning.simulate_no_glass_lens;
                            if this.tuning.simulate_no_glass_lens {
                                glass_lens::hide_all_lenses(window, cx);
                            }
                            this.sync_tuning(cx);
                        },
                        cx,
                    ))
                    .child(Self::toggle_button(
                        "wb-reduce-motion",
                        "Reduce Motion",
                        glass_lens::reduce_motion_for(&self.tuning),
                        self.dark,
                        accent,
                        |this, window, cx| {
                            let next = !glass_lens::reduce_motion_for(&this.tuning);
                            this.tuning.reduce_motion_override = Some(next);
                            if next {
                                glass_lens::hide_all_lenses(window, cx);
                            }
                            this.sync_tuning(cx);
                        },
                        cx,
                    ))
                    .child(Self::toggle_button(
                        "wb-stripes",
                        "Stripes",
                        self.striped_backdrop,
                        self.dark,
                        accent,
                        |this, _, cx| {
                            this.striped_backdrop = !this.striped_backdrop;
                            this.notify_all(cx);
                        },
                        cx,
                    ))
                    .child(Self::toggle_button(
                        "wb-squircle",
                        "Squircle",
                        self.squircle_corners,
                        self.dark,
                        accent,
                        |this, _, cx| {
                            this.squircle_corners = !this.squircle_corners;
                            crate::experimental::sync_redesign_defaults(this.squircle_corners);
                            this.notify_all(cx);
                        },
                        cx,
                    ))
                    .child(Self::pill_button(
                        "wb-theme",
                        if self.dark { "Dark" } else { "Light" },
                        false,
                        self.dark,
                        |this, _, cx| {
                            this.dark = !this.dark;
                            this.notify_all(cx);
                        },
                        cx,
                    ))
                    .child(Self::pill_button(
                        "wb-copy",
                        if self.copied_feedback {
                            "Copied!"
                        } else {
                            "Copy Settings"
                        },
                        self.copied_feedback,
                        self.dark,
                        |this, _, cx| {
                            cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                                this.tuning.format_summary(),
                            ));
                            this.copied_feedback = true;
                            this.notify_all(cx);
                        },
                        cx,
                    ))
                    .child(Self::pill_button(
                        "wb-reset",
                        "Reset All",
                        false,
                        self.dark,
                        |this, _, cx| {
                            this.editing_spec_id = None;
                            this.tuning = GlassControlsTuning::default();
                            this.sync_tuning(cx);
                        },
                        cx,
                    )),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_row()
                    .gap(px(14.))
                    .child(div().flex_1().min_w_0().min_h_0().child(self.stage.clone()))
                    .child({
                        let mut inspector_style = gpui::StyleRefinement::default();
                        inspector_style.size.width = Some(gpui::Length::Definite(px(440.).into()));
                        inspector_style.size.height =
                            Some(gpui::Length::Definite(gpui::relative(1.0).into()));
                        inspector_style.flex_shrink = Some(0.0);
                        self.inspector_view.clone().cached(inspector_style)
                    }),
            );

        #[cfg(target_os = "macos")]
        {
            cap_native_host::native_root(content)
        }
        #[cfg(not(target_os = "macos"))]
        {
            content
        }
    }
}

pub fn open(cx: &mut App) {
    let bounds = Bounds::centered(None, size(px(1240.), px(780.)), cx);
    let _ = cx.open_window_sync(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some("Solarium Controls Workbench".into()),
                appears_transparent: true,
                traffic_light_position: Some(point(px(12.), px(12.))),
            }),
            ..Default::default()
        },
        |window, cx| cx.new(|cx| SolariumControlsWorkbench::new(window, cx)),
    );
}
