use std::any::Any;
use std::cell::{OnceCell, RefCell};
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::rc::Rc;
use std::{iter, ptr};

use gpui::{
    AnyWindowHandle, App, AsyncWindowContext, Bounds, EntityId, Global, GlobalElementId, Pixels,
    Window,
};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadOnly, Message, define_class, msg_send, sel};
use objc2_app_kit::{NSControl, NSControlSize, NSView, NSWindowOrderingMode};
use objc2_foundation::{MainThreadMarker, NSObject, NSRect, NSSize, NSString};
use objc2_quartz_core::{CATransaction, CATransform3D, CATransform3DIdentity};

use crate::bridge::appkit::{
    Container, adopt_hosted_accessibility, adopt_key_path, gpui_view, rects_equal, to_rect,
};
use crate::{ControlSize, NativeLayer, NativeTransform};

pub fn element_key(id: Option<&GlobalElementId>) -> u64 {
    let mut hasher = DefaultHasher::new();
    id.expect("native components always return an ElementId")
        .hash(&mut hasher);
    hasher.finish()
}

impl From<ControlSize> for NSControlSize {
    fn from(size: ControlSize) -> Self {
        match size {
            ControlSize::Mini => NSControlSize::Mini,
            ControlSize::Small => NSControlSize::Small,
            ControlSize::Regular => NSControlSize::Regular,
            ControlSize::Large => NSControlSize::Large,
            ControlSize::ExtraLarge => NSControlSize::ExtraLarge,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum NativeValue {
    None,
    Bool(bool),
    Number(f64),
    Int(i64),
    Text(String),
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum ValueKind {
    None,
    Bool,
    Number,
    Int,
    Text,
}

pub type NativeHandler = Rc<dyn Fn(NativeValue, &mut Window, &mut App)>;
pub type NativeRead = Rc<dyn Fn(&AnyObject) -> Box<dyn Any>>;
pub type NativeDispatch = Rc<dyn Fn(Box<dyn Any>, &mut Window, &mut App)>;

struct Entry {
    owner: u64,
    read: NativeRead,
    handler: NativeDispatch,
}

#[derive(Default)]
struct Dispatch {
    table: RefCell<HashMap<u64, Entry>>,
}

impl ValueKind {
    pub fn reader(self) -> NativeRead {
        thread_local! {
            static CACHE: [OnceCell<NativeRead>; 5] = Default::default();
        }
        CACHE.with(|cache| {
            cache[self as usize]
                .get_or_init(|| Rc::new(move |sender| self.read(sender)))
                .clone()
        })
    }

    fn read(self, sender: &AnyObject) -> Box<dyn Any> {
        let value = match self {
            ValueKind::None => NativeValue::None,
            ValueKind::Bool => {
                let raw: isize = unsafe { msg_send![sender, integerValue] };
                NativeValue::Bool(raw != 0)
            }
            ValueKind::Number => NativeValue::Number(unsafe { msg_send![sender, doubleValue] }),
            ValueKind::Int => {
                let raw: isize = unsafe { msg_send![sender, integerValue] };
                NativeValue::Int(raw as i64)
            }
            ValueKind::Text => {
                let raw: Retained<NSString> = unsafe { msg_send![sender, stringValue] };
                NativeValue::Text(raw.to_string())
            }
        };
        Box::new(value)
    }
}

pub struct TargetIvars {
    dispatch: Rc<Dispatch>,
    cx: AsyncWindowContext,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "CapNGTarget"]
    #[ivars = TargetIvars]
    pub struct Target;

    impl Target {
        #[unsafe(method(ngAction:))]
        fn ng_action(&self, sender: *mut AnyObject) {
            let ivars = self.ivars();
            let tag: isize = unsafe { msg_send![sender, tag] };
            let entry = ivars.dispatch.table.borrow().get(&(tag as u64)).map(|entry| {
                (entry.read.clone(), entry.handler.clone())
            });
            let Some((read, dispatch)) = entry else {
                return;
            };
            let value = read(unsafe { &*sender });
            defer(&ivars.cx, move |window, app| dispatch(value, window, app));
        }
    }
);

impl Target {
    fn new(
        mtm: MainThreadMarker,
        dispatch: Rc<Dispatch>,
        cx: AsyncWindowContext,
    ) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(TargetIvars { dispatch, cx });
        unsafe { msg_send![super(this), init] }
    }
}

/// Deferred a turn: AppKit can call back while GPUI already holds its `App` borrow.
pub(crate) fn defer(cx: &AsyncWindowContext, run: impl FnOnce(&mut Window, &mut App) + 'static) {
    cx.spawn(async move |cx| {
        let _ = cx.update(run);
    })
    .detach();
}

pub fn wire(control: &NSControl, target: &Target, key: u64) {
    control.setTag(key as isize);
    unsafe {
        control.setTarget(Some(target.as_ref()));
        control.setAction(Some(sel!(ngAction:)));
    }
}

struct TerminusIvars {
    gpui: Retained<NSView>,
}

define_class!(
    /// Hands Tab focus back to GPUI's view, which never accepts first responder itself.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "CapNGKeyViewTerminus"]
    #[ivars = TerminusIvars]
    struct Terminus;

    impl Terminus {
        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }

        #[unsafe(method(becomeFirstResponder))]
        fn become_first_responder(&self) -> bool {
            // `makeFirstResponder:` assigns after this returns and would overwrite a nested call.
            unsafe {
                let _: () = msg_send![
                    self,
                    performSelector: sel!(ngHandOff),
                    withObject: ptr::null::<AnyObject>(),
                    afterDelay: 0.0,
                ];
            }
            true
        }

        #[unsafe(method(ngHandOff))]
        fn hand_off(&self) {
            let Some(window) = self.window() else {
                return;
            };
            let holding = window.firstResponder().is_some_and(|responder| {
                ptr::eq(Retained::as_ptr(&responder).cast::<Terminus>(), self)
            });
            if holding {
                window.makeFirstResponder(Some(&self.ivars().gpui));
            }
        }
    }
);

impl Terminus {
    fn new(mtm: MainThreadMarker, gpui: Retained<NSView>) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(TerminusIvars { gpui });
        unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] }
    }
}

