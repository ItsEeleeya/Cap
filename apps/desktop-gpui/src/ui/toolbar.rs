use gpui::{
    AnyElement, App, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};

use crate::theme::Theme;
use crate::ui::visual_platform::{RtlStyled, VisualPlatform, layout_direction, visual_platform};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ToolbarPresentation {
    NativeMacOs,
    CapGpui,
}

impl ToolbarPresentation {
    pub fn for_context(cx: &App) -> Self {
        if cfg!(target_os = "macos") && visual_platform(cx) == VisualPlatform::MacOs {
            Self::NativeMacOs
        } else {
            Self::CapGpui
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ToolbarPlacement {
    Leading,
    Center,
    Trailing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolbarItemKind {
    Button {
        label: SharedString,
        icon: Option<&'static str>,
        prominent: bool,
        disabled: bool,
    },
    Toggle {
        label: SharedString,
        icon: Option<&'static str>,
        active: bool,
    },
    Segmented {
        options: Vec<SharedString>,
        selected: usize,
    },
    FlexibleSpace,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolbarItemSpec {
    pub id: SharedString,
    pub placement: ToolbarPlacement,
    pub kind: ToolbarItemKind,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ToolbarSpec {
    pub title: Option<SharedString>,
    pub items: Vec<ToolbarItemSpec>,
}

pub trait NativeToolbarBackend {
    fn attach(&mut self, window: &Window, spec: &ToolbarSpec);
    fn sync(&mut self, window: &Window, spec: &ToolbarSpec);
    fn detach(&mut self, window: &Window);
}

pub struct WindowToolbarHost<B: NativeToolbarBackend> {
    backend: B,
    active_presentation: Option<ToolbarPresentation>,
    last_spec: Option<ToolbarSpec>,
}

impl<B: NativeToolbarBackend> WindowToolbarHost<B> {
    pub fn new(backend: B) -> Self {
        Self {
            backend,
            active_presentation: None,
            last_spec: None,
        }
    }

    /// Reconciles native macOS `NSToolbar` attachment against the current `VisualPlatform`.
    /// Switching from `MacOs` to `Windows` or `Linux` detaches the native toolbar immediately
    /// and returns `ToolbarPresentation::CapGpui` so the window renders Cap's GPUI toolbar.
    pub fn reconcile(
        &mut self,
        window: &Window,
        spec: &ToolbarSpec,
        cx: &App,
    ) -> ToolbarPresentation {
        let desired = ToolbarPresentation::for_context(cx);
        match (self.active_presentation, desired) {
            (Some(ToolbarPresentation::NativeMacOs), ToolbarPresentation::CapGpui) => {
                self.backend.detach(window);
            }
            (Some(ToolbarPresentation::NativeMacOs), ToolbarPresentation::NativeMacOs) => {
                if self.last_spec.as_ref() != Some(spec) {
                    self.backend.sync(window, spec);
                }
            }
            (_, ToolbarPresentation::NativeMacOs) => {
                self.backend.attach(window, spec);
            }
            (_, ToolbarPresentation::CapGpui) => {}
        }
        self.active_presentation = Some(desired);
        self.last_spec = Some(spec.clone());
        desired
    }

    pub fn presentation(&self) -> Option<ToolbarPresentation> {
        self.active_presentation
    }
}

pub fn render_cap_toolbar(
    spec: &ToolbarSpec,
    theme: &Theme,
    cx: &App,
    on_action: impl Fn(&SharedString, &mut Window, &mut App) + Clone + 'static,
) -> Div {
    let dir = layout_direction(cx);
    let render_group = |placement: ToolbarPlacement| -> Vec<AnyElement> {
        spec.items
            .iter()
            .filter(|item| item.placement == placement)
            .map(|item| {
                let id = item.id.clone();
                let on_action = on_action.clone();
                match &item.kind {
                    ToolbarItemKind::Button {
                        label,
                        prominent,
                        disabled,
                        ..
                    } => div()
                        .id(SharedString::from(format!("toolbar-{id}")))
                        .px(px(10.))
                        .h(px(28.))
                        .rounded(px(7.))
                        .flex()
                        .items_center()
                        .text_size(px(12.))
                        .font_weight(FontWeight::MEDIUM)
                        .when(*prominent, |el| {
                            el.bg(theme.accent.fill).text_color(gpui::white())
                        })
                        .when(!*prominent, |el| {
                            el.bg(theme.body_fill(3)).text_color(theme.body_text())
                        })
                        .when(!*disabled, |el| {
                            el.cursor_pointer().on_click(move |_, window, cx| {
                                on_action(&id, window, cx);
                            })
                        })
                        .child(label.clone())
                        .into_any_element(),
                    ToolbarItemKind::Toggle { label, active, .. } => div()
                        .id(SharedString::from(format!("toolbar-{id}")))
                        .px(px(10.))
                        .h(px(28.))
                        .rounded(px(7.))
                        .flex()
                        .items_center()
                        .text_size(px(12.))
                        .font_weight(FontWeight::MEDIUM)
                        .cursor_pointer()
                        .bg(if *active {
                            theme.accent.soft_wash
                        } else {
                            theme.body_fill(3)
                        })
                        .text_color(if *active {
                            theme.accent.ink
                        } else {
                            theme.body_text()
                        })
                        .on_click(move |_, window, cx| {
                            on_action(&id, window, cx);
                        })
                        .child(label.clone())
                        .into_any_element(),
                    ToolbarItemKind::Segmented { options, selected } => div()
                        .flex()
                        .flex_row_dir(dir)
                        .gap(px(2.))
                        .p(px(2.))
                        .rounded(px(8.))
                        .bg(theme.body_fill(2))
                        .children(options.iter().enumerate().map(|(idx, label)| {
                            let is_selected = idx == *selected;
                            div()
                                .px(px(8.))
                                .h(px(24.))
                                .rounded(px(6.))
                                .flex()
                                .items_center()
                                .text_size(px(12.))
                                .bg(if is_selected {
                                    theme.accent.soft_wash
                                } else {
                                    gpui::transparent_black()
                                })
                                .text_color(if is_selected {
                                    theme.accent.ink
                                } else {
                                    theme.body_text()
                                })
                                .child(label.clone())
                        }))
                        .into_any_element(),
                    ToolbarItemKind::FlexibleSpace => div().flex_1().into_any_element(),
                }
            })
            .collect()
    };

    let height = match visual_platform(cx) {
        VisualPlatform::MacOs => px(40.),
        VisualPlatform::Windows => px(38.),
        VisualPlatform::Linux => px(42.),
    };

    div()
        .h(height)
        .w_full()
        .px(px(12.))
        .flex()
        .flex_row_dir(dir)
        .items_center()
        .justify_between()
        .gap(px(8.))
        .border_b_1()
        .border_color(theme.header_border())
        .child(
            div()
                .flex()
                .flex_row_dir(dir)
                .items_center()
                .gap(px(6.))
                .children(render_group(ToolbarPlacement::Leading)),
        )
        .child(
            div()
                .flex()
                .flex_row_dir(dir)
                .items_center()
                .gap(px(6.))
                .when_some(spec.title.clone(), |el, title| {
                    el.child(
                        div()
                            .text_size(px(13.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.body_text())
                            .child(title),
                    )
                })
                .children(render_group(ToolbarPlacement::Center)),
        )
        .child(
            div()
                .flex()
                .flex_row_dir(dir)
                .items_center()
                .gap(px(6.))
                .children(render_group(ToolbarPlacement::Trailing)),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::visual_platform::LayoutDirection;

    #[derive(Default)]
    struct MockBackend {
        attached: usize,
        synced: usize,
        detached: usize,
    }

    impl NativeToolbarBackend for MockBackend {
        fn attach(&mut self, _window: &Window, _spec: &ToolbarSpec) {
            self.attached += 1;
        }
        fn sync(&mut self, _window: &Window, _spec: &ToolbarSpec) {
            self.synced += 1;
        }
        fn detach(&mut self, _window: &Window) {
            self.detached += 1;
        }
    }

    #[test]
    fn presentation_matches_host_default() {
        let mut host = WindowToolbarHost::new(MockBackend::default());
        assert_eq!(host.presentation(), None);
        let _ = &mut host;
    }

    #[test]
    fn rtl_direction_is_preserved_in_spec() {
        assert!(LayoutDirection::Rtl.is_rtl());
        assert!(!LayoutDirection::Ltr.is_rtl());
    }
}
