use gpui::{
    AnyElement, App, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px, rgba,
};

use crate::theme::{Appearance, Theme};
use crate::visual_platform::{RtlStyled, VisualPlatform, layout_direction, visual_platform};
use crate::widgets::continuous;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ToolbarPresentation {
    AppKit,
    CapGpui,
}

impl ToolbarPresentation {
    pub fn for_context(cx: &App) -> Self {
        if cfg!(target_os = "macos") && visual_platform(cx) == VisualPlatform::MacOs {
            Self::AppKit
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

    pub fn reconcile(
        &mut self,
        window: &Window,
        spec: &ToolbarSpec,
        cx: &App,
    ) -> ToolbarPresentation {
        let desired = ToolbarPresentation::for_context(cx);
        match (self.active_presentation, desired) {
            (Some(ToolbarPresentation::AppKit), ToolbarPresentation::CapGpui) => {
                self.backend.detach(window);
            }
            (Some(ToolbarPresentation::AppKit), ToolbarPresentation::AppKit) => {
                if self.last_spec.as_ref() != Some(spec) {
                    self.backend.sync(window, spec);
                }
            }
            (_, ToolbarPresentation::AppKit) => {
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
    let platform = visual_platform(cx);
    let is_macos = platform.is_macos();

    let item_radius = match platform {
        VisualPlatform::MacOs => {
            if theme.solarium_glass {
                px(999.)
            } else {
                px(6.)
            }
        }
        VisualPlatform::Windows => px(4.),
        VisualPlatform::Linux => px(999.),
    };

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
                        .px(px(11.))
                        .h(px(28.))
                        .rounded(item_radius)
                        .when(is_macos, continuous)
                        .border_1()
                        .border_color(if *prominent {
                            theme.accent.fill
                        } else {
                            theme.border()
                        })
                        .flex()
                        .items_center()
                        .text_size(px(12.))
                        .font_weight(FontWeight::MEDIUM)
                        .when(*prominent, |el| {
                            el.bg(theme.accent.fill).text_color(gpui::white())
                        })
                        .when(!*prominent, |el| {
                            el.bg(theme.control_bg()).text_color(theme.text())
                        })
                        .when(!*disabled, |el| {
                            let hover_bg = if *prominent {
                                theme.accent.fill_lit
                            } else {
                                theme.control_hover_bg()
                            };
                            el.cursor_pointer().hover(move |s| s.bg(hover_bg)).on_click(
                                move |_, window, cx| {
                                    on_action(&id, window, cx);
                                },
                            )
                        })
                        .when(*disabled, |el| el.opacity(0.45))
                        .child(label.clone())
                        .into_any_element(),
                    ToolbarItemKind::Toggle { label, active, .. } => div()
                        .id(SharedString::from(format!("toolbar-{id}")))
                        .px(px(11.))
                        .h(px(28.))
                        .rounded(item_radius)
                        .when(is_macos, continuous)
                        .border_1()
                        .border_color(if *active {
                            theme.accent.focus_ring
                        } else {
                            theme.border()
                        })
                        .flex()
                        .items_center()
                        .text_size(px(12.))
                        .font_weight(FontWeight::MEDIUM)
                        .cursor_pointer()
                        .bg(if *active {
                            theme.accent.soft_wash
                        } else {
                            theme.control_bg()
                        })
                        .text_color(if *active {
                            theme.accent.ink
                        } else {
                            theme.text()
                        })
                        .on_click(move |_, window, cx| {
                            on_action(&id, window, cx);
                        })
                        .child(label.clone())
                        .into_any_element(),
                    ToolbarItemKind::Segmented { options, selected } => {
                        let seg_outer_radius = match platform {
                            VisualPlatform::MacOs if theme.solarium_glass => px(999.),
                            VisualPlatform::MacOs => px(6.),
                            VisualPlatform::Windows => px(4.),
                            VisualPlatform::Linux => px(16.),
                        };
                        let seg_inner_radius = match platform {
                            VisualPlatform::MacOs if theme.solarium_glass => px(999.),
                            VisualPlatform::MacOs => px(4.),
                            VisualPlatform::Windows => px(3.),
                            VisualPlatform::Linux => px(13.),
                        };
                        div()
                            .flex()
                            .flex_row_dir(dir)
                            .gap(px(2.))
                            .p(px(2.))
                            .rounded(seg_outer_radius)
                            .when(is_macos, continuous)
                            .border_1()
                            .border_color(theme.border())
                            .bg(theme.track_bg())
                            .children(options.iter().enumerate().map(|(idx, label)| {
                                let is_selected = idx == *selected;
                                let seg_id = SharedString::from(format!("{id}:{idx}"));
                                let on_action = on_action.clone();
                                div()
                                    .id(SharedString::from(format!("toolbar-seg-{id}-{idx}")))
                                    .px(px(9.))
                                    .h(px(22.))
                                    .rounded(seg_inner_radius)
                                    .when(is_macos, continuous)
                                    .flex()
                                    .items_center()
                                    .text_size(px(12.))
                                    .font_weight(if is_selected {
                                        FontWeight::SEMIBOLD
                                    } else {
                                        FontWeight::MEDIUM
                                    })
                                    .cursor_pointer()
                                    .bg(if is_selected {
                                        if platform.is_macos() && theme.solarium_glass {
                                            match theme.appearance {
                                                Appearance::Light => rgba(0xFFFFFFDC).into(),
                                                Appearance::Dark => rgba(0xFFFFFF2A).into(),
                                            }
                                        } else {
                                            theme.accent.soft_wash
                                        }
                                    } else {
                                        gpui::transparent_black()
                                    })
                                    .text_color(if is_selected {
                                        if platform.is_macos() && theme.solarium_glass {
                                            theme.text()
                                        } else {
                                            theme.accent.ink
                                        }
                                    } else {
                                        theme.text_muted()
                                    })
                                    .on_click(move |_, window, cx| {
                                        on_action(&seg_id, window, cx);
                                    })
                                    .child(label.clone())
                            }))
                            .into_any_element()
                    }
                    ToolbarItemKind::FlexibleSpace => div().flex_1().into_any_element(),
                }
            })
            .collect()
    };

    let height = match platform {
        VisualPlatform::MacOs => px(42.),
        VisualPlatform::Windows => px(38.),
        VisualPlatform::Linux => px(44.),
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
        .bg(theme.card_bg())
        .border_b_1()
        .border_color(theme.border())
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
                            .text_color(theme.text())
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
    use crate::visual_platform::LayoutDirection;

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
    fn presentation_starts_unset() {
        let mut host = WindowToolbarHost::new(MockBackend::default());
        assert_eq!(host.presentation(), None);
        let _ = &mut host;
    }

    #[test]
    fn rtl_direction_flag_works() {
        assert!(LayoutDirection::Rtl.is_rtl());
        assert!(!LayoutDirection::Ltr.is_rtl());
    }
}