struct Pooled {
    clip: Retained<Container>,
    view: Retained<NSView>,
    typed: Box<dyn Any>,
    layer: NativeLayer,
    parent: Option<Retained<NSView>>,
    clip_frame: NSRect,
    view_frame: NSRect,
    hidden: bool,
    alpha: f32,
    transform: NativeTransform,
    transform_size: NSSize,
    generation: u64,
}

struct HostState {
    mtm: MainThreadMarker,
    above: Retained<Container>,
    below: Retained<Container>,
    terminus: Retained<Terminus>,
    target: Retained<Target>,
    dispatch: Rc<Dispatch>,
    slots: HashMap<u64, Pooled>,
    order: Vec<u64>,
    last_order: Vec<u64>,
    created: Vec<u64>,
    kept: HashMap<EntityId, (Vec<u64>, u64)>,
    generation: u64,
    alpha: f32,
    ca_dirty: bool,
}

pub const CA_SYNC_NATIVE_HOST: u32 = 1 << 0;
pub const CA_SYNC_GLASS_LENS: u32 = 1 << 1;
pub const CA_SYNC_CARET: u32 = 1 << 2;

#[derive(Default)]
struct CaTransactionSync(HashMap<AnyWindowHandle, u32>);
impl Global for CaTransactionSync {}

/// Coordinates `CAMetalLayer.presentsWithTransaction` across independent macOS
/// NSView/CALayer hosts in the same window so turning one off never clobbers another.
pub fn set_ca_transaction_sync(window: &Window, mask: u32, active: bool, cx: &mut App) {
    let handle = window.window_handle();
    let entry = cx
        .default_global::<CaTransactionSync>()
        .0
        .entry(handle)
        .or_default();
    let was_active = *entry != 0;
    if active {
        *entry |= mask;
    } else {
        *entry &= !mask;
    }
    let is_active = *entry != 0;
    if is_active {
        window.set_presents_with_transaction(true);
    } else if was_active {
        window.set_presents_with_transaction(false);
    }
}

impl HostState {
    fn layer_view(&self, layer: NativeLayer) -> &NSView {
        match layer {
            NativeLayer::Above => &self.above,
            NativeLayer::Below => &self.below,
        }
    }
}

#[derive(Clone)]
pub struct NativeHost(Rc<RefCell<HostState>>);

#[derive(Default)]
struct Hosts(HashMap<AnyWindowHandle, NativeHost>);
impl Global for Hosts {}

