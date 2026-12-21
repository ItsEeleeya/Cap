use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, BoxShadow, ElementId, FontWeight, Hsla, InteractiveElement,
    IntoElement, MouseButton, ParentElement, Pixels, SharedString, StatefulInteractiveElement,
    Styled, Window, canvas, div, point, prelude::FluentBuilder, px, rgb, rgba,
};

use crate::theme::{Appearance, Theme};
use crate::visual_platform::{
    CaptionSide, LayoutDirection, LinuxDesktop, RtlStyled, VisualPlatform,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ButtonVariant {
    Primary,
    Secondary,
    Destructive,
}

pub struct WidgetContext {
    pub theme: Theme,
    pub platform: VisualPlatform,
    pub linux_desktop: LinuxDesktop,
    pub direction: LayoutDirection,
    pub solarium_glass: bool,
}

impl WidgetContext {
    pub fn from_window(window: &Window, cx: &App) -> Self {
        let theme = Theme::for_window(window, cx);
        Self {
            theme,
            platform: theme.platform,
            linux_desktop: crate::visual_platform::linux_desktop(cx),
            direction: crate::visual_platform::layout_direction(cx),
            solarium_glass: theme.solarium_glass,
        }
    }
}

fn drop_shadow(color: Hsla, offset_y: f32, blur: f32) -> BoxShadow {
    BoxShadow {
        color,
        offset: point(px(0.), px(offset_y)),
        blur_radius: px(blur),
        spread_radius: px(0.),
        inset: false,
    }
}

pub fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    variant: ButtonVariant,
    ctx: &WidgetContext,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    let theme = ctx.theme;
    let label = label.into();

    let (radius, height, pad_x) = match ctx.platform {
        VisualPlatform::MacOs => {
            if ctx.solarium_glass {
                (px(999.), px(30.), px(14.))
            } else {
                (px(7.), px(28.), px(12.))
            }
        }
        VisualPlatform::Windows => (px(4.), px(32.), px(14.)),
        VisualPlatform::Linux => match ctx.linux_desktop {
            LinuxDesktop::Cosmic => (px(999.), px(34.), px(16.)),
            _ => (px(8.), px(34.), px(14.)),
        },
    };

    let (bg, hover_bg, fg, border) = match variant {
        ButtonVariant::Primary => (
            theme.accent.fill,
            theme.accent.fill_lit,
            gpui::white(),
            theme.accent.fill,
        ),
        ButtonVariant::Secondary => {
            let border = match ctx.platform {
                VisualPlatform::MacOs if ctx.solarium_glass => match theme.appearance {
                    Appearance::Light => rgba(0xFFFFFFCC).into(),
                    Appearance::Dark => rgba(0xFFFFFF30).into(),
                },
                VisualPlatform::Windows => theme.border_strong(),
                _ => theme.border(),
            };
            (
                theme.control_bg(),
                theme.control_hover_bg(),
                theme.text(),
                border,
            )
        }
        ButtonVariant::Destructive => (
            theme.destructive(),
            Hsla {
                l: (theme.destructive().l + 0.05).min(0.95),
                ..theme.destructive()
            },
            gpui::white(),
            theme.destructive(),
        ),
    };

    let shadow = match (ctx.platform, variant) {
        (VisualPlatform::MacOs, _) if ctx.solarium_glass => vec![drop_shadow(
            match theme.appearance {
                Appearance::Light => rgba(0x00000014).into(),
                Appearance::Dark => rgba(0x00000048).into(),
            },
            1.,
            4.,
        )],
        (VisualPlatform::Windows, ButtonVariant::Secondary) => vec![drop_shadow(
            match theme.appearance {
                Appearance::Light => rgba(0x00000018).into(),
                Appearance::Dark => rgba(0x00000038).into(),
            },
            1.,
            0.,
        )],
        _ => Vec::new(),
    };

    div()
        .id(id)
        .h(height)
        .px(pad_x)
        .rounded(radius)
        .border_1()
        .border_color(border)
        .bg(bg)
        .when(!shadow.is_empty(), |el| el.shadow(shadow))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(fg)
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg))
        .on_click(move |_, window, cx| on_click(window, cx))
        .child(label)
        .into_any_element()
}

