use gpui::{
    App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement, LayoutId,
    Pixels, Refineable as _, SharedString, Style, StyleRefinement, Styled, Window,
};
use objc2::Message;
use objc2::rc::Retained;
use objc2_app_kit::{NSAccessibility, NSView};
use objc2_foundation::{MainThreadMarker, NSString};

use crate::bridge::host::{NativeHost, element_key};
use crate::{NativeLayer, NativeTransform};

pub fn native_view<V: Message + AsRef<NSView> + 'static>(
    id: impl Into<ElementId>,
    make_view: impl FnOnce(MainThreadMarker) -> Retained<V> + 'static,
) -> NativeView<V> {
    NativeView {
        id: id.into(),
        make_view: Some(Box::new(make_view)),
        layer: NativeLayer::Above,
        style: StyleRefinement::default(),
        opacity: 1.0,
        transform: NativeTransform::identity(),
        accessibility_label: None,
        accessibility_help: None,
        update: None,
    }
}

type MakeViewFn<V> = Box<dyn FnOnce(MainThreadMarker) -> Retained<V>>;
type UpdateFn<V> = Box<dyn FnMut(&V, &mut Window, &mut App)>;

pub struct NativeView<V: Message + AsRef<NSView> + 'static> {
    id: ElementId,
    make_view: Option<MakeViewFn<V>>,
    layer: NativeLayer,
    style: StyleRefinement,
    opacity: f32,
    transform: NativeTransform,
    accessibility_label: Option<SharedString>,
    accessibility_help: Option<SharedString>,
    update: Option<UpdateFn<V>>,
}

impl<V: Message + AsRef<NSView> + 'static> NativeView<V> {
    pub fn layer(mut self, layer: NativeLayer) -> Self {
        self.layer = layer;
        self
    }

    pub fn opacity(mut self, opacity: f32) -> Self {
        self.opacity = opacity.clamp(0.0, 1.0);
        self
    }

    pub fn transform(mut self, transform: NativeTransform) -> Self {
        self.transform = transform;
        self
    }

    pub fn accessibility_label(mut self, label: impl Into<SharedString>) -> Self {
        self.accessibility_label = Some(label.into());
        self
    }

    pub fn accessibility_help(mut self, help: impl Into<SharedString>) -> Self {
        self.accessibility_help = Some(help.into());
        self
    }

    pub fn update(mut self, update: impl FnMut(&V, &mut Window, &mut App) + 'static) -> Self {
        self.update = Some(Box::new(update));
        self
    }
}

impl<V: Message + AsRef<NSView> + 'static> Styled for NativeView<V> {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl<V: Message + AsRef<NSView> + 'static> Element for NativeView<V> {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.refine(&self.style);
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut Window,
        _: &mut App,
    ) {
    }

    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let key = element_key(id);
        let host = NativeHost::get(window, cx);
        let mask = window.content_mask().bounds;
        let make = self.make_view.take();
        let view = host.place(key, self.layer, bounds, mask, |mtm, _| {
            (make.expect("make_view is only consumed when creating a new slot"))(mtm)
        });

        let ns_view: &NSView = (*view).as_ref();
        if let Some(label) = &self.accessibility_label {
            let wanted = NSString::from_str(label);
            if ns_view.accessibilityLabel().as_deref() != Some(&wanted) {
                ns_view.setAccessibilityLabel(Some(&wanted));
            }
        }
        if let Some(help) = &self.accessibility_help {
            let wanted = NSString::from_str(help);
            if ns_view.accessibilityHelp().as_deref() != Some(&wanted) {
                ns_view.setAccessibilityHelp(Some(&wanted));
            }
        }

        host.set_slot_opacity(key, self.opacity);
        host.set_slot_transform(key, self.transform);

        if let Some(update) = &mut self.update {
            update(&view, window, cx);
        }
    }
}

impl<V: Message + AsRef<NSView> + 'static> IntoElement for NativeView<V> {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}