impl NativeHost {
    pub fn get(window: &mut Window, cx: &mut App) -> Self {
        let handle = window.window_handle();
        if let Some(host) = cx
            .try_global::<Hosts>()
            .and_then(|hosts| hosts.0.get(&handle))
            .cloned()
        {
            return host;
        }
        let host = Self::new(window, cx);
        if cx.try_global::<Hosts>().is_none() {
            // The terminus retains GPUI's view, so an unreleased host keeps a closed window alive.
            cx.on_window_closed(|cx, closed| {
                cx.default_global::<Hosts>().0.retain(|handle, host| {
                    let open = handle.window_id() != closed;
                    if !open {
                        host.release();
                    }
                    open
                });
                if cx.has_global::<CaTransactionSync>() {
                    cx.global_mut::<CaTransactionSync>()
                        .0
                        .retain(|handle, _| handle.window_id() != closed);
                }
            })
            .detach();
        }
        cx.default_global::<Hosts>().0.insert(handle, host.clone());
        host
    }

    fn release(&self) {
        let Ok(mut state) = self.0.try_borrow_mut() else {
            return;
        };
        state.terminus.removeFromSuperview();
        state.above.removeFromSuperview();
        state.below.removeFromSuperview();
        state.dispatch.table.borrow_mut().clear();
        state.slots.clear();
    }

    fn new(window: &mut Window, cx: &mut App) -> Self {
        let mtm = MainThreadMarker::new().expect("gpui runs its windows on the main thread");
        let parent = gpui_view(window);
        adopt_key_path(&parent);

        let above = Container::new(mtm, parent.bounds(), false);
        above.autoresize();
        parent.addSubview(&above);

        // A sibling of GPUI's view, so `frame()`: a sidebar offsets GPUI's view.
        let below = Container::new(mtm, parent.frame(), false);
        below.autoresize();
        let content =
            unsafe { parent.superview() }.expect("gpui's view is always inside a content view");
        content.addSubview_positioned_relativeTo(&below, NSWindowOrderingMode::Below, None);

        let dispatch = Rc::new(Dispatch::default());
        let target = Target::new(mtm, dispatch.clone(), window.to_async(cx));
        let terminus = Terminus::new(mtm, parent.clone());
        above.addSubview(&terminus);

        if let Some(ns_window) = parent.window() {
            ns_window.setAutorecalculatesKeyViewLoop(false);
            if ns_window
                .contentView()
                .is_some_and(|view| ptr::eq(&*view, &*content))
            {
                adopt_hosted_accessibility(&content);
            }
        }

        Self(Rc::new(RefCell::new(HostState {
            mtm,
            above,
            below,
            terminus,
            target,
            dispatch,
            slots: HashMap::new(),
            order: Vec::new(),
            last_order: Vec::new(),
            created: Vec::new(),
            kept: HashMap::new(),
            generation: 1,
            alpha: 1.,
            ca_dirty: false,
        })))
    }