pub fn switch(
    id: impl Into<ElementId>,
    checked: bool,
    ctx: &WidgetContext,
    on_toggle: impl Fn(bool, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let theme = ctx.theme;
    let dir = ctx.direction;
    let is_rtl = dir.is_rtl();
    let thumb_end = if is_rtl { !checked } else { checked };

    match ctx.platform {
        VisualPlatform::MacOs => {
            let track_w = if ctx.solarium_glass { px(44.) } else { px(38.) };
            let track_h = if ctx.solarium_glass { px(24.) } else { px(22.) };
            let track_bg = if checked {
                theme.accent.fill
            } else {
                theme.track_bg()
            };

            let thumb = if ctx.solarium_glass {
                div()
                    .w(px(24.))
                    .h(px(18.))
                    .rounded_full()
                    .bg(match theme.appearance {
                        Appearance::Light => rgba(0xFFFFFFEB),
                        Appearance::Dark => rgba(0xFFFFFFD8),
                    })
                    .border_1()
                    .border_color(rgba(0xFFFFFFEE))
                    .shadow(vec![drop_shadow(rgba(0x0000002A).into(), 1., 4.)])
                    .into_any_element()
            } else {
                div()
                    .size(px(18.))
                    .rounded_full()
                    .bg(gpui::white())
                    .shadow(vec![drop_shadow(rgba(0x0000002E).into(), 1., 2.)])
                    .into_any_element()
            };

            div()
                .id(id)
                .w(track_w)
                .h(track_h)
                .px(px(2.))
                .rounded_full()
                .bg(track_bg)
                .border_1()
                .border_color(if checked {
                    theme.accent.fill
                } else {
                    theme.border()
                })
                .flex()
                .items_center()
                .when(thumb_end, |el| el.justify_end())
                .when(!thumb_end, |el| el.justify_start())
                .cursor_pointer()
                .on_click(move |_, window, cx| on_toggle(!checked, window, cx))
                .child(thumb)
                .into_any_element()
        }
        VisualPlatform::Windows => {
            let group_name = SharedString::from("winui-switch");
            let track_bg = if checked {
                theme.accent.fill
            } else {
                gpui::transparent_black()
            };
            let track_border = if checked {
                theme.accent.fill
            } else {
                theme.border_strong()
            };
            let thumb_bg = if checked {
                gpui::white()
            } else {
                theme.text_muted()
            };

            div()
                .id(id)
                .group(group_name.clone())
                .w(px(40.))
                .h(px(20.))
                .px(px(3.))
                .rounded_full()
                .bg(track_bg)
                .border_1()
                .border_color(track_border)
                .flex()
                .items_center()
                .when(thumb_end, |el| el.justify_end())
                .when(!thumb_end, |el| el.justify_start())
                .cursor_pointer()
                .on_click(move |_, window, cx| on_toggle(!checked, window, cx))
                .child(
                    div()
                        .size(px(12.))
                        .rounded_full()
                        .bg(thumb_bg)
                        .group_hover(group_name, |s| s.size(px(14.))),
                )
                .into_any_element()
        }
        VisualPlatform::Linux => {
            let track_bg = if checked {
                theme.accent.fill
            } else {
                theme.track_bg()
            };
            div()
                .id(id)
                .w(px(48.))
                .h(px(24.))
                .px(px(3.))
                .rounded_full()
                .bg(track_bg)
                .border_1()
                .border_color(if checked {
                    theme.accent.fill
                } else {
                    theme.border_strong()
                })
                .flex()
                .items_center()
                .when(thumb_end, |el| el.justify_end())
                .when(!thumb_end, |el| el.justify_start())
                .cursor_pointer()
                .on_click(move |_, window, cx| on_toggle(!checked, window, cx))
                .child(
                    div()
                        .size(px(18.))
                        .rounded_full()
                        .bg(gpui::white())
                        .border_1()
                        .border_color(rgba(0x0000001C)),
                )
                .into_any_element()
        }
    }
}

pub fn slider(
    id: impl Into<ElementId>,
    value: f32,
    ctx: &WidgetContext,
    on_change: impl Fn(f32, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let theme = ctx.theme;
    let clamped = value.clamp(0.0, 1.0);
    let is_rtl = ctx.direction.is_rtl();
    let visual_ratio = if is_rtl { 1.0 - clamped } else { clamped };
    let track_bounds: Rc<Cell<Option<Bounds<Pixels>>>> = Rc::new(Cell::new(None));
    let capture_bounds = track_bounds.clone();

    let (thumb_w, thumb_h) = match ctx.platform {
        VisualPlatform::MacOs if ctx.solarium_glass => (26.0_f32, 16.0_f32),
        VisualPlatform::MacOs => (18.0_f32, 18.0_f32),
        VisualPlatform::Windows => (20.0_f32, 20.0_f32),
        VisualPlatform::Linux => (20.0_f32, 20.0_f32),
    };

    let thumb: AnyElement = match ctx.platform {
        VisualPlatform::MacOs if ctx.solarium_glass => div()
            .w(px(thumb_w))
            .h(px(thumb_h))
            .rounded_full()
            .bg(match theme.appearance {
                Appearance::Light => rgba(0xFFFFFFEB),
                Appearance::Dark => rgba(0xFFFFFFD6),
            })
            .border_1()
            .border_color(rgba(0xFFFFFFF2))
            .shadow(vec![drop_shadow(rgba(0x0000002A).into(), 1., 4.)])
            .into_any_element(),
        VisualPlatform::MacOs => div()
            .size(px(thumb_w))
            .rounded_full()
            .bg(gpui::white())
            .border_1()
            .border_color(rgba(0x00000022))
            .shadow(vec![drop_shadow(rgba(0x00000028).into(), 1., 3.)])
            .into_any_element(),
        VisualPlatform::Windows => div()
            .size(px(thumb_w))
            .rounded_full()
            .bg(match theme.appearance {
                Appearance::Light => gpui::white(),
                Appearance::Dark => rgb(0x454545).into(),
            })
            .border_1()
            .border_color(theme.border_strong())
            .flex()
            .items_center()
            .justify_center()
            .child(div().size(px(12.)).rounded_full().bg(theme.accent.fill))
            .into_any_element(),
        VisualPlatform::Linux => div()
            .size(px(thumb_w))
            .rounded_full()
            .bg(gpui::white())
            .border_1()
            .border_color(theme.accent.fill)
            .shadow(vec![drop_shadow(rgba(0x0000001E).into(), 1., 2.)])
            .into_any_element(),
    };

    let fill_pct = gpui::relative(clamped);
    let thumb_left = gpui::relative(visual_ratio);

    div()
        .id(id)
        .relative()
        .w_full()
        .h(px(26.))
        .flex()
        .items_center()
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, move |event, window, cx| {
            let Some(bounds) = track_bounds.get() else {
                return;
            };
            let width = f32::from(bounds.size.width).max(1.0);
            let rel_x = (f32::from(event.position.x - bounds.origin.x) / width).clamp(0.0, 1.0);
            let next = if is_rtl { 1.0 - rel_x } else { rel_x };
            on_change(next, window, cx);
        })
        .child(
            canvas(
                move |bounds, _, _| {
                    capture_bounds.set(Some(bounds));
                },
                |_, (), _, _| {},
            )
            .absolute()
            .inset_0(),
        )
        .child(
            div()
                .relative()
                .w_full()
                .h(px(4.))
                .rounded_full()
                .bg(theme.track_bg())
                .overflow_hidden()
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .when(!is_rtl, |el| el.left_0())
                        .when(is_rtl, |el| el.right_0())
                        .w(fill_pct)
                        .rounded_full()
                        .bg(theme.accent.fill),
                ),
        )
        .child(
            div()
                .absolute()
                .left(thumb_left)
                .ml(px(-thumb_w * 0.5))
                .child(thumb),
        )
        .into_any_element()
}

