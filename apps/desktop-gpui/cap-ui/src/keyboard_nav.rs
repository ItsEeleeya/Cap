use std::collections::HashSet;

use gpui::{
    App, BoxShadow, DispatchPhase, Global, InteractiveElement, IntoElement, MouseDownEvent, Styled,
    Window, WindowId, canvas, point, px, rgb,
};

pub const FOCUS_RING_ACCENT: u32 = 0x3b82f6;

#[derive(Default)]
struct KeyboardWindows(HashSet<WindowId>);

impl Global for KeyboardWindows {}

pub fn active(window: &Window, cx: &App) -> bool {
    cx.try_global::<KeyboardWindows>()
        .is_some_and(|windows| windows.0.contains(&window.window_handle().window_id()))
}

pub fn enter(window: &Window, cx: &mut App) -> bool {
    cx.default_global::<KeyboardWindows>()
        .0
        .insert(window.window_handle().window_id())
}

pub fn leave(window: &mut Window, cx: &mut App) {
    let id = window.window_handle().window_id();
    if cx.has_global::<KeyboardWindows>() && cx.global_mut::<KeyboardWindows>().0.remove(&id) {
        window.refresh();
    }
}

pub fn pointer_watcher() -> impl IntoElement {
    canvas(
        |_, _, _| (),
        |_, (), window, _| {
            window.on_mouse_event(|_: &MouseDownEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture {
                    leave(window, cx);
                }
            });
        },
    )
    .absolute()
    .inset_0()
}

pub fn ring<E: InteractiveElement>(element: E) -> E {
    element.focus_visible(|style| {
        style.shadow(vec![BoxShadow {
            color: rgb(FOCUS_RING_ACCENT).into(),
            offset: point(px(0.), px(0.)),
            blur_radius: px(0.),
            spread_radius: px(2.),
            inset: true,
        }])
    })
}