    pub fn place<V: Message + AsRef<NSView> + 'static>(
        &self,
        key: u64,
        layer: NativeLayer,
        bounds: Bounds<Pixels>,
        mask: Bounds<Pixels>,
        new: impl FnOnce(MainThreadMarker, &Target) -> Retained<V>,
    ) -> Retained<V> {
        self.place_in(key, layer, None, bounds, mask, new)
    }

    pub fn place_in<V: Message + AsRef<NSView> + 'static>(
        &self,
        key: u64,
        layer: NativeLayer,
        parent: Option<&NSView>,
        bounds: Bounds<Pixels>,
        mask: Bounds<Pixels>,
        new: impl FnOnce(MainThreadMarker, &Target) -> Retained<V>,
    ) -> Retained<V> {
        let view = self.place_between_frames(key, layer, parent, bounds, mask, new);
        self.0.borrow_mut().order.push(key);
        view
    }

    pub(crate) fn place_between_frames<V: Message + AsRef<NSView> + 'static>(
        &self,
        key: u64,
        layer: NativeLayer,
        parent: Option<&NSView>,
        bounds: Bounds<Pixels>,
        mask: Bounds<Pixels>,
        new: impl FnOnce(MainThreadMarker, &Target) -> Retained<V>,
    ) -> Retained<V> {
        let state = &mut *self.0.borrow_mut();
        let visible = bounds.intersect(&mask);
        let clip_frame = to_rect(visible);
        let view_frame = to_rect(bounds - visible.origin);
        let hidden = visible.is_empty();

        let rebuild = state.slots.get(&key).is_some_and(|slot| {
            slot.layer != layer
                || !slot.typed.is::<Retained<V>>()
                || slot.parent.as_deref() != parent
        });
        if rebuild {
            state.slots.remove(&key).unwrap().clip.removeFromSuperview();
            state.ca_dirty = true;
        }
        if !state.slots.contains_key(&key) {
            let clip = Container::new(state.mtm, clip_frame, true);
            let view = new(state.mtm, &state.target);
            clip.addSubview(view.as_ref());
            parent
                .unwrap_or_else(|| state.layer_view(layer))
                .addSubview(&clip);
            let pooled = Pooled {
                clip,
                view: view.as_ref().retain(),
                typed: Box::new(view),
                layer,
                parent: parent.map(Message::retain),
                clip_frame,
                view_frame: NSRect::ZERO,
                hidden: false,
                alpha: 1.,
                transform: NativeTransform::identity(),
                transform_size: clip_frame.size,
                generation: 0,
            };
            state.slots.insert(key, pooled);
            state.created.push(key);
            state.ca_dirty = true;
        }
        let mut slot_dirty = false;
        let slot = state.slots.get_mut(&key).expect("inserted above");

        // Diffed against the last write, not read back: `NSSlider` rounds its frame origin.
        if !rects_equal(slot.clip_frame, clip_frame) {
            // Core Animation invalidates `CALayer.transform` when `setFrame:` runs on a
            // transformed layer. Clear to identity before updating the frame and mark the
            // cached transform stale so `set_slot_transform` re-applies it cleanly.
            if !slot.transform.is_identity() {
                if let Some(layer) = slot.clip.layer() {
                    CATransaction::begin();
                    CATransaction::setDisableActions(true);
                    layer.setTransform(unsafe { CATransform3DIdentity });
                    CATransaction::commit();
                }
                slot.transform = NativeTransform::default();
            }
            slot.clip.setFrame(clip_frame);
            slot.clip_frame = clip_frame;
            slot_dirty = true;
        }
        if !rects_equal(slot.view_frame, view_frame) {
            slot.view.setFrame(view_frame);
            slot.view_frame = view_frame;
            slot_dirty = true;
        }
        if slot.hidden != hidden {
            slot.clip.setHidden(hidden);
            slot.hidden = hidden;
            slot_dirty = true;
        }
        if slot.alpha != state.alpha {
            slot.clip.setAlphaValue(state.alpha.into());
            slot.alpha = state.alpha;
            slot_dirty = true;
        }
        slot.generation = state.generation;

        let result = slot
            .typed
            .downcast_ref::<Retained<V>>()
            .expect("slot type was checked above")
            .clone();
        if slot_dirty {
            state.ca_dirty = true;
        }
        result
    }

    pub fn set_slot_opacity(&self, key: u64, opacity: f32) {
        let mut state = self.0.borrow_mut();
        let parent_alpha = state.alpha;
        let mut changed = false;
        if let Some(slot) = state.slots.get_mut(&key) {
            let effective = (parent_alpha * opacity).clamp(0.0, 1.0);
            if (slot.alpha - effective).abs() > f32::EPSILON {
                slot.clip.setAlphaValue(effective.into());
                slot.alpha = effective;
                changed = true;
            }
        }
        if changed {
            state.ca_dirty = true;
        }
    }

    pub fn set_slot_transform(&self, key: u64, transform: NativeTransform) {
        let mut state = self.0.borrow_mut();
        let mut changed = false;
        if let Some(slot) = state.slots.get_mut(&key) {
            let size = slot.clip_frame.size;
            if slot.transform == transform
                && (transform.is_identity() || slot.transform_size == size)
            {
                return;
            }
            slot.clip.setWantsLayer(true);
            if let Some(layer) = slot.clip.layer() {
                CATransaction::begin();
                CATransaction::setDisableActions(true);
                layer.setTransform(to_ca_transform_3d(transform, size));
                CATransaction::commit();
            }
            slot.transform = transform;
            slot.transform_size = size;
            changed = true;
        }
        if changed {
            state.ca_dirty = true;
        }
    }

    pub fn on_change(&self, key: u64, kind: ValueKind, handler: Option<NativeHandler>) {
        self.on_change_channel(key, key, kind, handler);
    }

    pub(crate) fn on_change_channel(
        &self,
        owner: u64,
        tag: u64,
        kind: ValueKind,
        handler: Option<NativeHandler>,
    ) {
        let dispatch = handler.map(|handler| -> NativeDispatch {
            Rc::new(move |value, window, cx| {
                if let Ok(value) = value.downcast::<NativeValue>() {
                    handler(*value, window, cx);
                }
            })
        });
        self.on_event_channel(owner, tag, kind.reader(), dispatch);
    }

    pub fn on_event(&self, key: u64, read: NativeRead, handler: Option<NativeDispatch>) {
        self.on_event_channel(key, key, read, handler);
    }

    pub fn on_event_channel(
        &self,
        owner: u64,
        tag: u64,
        read: NativeRead,
        handler: Option<NativeDispatch>,
    ) {
        let state = self.0.borrow();
        let mut table = state.dispatch.table.borrow_mut();
        match handler {
            Some(handler) => {
                table.insert(
                    tag,
                    Entry {
                        owner,
                        read,
                        handler,
                    },
                );
            }
            None => {
                table.remove(&tag);
            }
        }
    }

    pub(crate) fn placed(&self) -> usize {
        self.0.borrow().order.len()
    }

    pub(crate) fn alpha(&self) -> f32 {
        self.0.borrow().alpha
    }

    pub(crate) fn set_alpha(&self, alpha: f32) {
        self.0.borrow_mut().alpha = alpha;
    }

    /// A cached view that placed nothing replayed its last paint: its views stay placed.
    pub(crate) fn keep(&self, owner: EntityId, from: usize, fresh: bool) {
        let HostState {
            slots,
            order,
            kept,
            generation,
            ..
        } = &mut *self.0.borrow_mut();
        if fresh || order.len() > from {
            kept.insert(owner, (order[from..].to_vec(), *generation));
            return;
        }
        let Some((keys, seen)) = kept.get_mut(&owner) else {
            return;
        };
        *seen = *generation;
        for key in keys.iter() {
            if let Some(slot) = slots.get_mut(key) {
                slot.generation = *generation;
                order.push(*key);
            }
        }
    }

    pub fn commit(&self, window: &Window, cx: &mut App) {
        let ca_dirty = {
            let state = &mut *self.0.borrow_mut();
            let generation = state.generation;

            let mut retired = Vec::new();
            state.slots.retain(|key, slot| {
                let keep = slot.generation == generation;
                if !keep {
                    slot.clip.removeFromSuperview();
                    retired.push(*key);
                }
                keep
            });
            if !retired.is_empty() {
                state
                    .dispatch
                    .table
                    .borrow_mut()
                    .retain(|_, entry| !retired.contains(&entry.owner));
            }

            let created = std::mem::take(&mut state.created);
            let restacked = !created.is_empty() || state.order != state.last_order;
            if restacked {
                restack(state, &created);
            }

            state.kept.retain(|_, (_, seen)| *seen == generation);
            std::mem::swap(&mut state.order, &mut state.last_order);
            state.order.clear();
            state.generation += 1;

            std::mem::replace(&mut state.ca_dirty, false) || !retired.is_empty() || restacked
        };

        set_ca_transaction_sync(window, CA_SYNC_NATIVE_HOST, ca_dirty, cx);
    }
}