pub fn segmented_control(
    id_prefix: &'static str,
    options: &[&'static str],
    selected: usize,
    ctx: &WidgetContext,
    on_select: impl Fn(usize, &mut Window, &mut App) + Clone + 'static,
) -> AnyElement {
    let theme = ctx.theme;
    let dir = ctx.direction;

    match ctx.platform {
        VisualPlatform::MacOs => {
            let outer_radius = if ctx.solarium_glass { px(999.) } else { px(8.) };
            let inner_radius = if ctx.solarium_glass { px(999.) } else { px(6.) };
            div()
                .flex()
                .flex_row_dir(dir)
                .gap(px(2.))
                .p(px(3.))
                .rounded(outer_radius)
                .bg(theme.track_bg())
                .border_1()
                .border_color(theme.border())
                .children(options.iter().enumerate().map(|(idx, label)| {
                    let is_selected = idx == selected;
                    let on_select = on_select.clone();
                    div()
                        .id((id_prefix, idx))
                        .px(px(12.))
                        .h(px(26.))
                        .rounded(inner_radius)
                        .flex()
                        .items_center()
                        .text_size(px(12.))
                        .font_weight(if is_selected {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::MEDIUM
                        })
                        .cursor_pointer()
                        .when(is_selected, |el| {
                            let bg = if ctx.solarium_glass {
                                match theme.appearance {
                                    Appearance::Light => rgba(0xFFFFFFEB).into(),
                                    Appearance::Dark => rgba(0xFFFFFF2E).into(),
                                }
                            } else {
                                theme.control_bg()
                            };
                            el.bg(bg)
                                .border_1()
                                .border_color(if ctx.solarium_glass {
                                    rgba(0xFFFFFF88).into()
                                } else {
                                    theme.border()
                                })
                                .shadow(vec![drop_shadow(rgba(0x00000018).into(), 1., 3.)])
                                .text_color(theme.text())
                        })
                        .when(!is_selected, |el| el.text_color(theme.text_muted()))
                        .on_click(move |_, window, cx| on_select(idx, window, cx))
                        .child(*label)
                }))
                .into_any_element()
        }
        VisualPlatform::Windows => div()
            .flex()
            .flex_row_dir(dir)
            .gap(px(4.))
            .p(px(2.))
            .rounded(px(4.))
            .bg(theme.control_bg())
            .border_1()
            .border_color(theme.border())
            .children(options.iter().enumerate().map(|(idx, label)| {
                let is_selected = idx == selected;
                let on_select = on_select.clone();
                div()
                    .id((id_prefix, idx))
                    .relative()
                    .px(px(12.))
                    .h(px(28.))
                    .rounded(px(3.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .text_size(px(12.))
                    .font_weight(if is_selected {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::NORMAL
                    })
                    .cursor_pointer()
                    .bg(if is_selected {
                        theme.control_hover_bg()
                    } else {
                        gpui::transparent_black()
                    })
                    .text_color(if is_selected {
                        theme.text()
                    } else {
                        theme.text_muted()
                    })
                    .on_click(move |_, window, cx| on_select(idx, window, cx))
                    .child(*label)
                    .when(is_selected, |el| {
                        el.child(
                            div()
                                .absolute()
                                .bottom_0()
                                .h(px(3.))
                                .w(px(18.))
                                .rounded_full()
                                .bg(theme.accent.fill),
                        )
                    })
            }))
            .into_any_element(),
        VisualPlatform::Linux => {
            let outer_radius = match ctx.linux_desktop {
                LinuxDesktop::Cosmic => px(999.),
                _ => px(8.),
            };
            let inner_radius = match ctx.linux_desktop {
                LinuxDesktop::Cosmic => px(999.),
                _ => px(6.),
            };
            div()
                .flex()
                .flex_row_dir(dir)
                .gap(px(2.))
                .p(px(3.))
                .rounded(outer_radius)
                .bg(theme.track_bg())
                .border_1()
                .border_color(theme.border_strong())
                .children(options.iter().enumerate().map(|(idx, label)| {
                    let is_selected = idx == selected;
                    let on_select = on_select.clone();
                    div()
                        .id((id_prefix, idx))
                        .px(px(12.))
                        .h(px(28.))
                        .rounded(inner_radius)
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
                            theme.accent.soft_wash
                        } else {
                            gpui::transparent_black()
                        })
                        .border_1()
                        .border_color(if is_selected {
                            theme.accent.focus_ring
                        } else {
                            gpui::transparent_black()
                        })
                        .text_color(if is_selected {
                            theme.accent.ink
                        } else {
                            theme.text_muted()
                        })
                        .on_click(move |_, window, cx| on_select(idx, window, cx))
                        .child(*label)
                }))
                .into_any_element()
        }
    }
}

pub fn card(ctx: &WidgetContext, content: impl IntoElement) -> AnyElement {
    let theme = ctx.theme;
    let radius = match ctx.platform {
        VisualPlatform::MacOs if ctx.solarium_glass => px(14.),
        VisualPlatform::MacOs => px(10.),
        VisualPlatform::Windows => px(8.),
        VisualPlatform::Linux => px(12.),
    };
    let border = match ctx.platform {
        VisualPlatform::MacOs if ctx.solarium_glass => match theme.appearance {
            Appearance::Light => rgba(0xFFFFFFB8).into(),
            Appearance::Dark => rgba(0xFFFFFF26).into(),
        },
        VisualPlatform::Linux => theme.border_strong(),
        _ => theme.border(),
    };

    div()
        .w_full()
        .p(px(14.))
        .rounded(radius)
        .bg(theme.card_bg())
        .border_1()
        .border_color(border)
        .when(ctx.platform.is_macos() && ctx.solarium_glass, |el| {
            el.shadow(vec![drop_shadow(
                match theme.appearance {
                    Appearance::Light => rgba(0x0000000E).into(),
                    Appearance::Dark => rgba(0x00000038).into(),
                },
                4.,
                16.,
            )])
        })
        .child(content)
        .into_any_element()
}

pub fn window_caption_chrome(title: &'static str, ctx: &WidgetContext) -> AnyElement {
    let theme = ctx.theme;
    let side = ctx.platform.caption_side(ctx.direction);

    let controls: AnyElement = match ctx.platform {
        VisualPlatform::MacOs => div()
            .flex()
            .flex_row_dir(ctx.direction)
            .items_center()
            .gap(px(8.))
            .px(px(12.))
            .child(
                div()
                    .size(px(12.))
                    .rounded_full()
                    .bg(rgb(0xFF5F57))
                    .border_1()
                    .border_color(rgba(0x00000022)),
            )
            .child(
                div()
                    .size(px(12.))
                    .rounded_full()
                    .bg(rgb(0xFEBC2E))
                    .border_1()
                    .border_color(rgba(0x00000022)),
            )
            .child(
                div()
                    .size(px(12.))
                    .rounded_full()
                    .bg(rgb(0x28C840))
                    .border_1()
                    .border_color(rgba(0x00000022)),
            )
            .into_any_element(),
        VisualPlatform::Windows => {
            let hover_neutral = theme.control_hover_bg();
            div()
                .flex()
                .flex_row_dir(ctx.direction)
                .items_center()
                .child(
                    div()
                        .w(px(46.))
                        .h(px(32.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(11.))
                        .text_color(theme.text())
                        .hover(move |s| s.bg(hover_neutral))
                        .child("─"),
                )
                .child(
                    div()
                        .w(px(46.))
                        .h(px(32.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(11.))
                        .text_color(theme.text())
                        .hover(move |s| s.bg(hover_neutral))
                        .child("□"),
                )
                .child(
                    div()
                        .w(px(46.))
                        .h(px(32.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(11.))
                        .text_color(theme.text())
                        .hover(|s| s.bg(rgb(0xC42B1C)).text_color(gpui::white()))
                        .child("✕"),
                )
                .into_any_element()
        }
        VisualPlatform::Linux => {
            let round = !matches!(ctx.linux_desktop, LinuxDesktop::Breeze);
            let hover_bg = theme.control_hover_bg();
            let make_btn = |glyph: &'static str| {
                div()
                    .size(px(24.))
                    .when(round, |el| el.rounded_full().bg(theme.track_bg()))
                    .when(!round, |el| el.rounded(px(4.)))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(10.))
                    .text_color(theme.text())
                    .hover(move |s| s.bg(hover_bg))
                    .child(glyph)
            };
            div()
                .flex()
                .flex_row_dir(ctx.direction)
                .items_center()
                .gap(px(6.))
                .px(px(10.))
                .child(make_btn("─"))
                .child(make_btn("□"))
                .child(make_btn("✕"))
                .into_any_element()
        }
    };

    let title_el = div()
        .px(px(12.))
        .text_size(px(12.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.text())
        .child(title);

    let bar = div()
        .w_full()
        .h(px(36.))
        .rounded(px(8.))
        .overflow_hidden()
        .bg(theme.card_bg())
        .border_1()
        .border_color(theme.border())
        .flex()
        .flex_row()
        .items_center()
        .justify_between();

    match side {
        CaptionSide::Leading => bar
            .child(controls)
            .child(title_el)
            .child(div().w(px(60.)))
            .into_any_element(),
        CaptionSide::Trailing => bar.child(title_el).child(controls).into_any_element(),
    }
}

pub fn focus_ring_preview(label: &'static str, ctx: &WidgetContext) -> AnyElement {
    let theme = ctx.theme;
    match ctx.platform {
        VisualPlatform::MacOs => div()
            .p(px(3.))
            .rounded(if ctx.solarium_glass { px(999.) } else { px(9.) })
            .bg(theme.accent.focus_ring)
            .child(
                div()
                    .px(px(14.))
                    .h(px(28.))
                    .rounded(if ctx.solarium_glass { px(999.) } else { px(6.) })
                    .bg(theme.control_bg())
                    .flex()
                    .items_center()
                    .text_size(px(12.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme.text())
                    .child(label),
            )
            .into_any_element(),
        VisualPlatform::Windows => {
            let outer_ring = match theme.appearance {
                Appearance::Light => rgb(0x18181B),
                Appearance::Dark => rgb(0xFFFFFF),
            };
            let inner_ring = match theme.appearance {
                Appearance::Light => rgb(0xFFFFFF),
                Appearance::Dark => rgb(0x18181B),
            };
            div()
                .p(px(2.))
                .rounded(px(6.))
                .bg(outer_ring)
                .child(
                    div().p(px(1.)).rounded(px(5.)).bg(inner_ring).child(
                        div()
                            .px(px(14.))
                            .h(px(28.))
                            .rounded(px(4.))
                            .bg(theme.control_bg())
                            .flex()
                            .items_center()
                            .text_size(px(12.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme.text())
                            .child(label),
                    ),
                )
                .into_any_element()
        }
        VisualPlatform::Linux => div()
            .p(px(2.))
            .rounded(px(10.))
            .border_2()
            .border_color(theme.accent.fill)
            .child(
                div()
                    .px(px(14.))
                    .h(px(28.))
                    .rounded(px(7.))
                    .bg(theme.control_bg())
                    .flex()
                    .items_center()
                    .text_size(px(12.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme.text())
                    .child(label),
            )
            .into_any_element(),
    }
}