fn to_ca_transform_3d(transform: NativeTransform, size: NSSize) -> CATransform3D {
    let identity = unsafe { CATransform3DIdentity };
    if transform.is_identity() {
        return identity;
    }
    let cx = size.width * 0.5;
    let cy = size.height * 0.5;
    // Pivot around the view center without mutating AppKit's (0, 0) anchorPoint.
    let mut t = identity.translate(cx + transform.translate_x, cy + transform.translate_y, 0.0);
    if transform.rotate_radians != 0.0 {
        t = t.rotate(transform.rotate_radians, 0.0, 0.0, 1.0);
    }
    if transform.scale_x != 1.0 || transform.scale_y != 1.0 {
        t = t.scale(transform.scale_x, transform.scale_y, 1.0);
    }
    t.translate(-cx, -cy, 0.0)
}

fn restack(state: &HostState, created: &[u64]) {
    let new = |key: &u64| created.contains(key);
    let container = |key: &u64| -> &NSView {
        let slot = &state.slots[key];
        slot.parent
            .as_deref()
            .unwrap_or_else(|| state.layer_view(slot.layer))
    };
    let order = &state.order;
    let survivors = state
        .last_order
        .iter()
        .filter(|key| state.slots.contains_key(key) && !new(key));
    if survivors.eq(order.iter().filter(|key| !new(key))) {
        for (at, key) in order.iter().enumerate().filter(|(_, key)| new(key)) {
            let home = container(key);
            let sibling = |other: &u64| ptr::eq(container(other), home);
            let Some((edge, neighbour)) = anchor(order, at, sibling, new) else {
                continue;
            };
            let neighbour: &NSView = &state.slots[&neighbour].clip;
            home.addSubview_positioned_relativeTo(&state.slots[key].clip, edge, Some(neighbour));
        }
    } else {
        for key in order {
            container(key).addSubview_positioned_relativeTo(
                &state.slots[key].clip,
                NSWindowOrderingMode::Above,
                None,
            );
        }
    }

    fn links(order: &[u64]) -> impl Iterator<Item = (Option<u64>, Option<u64>)> + '_ {
        let keys = order.iter().copied().map(Some);
        iter::once(None)
            .chain(keys.clone())
            .zip(keys.chain(iter::once(None)))
    }
    let before: HashSet<_> = links(&state.last_order).collect();
    let fresh = |key: Option<u64>| key.is_some_and(|key| new(&key));
    let view = |key: Option<u64>| -> &NSView {
        key.map_or(&state.terminus, |key| &state.slots[&key].view)
    };
    for (from, to) in links(order) {
        if !before.contains(&(from, to)) || fresh(from) || fresh(to) {
            let next = (to.is_some() || !order.is_empty()).then(|| view(to));
            unsafe { view(from).setNextKeyView(next) };
        }
    }
}

fn anchor(
    order: &[u64],
    at: usize,
    sibling: impl Fn(&u64) -> bool,
    new: impl Fn(&u64) -> bool,
) -> Option<(NSWindowOrderingMode, u64)> {
    if let Some(below) = order[..at].iter().rev().find(|key| sibling(key)) {
        return Some((NSWindowOrderingMode::Above, *below));
    }
    let above = order[at + 1..]
        .iter()
        .find(|key| sibling(key) && !new(key))?;
    Some((NSWindowOrderingMode::Below, *above))
}

pub struct Slot<'a> {
    pub id: &'a GlobalElementId,
    pub key: u64,
    pub host: NativeHost,
    pub bounds: Bounds<Pixels>,
    pub mask: Bounds<Pixels>,
}

impl Slot<'_> {
    pub fn place<V: Message + AsRef<NSView> + 'static>(
        &self,
        layer: NativeLayer,
        new: impl FnOnce(MainThreadMarker, &Target) -> Retained<V>,
    ) -> Retained<V> {
        self.host
            .place(self.key, layer, self.bounds, self.mask, new)
    }

    pub fn on_change(&self, kind: ValueKind, handler: Option<NativeHandler>) {
        self.host.on_change(self.key, kind, handler);
    }

    pub fn on_event(&self, read: NativeRead, handler: Option<NativeDispatch>) {
        self.host.on_event(self.key, read, handler);
    }
}

macro_rules! hosted_element {
    ($ty:ty) => {
        impl gpui::Element for $ty {
            type RequestLayoutState = ();
            type PrepaintState = ();

            fn id(&self) -> Option<gpui::ElementId> {
                Some(self.id.clone())
            }

            fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
                None
            }

            fn request_layout(
                &mut self,
                _: Option<&gpui::GlobalElementId>,
                _: Option<&gpui::InspectorElementId>,
                window: &mut gpui::Window,
                cx: &mut gpui::App,
            ) -> (gpui::LayoutId, ()) {
                (window.request_layout(self.layout(), [], cx), ())
            }

            fn prepaint(
                &mut self,
                _: Option<&gpui::GlobalElementId>,
                _: Option<&gpui::InspectorElementId>,
                _: gpui::Bounds<gpui::Pixels>,
                _: &mut (),
                _: &mut gpui::Window,
                _: &mut gpui::App,
            ) {
            }

            fn paint(
                &mut self,
                id: Option<&gpui::GlobalElementId>,
                _: Option<&gpui::InspectorElementId>,
                bounds: gpui::Bounds<gpui::Pixels>,
                _: &mut (),
                _: &mut (),
                window: &mut gpui::Window,
                cx: &mut gpui::App,
            ) {
                let slot = $crate::bridge::host::Slot {
                    id: id.expect("native components always return an ElementId"),
                    key: $crate::bridge::host::element_key(id),
                    host: $crate::bridge::host::NativeHost::get(window, cx),
                    bounds,
                    mask: window.content_mask().bounds,
                };
                self.paint(slot, window, cx);
            }
        }

        impl gpui::IntoElement for $ty {
            type Element = Self;

            fn into_element(self) -> Self {
                self
            }
        }
    };
}
pub(crate) use hosted_element;
