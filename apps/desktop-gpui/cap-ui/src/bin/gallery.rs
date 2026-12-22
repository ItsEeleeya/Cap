use std::time::Duration;

use cap_ui::backdrop;
use cap_ui::slider::Slider;
use cap_ui::style::{self, Density, StyleStyled};
use cap_ui::theme::{
    self, AccentSource, Appearance, ColorRole, FontChoice, RgbaHex, Theme, ThemePreference,
    ThemePresetId,
};
use cap_ui::toolbar::{
    ToolbarItemKind, ToolbarItemSpec, ToolbarPlacement, ToolbarSpec, render_cap_toolbar,
};
use cap_ui::visual_platform::{self, LayoutDirection, RtlStyled, VisualPlatform};
use cap_ui::widgets::{self, ButtonVariant, WidgetContext};
use gpui::{
    AnyElement, App, AppContext as _, Bounds, ClipboardItem, Context, FontWeight, Hsla,
    InteractiveElement, IntoElement, ParentElement, Render, SharedString,
    StatefulInteractiveElement, Styled, Window, WindowBounds, WindowOptions, div,
    prelude::FluentBuilder, px, rgb, size,
};

const ACCENT_SWATCHES: &[(&str, u32)] = &[
    ("Blue", 0x0A84FF),
    ("Purple", 0x8B5CF6),
    ("Rose", 0xF43F5E),
    ("Orange", 0xF97316),
    ("Emerald", 0x10B981),
    ("Amber", 0xF59E0B),
];

const SURFACE_SWATCHES_DARK: &[u32] = &[0x18181B, 0x0F172A, 0x1A1625, 0x141B18, 0x201A17];
const SURFACE_SWATCHES_LIGHT: &[u32] = &[0xF5F5F7, 0xF1F5F9, 0xF8F5FF, 0xF2FBF7, 0xFAF6EF];
const ROLE_SWATCHES: &[u32] = &[0x0A84FF, 0x8B5CF6, 0x17C964, 0xF5A524, 0xEF4444, 0x06B6D4];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EditorTab {
    Style,
    Colors,
}

struct GalleryView {
    editor_tab: EditorTab,
    copied_feedback: bool,
    click_count: usize,
    toolbar_pinned: bool,
    toolbar_segment: usize,
    switch_camera: bool,
    switch_audio: bool,
    switch_cursor: bool,
    slider_volume: f32,
    slider_blur: f32,
    segmented_mode: usize,
    segmented_quality: usize,
    last_action: SharedString,
}

impl Default for GalleryView {
    fn default() -> Self {
        Self {
            editor_tab: EditorTab::Style,
            copied_feedback: false,
            click_count: 0,
            toolbar_pinned: true,
            toolbar_segment: 0,
            switch_camera: true,
            switch_audio: false,
            switch_cursor: true,
            slider_volume: 0.68,
            slider_blur: 0.35,
            segmented_mode: 0,
            segmented_quality: 2,
            last_action: "Ready".into(),
        }
    }
}

impl GalleryView {
    fn section_header(label: &'static str, theme: Theme) -> AnyElement {
        div()
            .text_size(px(11.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(theme.text_muted())
            .child(label)
            .into_any_element()
    }

    fn tune_chip(
        id: (&'static str, usize),
        label: &'static str,
        active: bool,
        theme: Theme,
        on_click: impl Fn(&mut App) + 'static,
    ) -> AnyElement {
        let style = theme.style;
        div()
            .id(id)
            .px_sm(&style)
            .py_sm(&style)
            .rounded_sm_style(&style)
            .border_1()
            .border_color(if active {
                theme.colors.primary.base
            } else {
                theme.colors.divider
            })
            .bg(if active {
                theme.colors.primary.base
            } else {
                theme.colors.default.base
            })
            .text_size(px(11.))
            .font_weight(if active {
                FontWeight::SEMIBOLD
            } else {
                FontWeight::MEDIUM
            })
            .text_color(if active {
                theme.colors.primary.foreground
            } else {
                theme.colors.foreground
            })
            .cursor_pointer()
            .on_click(move |_, _, cx| on_click(cx))
            .child(label)
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn style_slider_row(
        id: &'static str,
        label: &'static str,
        value: f32,
        min: f32,
        max: f32,
        step: f32,
        unit: &'static str,
        pill_toggle: bool,
        theme: Theme,
        on_update: impl Fn(f32, &mut App) + Clone + 'static,
    ) -> AnyElement {
        let is_pill = pill_toggle && value >= 900.0;
        let display_val = if is_pill {
            "pill".to_string()
        } else if step < 0.25 {
            format!("{value:.2}{unit}")
        } else {
            format!("{value:.0}{unit}")
        };
        let clamped_frac = if is_pill {
            1.0
        } else {
            ((value - min) / (max - min).max(1e-4)).clamp(0.0, 1.0)
        };
        let dec_cb = on_update.clone();
        let inc_cb = on_update.clone();
        let pill_cb = on_update.clone();
        let slider_cb = on_update;
        let style = theme.style;

        div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(theme.colors.foreground)
                            .child(label),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(4.))
                            .when(pill_toggle, |el| {
                                el.child(
                                    div()
                                        .id(SharedString::from(format!("{id}-pill")))
                                        .px(px(5.))
                                        .py(px(1.))
                                        .rounded_sm_style(&style)
                                        .border_1()
                                        .border_color(if is_pill {
                                            theme.colors.primary.base
                                        } else {
                                            theme.colors.divider
                                        })
                                        .bg(if is_pill {
                                            theme.colors.primary.soft
                                        } else {
                                            theme.colors.default.base
                                        })
                                        .text_size(px(10.))
                                        .text_color(if is_pill {
                                            theme.accent.ink
                                        } else {
                                            theme.text_muted()
                                        })
                                        .cursor_pointer()
                                        .on_click(move |_, _, cx| {
                                            pill_cb(if is_pill { 8.0 } else { 999.0 }, cx);
                                        })
                                        .child("Pill"),
                                )
                            })
                            .child(
                                div()
                                    .id(SharedString::from(format!("{id}-dec")))
                                    .w(px(18.))
                                    .h(px(18.))
                                    .rounded_sm_style(&style)
                                    .bg(theme.colors.default.base)
                                    .border_1()
                                    .border_color(theme.colors.divider)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(11.))
                                    .text_color(theme.colors.foreground)
                                    .cursor_pointer()
                                    .on_click(move |_, _, cx| {
                                        let base = if is_pill { max } else { value };
                                        let next = ((base - step) / step).round() * step;
                                        dec_cb(next.clamp(min, max), cx);
                                    })
                                    .child("-"),
                            )
                            .child(
                                div()
                                    .min_w(px(36.))
                                    .text_size(px(10.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(theme.accent.ink)
                                    .child(display_val),
                            )
                            .child(
                                div()
                                    .id(SharedString::from(format!("{id}-inc")))
                                    .w(px(18.))
                                    .h(px(18.))
                                    .rounded_sm_style(&style)
                                    .bg(theme.colors.default.base)
                                    .border_1()
                                    .border_color(theme.colors.divider)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(11.))
                                    .text_color(theme.colors.foreground)
                                    .cursor_pointer()
                                    .on_click(move |_, _, cx| {
                                        let base = if is_pill { max } else { value };
                                        let next = ((base + step) / step).round() * step;
                                        inc_cb(next.clamp(min, max), cx);
                                    })
                                    .child("+"),
                            ),
                    ),
            )
            .child(
                Slider::simple(id, clamped_frac)
                    .flex()
                    .row_height(px(18.))
                    .track(px(4.), theme.track_bg())
                    .fill(theme.colors.primary.base)
                    .dark(theme.appearance.is_dark())
                    .solarium(false)
                    .thumb(px(12.), gpui::white(), Some(theme.colors.divider))
                    .on_change(move |frac, _, cx| {
                        let raw = min + *frac * (max - min);
                        let snapped = ((raw / step).round() * step).clamp(min, max);
                        slider_cb(snapped, cx);
                    }),
            )
            .into_any_element()
    }

    fn color_token_row(
        id_prefix: &'static str,
        label: &'static str,
        current: Hsla,
        swatches: &'static [u32],
        theme: Theme,
        on_pick: impl Fn(Option<Hsla>, &mut App) + Clone + 'static,
    ) -> AnyElement {
        let reset_cb = on_pick.clone();
        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(6.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.))
                    .child(
                        div()
                            .size(px(16.))
                            .rounded(px(4.))
                            .bg(current)
                            .border_1()
                            .border_color(theme.colors.divider),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(theme.colors.foreground)
                            .child(label),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(4.))
                    .children(swatches.iter().enumerate().map(|(i, hex)| {
                        let c: Hsla = rgb(*hex).into();
                        let cb = on_pick.clone();
                        div()
                            .id((id_prefix, i))
                            .size(px(14.))
                            .rounded_full()
                            .bg(c)
                            .border_1()
                            .border_color(theme.colors.divider)
                            .cursor_pointer()
                            .on_click(move |_, _, cx| cb(Some(c), cx))
                    }))
                    .child(
                        div()
                            .id((id_prefix, 99usize))
                            .px(px(4.))
                            .py(px(1.))
                            .rounded(px(4.))
                            .bg(theme.colors.default.base)
                            .border_1()
                            .border_color(theme.colors.divider)
                            .text_size(px(9.))
                            .text_color(theme.text_muted())
                            .cursor_pointer()
                            .on_click(move |_, _, cx| reset_cb(None, cx))
                            .child("auto"),
                    ),
            )
            .into_any_element()
    }

    fn role_swatch_card(label: &'static str, role: ColorRole, theme: Theme) -> AnyElement {
        let style = theme.style;
        div()
            .flex_1()
            .min_w(px(96.))
            .p_sm(&style)
            .rounded_field(&style)
            .bg(theme.colors.default.base)
            .border_1()
            .border_color(theme.colors.divider)
            .space_y_sm(&style)
            .child(
                div()
                    .w_full()
                    .h(px(26.))
                    .rounded_sm_style(&style)
                    .bg(role.base)
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(10.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(role.foreground)
                    .child(label),
            )
            .child(
                div()
                    .w_full()
                    .h(px(12.))
                    .rounded_sm_style(&style)
                    .bg(role.soft)
                    .border_1()
                    .border_color(theme.colors.divider),
            )
            .into_any_element()
    }

    fn render_style_tab(&self, theme: Theme) -> AnyElement {
        let state = theme::current_state;
        let _ = state;
        let s = theme.style;
        let active_platform = theme.platform;
        let active_glass = s.glass;

        let platform_row = div().flex().flex_row().flex_wrap().gap(px(5.)).children(
            VisualPlatform::ALL.iter().enumerate().map(|(i, plat)| {
                let p = *plat;
                let label = match p {
                    VisualPlatform::MacOs => "macOS",
                    VisualPlatform::Windows => "WinUI",
                    VisualPlatform::Linux => "COSMIC",
                };
                Self::tune_chip(
                    ("ed-plat", i),
                    label,
                    active_platform == p,
                    theme,
                    move |cx| {
                        #[cfg(feature = "cap-ui-tuning")]
                        visual_platform::set_visual_platform(Some(p), cx);
                        #[cfg(not(feature = "cap-ui-tuning"))]
                        style::set_style_override(
                            Some(style::StyleConfig::for_platform(p, p.is_macos())),
                            cx,
                        );
                    },
                )
            }),
        );

        let glass_row = active_platform.is_macos().then(|| {
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(Self::section_header("MACOS GLASS", theme))
                .child(div().flex().flex_row().gap(px(5.)).children([
                    Self::tune_chip(("ed-glass", 0), "Glass (26+)", active_glass, theme, |cx| {
                        #[cfg(feature = "cap-ui-tuning")]
                        visual_platform::set_solarium_glass(Some(true), cx);
                        #[cfg(not(feature = "cap-ui-tuning"))]
                        style::update_style(cx, |s| s.glass = true);
                    }),
                    Self::tune_chip(("ed-glass", 1), "No Glass", !active_glass, theme, |cx| {
                        #[cfg(feature = "cap-ui-tuning")]
                        visual_platform::set_solarium_glass(Some(false), cx);
                        #[cfg(not(feature = "cap-ui-tuning"))]
                        style::update_style(cx, |s| s.glass = false);
                    }),
                ]))
        });

        let density_row =
            div()
                .flex()
                .flex_row()
                .gap(px(5.))
                .children(Density::ALL.iter().enumerate().map(|(i, d)| {
                    let density = *d;
                    Self::tune_chip(
                        ("ed-density", i),
                        density.label(),
                        s.density == density,
                        theme,
                        move |cx| style::update_style(cx, |st| st.density = density),
                    )
                }));

        let corners_row = div().flex().flex_row().gap(px(5.)).children([
            Self::tune_chip(
                ("ed-corners", 0),
                "Continuous",
                s.continuous_corners,
                theme,
                |cx| style::update_style(cx, |st| st.continuous_corners = true),
            ),
            Self::tune_chip(
                ("ed-corners", 1),
                "Circular",
                !s.continuous_corners,
                theme,
                |cx| style::update_style(cx, |st| st.continuous_corners = false),
            ),
        ]);

        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(Self::section_header("PLATFORM PRESET", theme))
                    .child(platform_row),
            )
            .when_some(glass_row, |el, row| el.child(row))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(Self::section_header("DENSITY", theme))
                    .child(density_row),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(Self::section_header("CORNER CURVE", theme))
                    .child(corners_row),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .pt(px(4.))
                    .border_t_1()
                    .border_color(theme.colors.divider)
                    .child(Self::section_header("GEOMETRY & DEPTH", theme))
                    .child(Self::style_slider_row(
                        "sl-r-sel",
                        "radius_selector",
                        s.radius_selector,
                        0.0,
                        24.0,
                        1.0,
                        "px",
                        true,
                        theme,
                        |v, cx| style::update_style(cx, |st| st.radius_selector = v),
                    ))
                    .child(Self::style_slider_row(
                        "sl-r-fld",
                        "radius_field",
                        s.radius_field,
                        0.0,
                        20.0,
                        1.0,
                        "px",
                        false,
                        theme,
                        |v, cx| style::update_style(cx, |st| st.radius_field = v),
                    ))
                    .child(Self::style_slider_row(
                        "sl-r-box",
                        "radius_box",
                        s.radius_box,
                        0.0,
                        28.0,
                        1.0,
                        "px",
                        false,
                        theme,
                        |v, cx| style::update_style(cx, |st| st.radius_box = v),
                    ))
                    .child(Self::style_slider_row(
                        "sl-r-sm",
                        "radius_sm",
                        s.radius_sm,
                        0.0,
                        16.0,
                        1.0,
                        "px",
                        false,
                        theme,
                        |v, cx| style::update_style(cx, |st| st.radius_sm = v),
                    ))
                    .child(Self::style_slider_row(
                        "sl-r-lg",
                        "radius_lg",
                        s.radius_lg,
                        0.0,
                        32.0,
                        1.0,
                        "px",
                        false,
                        theme,
                        |v, cx| style::update_style(cx, |st| st.radius_lg = v),
                    ))
                    .child(Self::style_slider_row(
                        "sl-bw",
                        "border_width",
                        s.border_width,
                        0.0,
                        3.0,
                        0.5,
                        "px",
                        false,
                        theme,
                        |v, cx| style::update_style(cx, |st| st.border_width = v),
                    ))
                    .child(Self::style_slider_row(
                        "sl-depth",
                        "depth",
                        s.depth,
                        0.0,
                        1.0,
                        0.05,
                        "",
                        false,
                        theme,
                        |v, cx| style::update_style(cx, |st| st.depth = v),
                    )),
            )
            .into_any_element()
    }

    fn render_colors_tab(&self, theme: Theme, cx: &Context<Self>) -> AnyElement {
        let state = theme::current_state(cx);
        let appearance = theme.appearance;
        let colors = theme.colors;
        let surface_swatches = if appearance.is_dark() {
            SURFACE_SWATCHES_DARK
        } else {
            SURFACE_SWATCHES_LIGHT
        };

        let appearance_row = div().flex().flex_row().flex_wrap().gap(px(5.)).children(
            ThemePreference::ALL.iter().enumerate().map(|(i, pref)| {
                let p = *pref;
                Self::tune_chip(
                    ("gal-app", i),
                    p.label(),
                    state.preference == p,
                    theme,
                    move |cx| theme::set_preference(p, cx),
                )
            }),
        );

        let accent_row = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(6.))
            .child(Self::tune_chip(
                ("gal-acc", 0),
                "System",
                state.accent_source == AccentSource::System,
                theme,
                |cx| theme::set_accent_source(AccentSource::System, cx),
            ))
            .child(Self::tune_chip(
                ("gal-acc", 1),
                "Cap",
                state.accent_source == AccentSource::Cap,
                theme,
                |cx| theme::set_accent_source(AccentSource::Cap, cx),
            ))
            .children(ACCENT_SWATCHES.iter().enumerate().map(|(i, (_, hex))| {
                let hex_val = *hex;
                let selected = state.accent_source == AccentSource::Custom(RgbaHex(hex_val));
                div()
                    .id(("gal-swatch", i))
                    .size(px(18.))
                    .rounded_full()
                    .bg(rgb(hex_val))
                    .border_2()
                    .border_color(if selected {
                        theme.colors.foreground
                    } else {
                        gpui::transparent_black()
                    })
                    .cursor_pointer()
                    .on_click(move |_, _, cx| {
                        theme::set_accent_source(AccentSource::Custom(RgbaHex(hex_val)), cx);
                    })
            }));

        let light_preset_row = div().flex().flex_row().flex_wrap().gap(px(5.)).children(
            ThemePresetId::ALL.iter().enumerate().map(|(i, preset)| {
                let p = *preset;
                Self::tune_chip(
                    ("gal-lp", i),
                    p.label(),
                    state.light_preset == p,
                    theme,
                    move |cx| theme::set_light_preset(p, cx),
                )
            }),
        );

        let dark_preset_row = div().flex().flex_row().flex_wrap().gap(px(5.)).children(
            ThemePresetId::ALL.iter().enumerate().map(|(i, preset)| {
                let p = *preset;
                Self::tune_chip(
                    ("gal-dp", i),
                    p.label(),
                    state.dark_preset == p,
                    theme,
                    move |cx| theme::set_dark_preset(p, cx),
                )
            }),
        );

        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(Self::section_header("APPEARANCE", theme))
                    .child(appearance_row),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(Self::section_header("PRIMARY ACCENT", theme))
                    .child(accent_row),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(Self::section_header("LIGHT BACKDROP", theme))
                    .child(light_preset_row),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(Self::section_header("DARK BACKDROP", theme))
                    .child(dark_preset_row),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(7.))
                    .pt(px(6.))
                    .border_t_1()
                    .border_color(theme.colors.divider)
                    .child(Self::section_header("BACKGROUND & FOREGROUND", theme))
                    .child(Self::color_token_row(
                        "ct-bg",
                        "background",
                        colors.background,
                        surface_swatches,
                        theme,
                        move |c, cx| {
                            theme::update_color_overrides(appearance, cx, |o| o.background = c)
                        },
                    ))
                    .child(Self::color_token_row(
                        "ct-fg",
                        "foreground",
                        colors.foreground,
                        &[0x18181B, 0x3F3F46, 0xF4F4F5, 0xFFFFFF],
                        theme,
                        move |c, cx| {
                            theme::update_color_overrides(appearance, cx, |o| o.foreground = c)
                        },
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(7.))
                    .pt(px(6.))
                    .border_t_1()
                    .border_color(theme.colors.divider)
                    .child(Self::section_header("CONTENT SURFACES", theme))
                    .child(Self::color_token_row(
                        "ct-c1",
                        "content_primary",
                        colors.content_primary,
                        surface_swatches,
                        theme,
                        move |c, cx| {
                            theme::update_color_overrides(appearance, cx, |o| o.content_primary = c)
                        },
                    ))
                    .child(Self::color_token_row(
                        "ct-c2",
                        "content_secondary",
                        colors.content_secondary,
                        surface_swatches,
                        theme,
                        move |c, cx| {
                            theme::update_color_overrides(appearance, cx, |o| {
                                o.content_secondary = c
                            })
                        },
                    ))
                    .child(Self::color_token_row(
                        "ct-c3",
                        "content_tertiary",
                        colors.content_tertiary,
                        surface_swatches,
                        theme,
                        move |c, cx| {
                            theme::update_color_overrides(appearance, cx, |o| {
                                o.content_tertiary = c
                            })
                        },
                    ))
                    .child(Self::color_token_row(
                        "ct-c4",
                        "content_elevated",
                        colors.content_elevated,
                        surface_swatches,
                        theme,
                        move |c, cx| {
                            theme::update_color_overrides(appearance, cx, |o| {
                                o.content_elevated = c
                            })
                        },
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(7.))
                    .pt(px(6.))
                    .border_t_1()
                    .border_color(theme.colors.divider)
                    .child(Self::section_header("DIVIDER, FOCUS & ROLES", theme))
                    .child(Self::color_token_row(
                        "ct-div",
                        "divider",
                        colors.divider,
                        &[0x3F3F46, 0x71717A, 0xD4D4D8, 0x0A84FF],
                        theme,
                        move |c, cx| {
                            theme::update_color_overrides(appearance, cx, |o| o.divider = c)
                        },
                    ))
                    .child(Self::color_token_row(
                        "ct-foc",
                        "focus",
                        colors.focus,
                        ROLE_SWATCHES,
                        theme,
                        move |c, cx| theme::update_color_overrides(appearance, cx, |o| o.focus = c),
                    ))
                    .child(Self::color_token_row(
                        "ct-def",
                        "default",
                        colors.default.base,
                        surface_swatches,
                        theme,
                        move |c, cx| {
                            theme::update_color_overrides(appearance, cx, |o| o.default_base = c)
                        },
                    ))
                    .child(Self::color_token_row(
                        "ct-sec",
                        "secondary",
                        colors.secondary.base,
                        ROLE_SWATCHES,
                        theme,
                        move |c, cx| {
                            theme::update_color_overrides(appearance, cx, |o| o.secondary_base = c)
                        },
                    ))
                    .child(Self::color_token_row(
                        "ct-suc",
                        "success",
                        colors.success.base,
                        ROLE_SWATCHES,
                        theme,
                        move |c, cx| {
                            theme::update_color_overrides(appearance, cx, |o| o.success_base = c)
                        },
                    ))
                    .child(Self::color_token_row(
                        "ct-wrn",
                        "warning",
                        colors.warning.base,
                        ROLE_SWATCHES,
                        theme,
                        move |c, cx| {
                            theme::update_color_overrides(appearance, cx, |o| o.warning_base = c)
                        },
                    ))
                    .child(Self::color_token_row(
                        "ct-dng",
                        "danger",
                        colors.danger.base,
                        ROLE_SWATCHES,
                        theme,
                        move |c, cx| {
                            theme::update_color_overrides(appearance, cx, |o| o.danger_base = c)
                        },
                    )),
            )
            .into_any_element()
    }

    fn render_tuning_sidebar(&self, theme: Theme, cx: &Context<Self>) -> AnyElement {
        let state = theme::current_state(cx);
        let active_dir = visual_platform::layout_direction(cx);
        let style = theme.style;
        let view_tab_style = cx.entity().clone();
        let view_tab_colors = cx.entity().clone();
        let view_copy = cx.entity().clone();

        let dir_and_font = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .gap(px(5.))
            .child(Self::tune_chip(
                ("gal-dir", 0),
                "LTR",
                active_dir == LayoutDirection::Ltr,
                theme,
                |cx| {
                    #[cfg(feature = "cap-ui-tuning")]
                    visual_platform::set_layout_direction(Some(LayoutDirection::Ltr), cx);
                    #[cfg(not(feature = "cap-ui-tuning"))]
                    let _ = cx;
                },
            ))
            .child(Self::tune_chip(
                ("gal-dir", 1),
                "RTL",
                active_dir == LayoutDirection::Rtl,
                theme,
                |cx| {
                    #[cfg(feature = "cap-ui-tuning")]
                    visual_platform::set_layout_direction(Some(LayoutDirection::Rtl), cx);
                    #[cfg(not(feature = "cap-ui-tuning"))]
                    let _ = cx;
                },
            ))
            .child(Self::tune_chip(
                ("gal-font", 0),
                "System",
                state.font == FontChoice::System,
                theme,
                |cx| theme::set_font_choice(FontChoice::System, cx),
            ))
            .child(Self::tune_chip(
                ("gal-font", 1),
                "Geist",
                state.font == FontChoice::Geist,
                theme,
                |cx| theme::set_font_choice(FontChoice::Geist, cx),
            ));

        let tab_bar = div()
            .flex()
            .flex_row()
            .gap(px(4.))
            .p(px(3.))
            .rounded_field(&style)
            .bg(theme.colors.content_tertiary)
            .border_1()
            .border_color(theme.colors.divider)
            .child(
                div()
                    .id("ed-tab-style")
                    .flex_1()
                    .h(px(26.))
                    .rounded_sm_style(&style)
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(12.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .cursor_pointer()
                    .bg(if self.editor_tab == EditorTab::Style {
                        theme.colors.content_primary
                    } else {
                        gpui::transparent_black()
                    })
                    .text_color(if self.editor_tab == EditorTab::Style {
                        theme.colors.foreground
                    } else {
                        theme.text_muted()
                    })
                    .on_click(move |_, _, cx| {
                        view_tab_style.update(cx, |this, cx| {
                            this.editor_tab = EditorTab::Style;
                            cx.notify();
                        });
                    })
                    .child("Style"),
            )
            .child(
                div()
                    .id("ed-tab-colors")
                    .flex_1()
                    .h(px(26.))
                    .rounded_sm_style(&style)
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(12.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .cursor_pointer()
                    .bg(if self.editor_tab == EditorTab::Colors {
                        theme.colors.content_primary
                    } else {
                        gpui::transparent_black()
                    })
                    .text_color(if self.editor_tab == EditorTab::Colors {
                        theme.colors.foreground
                    } else {
                        theme.text_muted()
                    })
                    .on_click(move |_, _, cx| {
                        view_tab_colors.update(cx, |this, cx| {
                            this.editor_tab = EditorTab::Colors;
                            cx.notify();
                        });
                    })
                    .child("Colors"),
            );

        let copy_rust_btn = div()
            .id("ed-copy-rust")
            .w_full()
            .h(px(30.))
            .rounded_selector(&style)
            .bg(if self.copied_feedback {
                theme.colors.success.base
            } else {
                theme.colors.primary.base
            })
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(12.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(gpui::white())
            .cursor_pointer()
            .on_click(move |_, _, cx| {
                let exported = format!(
                    "{}\n\n{}",
                    theme.style.to_rust_literal(),
                    theme.colors.to_rust_literal()
                );
                cx.write_to_clipboard(ClipboardItem::new_string(exported));
                view_copy.update(cx, |this, cx| {
                    this.copied_feedback = true;
                    this.last_action = "Copied Rust theme literals".into();
                    cx.notify();
                    cx.spawn(async move |weak, cx| {
                        cx.background_executor()
                            .timer(Duration::from_millis(1800))
                            .await;
                        let _ = weak.update(cx, |this, cx| {
                            this.copied_feedback = false;
                            cx.notify();
                        });
                    })
                    .detach();
                });
            })
            .child(if self.copied_feedback {
                "Copied!"
            } else {
                "Copy Rust"
            });

        div()
            .id("tuning-sidebar")
            .w(px(300.))
            .h_full()
            .flex_shrink_0()
            .overflow_y_scroll()
            .bg(theme.sidebar_bg())
            .border_e_1(active_dir)
            .border_color(theme.border())
            .px(px(16.))
            .pt(px(38.))
            .pb(px(18.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_size(px(15.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text())
                            .child("CapUI Theme Editor"),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(theme.text_muted())
                            .child("StyleConfig × ColorTheme"),
                    ),
            )
            .child(tab_bar)
            .child(copy_rust_btn)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(Self::section_header("DIRECTION & FONT", theme))
                    .child(dir_and_font),
            )
            .child(match self.editor_tab {
                EditorTab::Style => self.render_style_tab(theme),
                EditorTab::Colors => self.render_colors_tab(theme, cx),
            })
            .child(
                div()
                    .pt(px(8.))
                    .border_t_1()
                    .border_color(theme.border())
                    .child(Self::tune_chip(
                        ("gal-reset", 0),
                        "Reset All Overrides",
                        false,
                        theme,
                        |cx| {
                            #[cfg(feature = "cap-ui-tuning")]
                            visual_platform::clear_overrides(cx);
                            style::reset_style(cx);
                            theme::reset_color_overrides(cx);
                            theme::set_preference(ThemePreference::System, cx);
                            theme::set_accent_source(AccentSource::System, cx);
                            theme::set_font_choice(FontChoice::System, cx);
                            theme::set_light_preset(ThemePresetId::CapDefault, cx);
                            theme::set_dark_preset(ThemePresetId::CapDefault, cx);
                        },
                    )),
            )
            .into_any_element()
    }
}

impl Render for GalleryView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let wctx = WidgetContext::from_window(window, cx);
        let theme = wctx.theme;
        let style = wctx.style;
        let colors = wctx.colors;
        let dir = wctx.direction;

        let toolbar_spec = ToolbarSpec {
            title: Some("Cap Studio".into()),
            items: vec![
                ToolbarItemSpec {
                    id: "sidebar".into(),
                    placement: ToolbarPlacement::Leading,
                    kind: ToolbarItemKind::Toggle {
                        label: "Pin".into(),
                        icon: None,
                        active: self.toolbar_pinned,
                    },
                },
                ToolbarItemSpec {
                    id: "view".into(),
                    placement: ToolbarPlacement::Center,
                    kind: ToolbarItemKind::Segmented {
                        options: vec!["Canvas".into(), "Timeline".into(), "Audio".into()],
                        selected: self.toolbar_segment,
                    },
                },
                ToolbarItemSpec {
                    id: "export".into(),
                    placement: ToolbarPlacement::Trailing,
                    kind: ToolbarItemKind::Button {
                        label: "Export".into(),
                        icon: None,
                        prominent: true,
                        disabled: false,
                    },
                },
            ],
        };

        let view = cx.entity().clone();
        let toolbar_el = render_cap_toolbar(&toolbar_spec, &theme, cx, move |action_id, _, cx| {
            let id_str = action_id.to_string();
            view.update(cx, |this, cx| {
                if id_str == "sidebar" {
                    this.toolbar_pinned = !this.toolbar_pinned;
                } else if let Some(idx_str) = id_str.strip_prefix("view:")
                    && let Ok(idx) = idx_str.parse::<usize>()
                {
                    this.toolbar_segment = idx;
                }
                this.last_action = SharedString::from(format!("Toolbar: {id_str}"));
                cx.notify();
            });
        });

        let view_btn1 = cx.entity().clone();
        let view_btn2 = cx.entity().clone();
        let view_btn_subtle = cx.entity().clone();
        let view_btn3 = cx.entity().clone();
        let view_sw1 = cx.entity().clone();
        let view_sw2 = cx.entity().clone();
        let view_sw3 = cx.entity().clone();
        let view_sl1 = cx.entity().clone();
        let view_sl2 = cx.entity().clone();
        let view_seg1 = cx.entity().clone();
        let view_seg2 = cx.entity().clone();

        let platform_flavor = match wctx.platform {
            VisualPlatform::MacOs => {
                if style.glass {
                    "Solarium Glass (26+)"
                } else {
                    "Pre-26 (No Glass)"
                }
            }
            VisualPlatform::Windows => "WinUI 3",
            VisualPlatform::Linux => "COSMIC",
        };

        let status_badge = format!(
            "{} · {} · {} · {} · {} · {}",
            wctx.platform.label(),
            platform_flavor,
            style.density.label(),
            match theme.appearance {
                Appearance::Light => "Light",
                Appearance::Dark => "Dark",
            },
            theme.preset.label(),
            if dir.is_rtl() { "RTL" } else { "LTR" },
        );

        let mode_labels = ["Studio", "Instant", "Screenshot"];
        let quality_labels = ["720p", "1080p", "1440p", "4K"];

        let stage = div()
            .id("gallery-stage")
            .flex_1()
            .h_full()
            .overflow_y_scroll()
            .px(px(26.))
            .pt(px(36.))
            .pb(px(32.))
            .space_y_md(&style)
            .child(
                div()
                    .flex()
                    .flex_row_dir(dir)
                    .items_center()
                    .justify_between()
                    .gap_md(&style)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .text_size(px(19.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(colors.foreground)
                                    .child("CapUI Widget Gallery"),
                            )
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(theme.text_muted())
                                    .child(status_badge),
                            ),
                    )
                    .child(
                        div()
                            .px_sm(&style)
                            .py_sm(&style)
                            .rounded_selector(&style)
                            .bg(colors.primary.soft)
                            .text_size(px(11.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme.accent.ink)
                            .child(format!(
                                "{} · clicks: {}",
                                self.last_action, self.click_count
                            )),
                    ),
            )
            .child(widgets::card(
                &wctx,
                div()
                    .space_y_sm(&style)
                    .child(Self::section_header("1 · WINDOW CHROME & TOOLBAR", theme))
                    .child(widgets::window_caption_chrome(
                        "Cap — Recording Studio",
                        &wctx,
                    ))
                    .child(
                        div()
                            .rounded_field(&style)
                            .overflow_hidden()
                            .border(px(style.border_width))
                            .border_color(colors.divider)
                            .child(toolbar_el),
                    ),
            ))
            .child(widgets::card(
                &wctx,
                div()
                    .space_y_md(&style)
                    .child(Self::section_header("2 · BUTTONS", theme))
                    .child(
                        div()
                            .flex()
                            .flex_row_dir(dir)
                            .flex_wrap()
                            .items_center()
                            .gap_sm(&style)
                            .child(widgets::button(
                                "btn-secondary",
                                "Standard",
                                ButtonVariant::Secondary,
                                &wctx,
                                move |_, cx| {
                                    view_btn2.update(cx, |this, cx| {
                                        this.click_count += 1;
                                        this.last_action = "Standard clicked".into();
                                        cx.notify();
                                    });
                                },
                            ))
                            .child(widgets::button(
                                "btn-primary",
                                "Accent",
                                ButtonVariant::Primary,
                                &wctx,
                                move |_, cx| {
                                    view_btn1.update(cx, |this, cx| {
                                        this.click_count += 1;
                                        this.last_action = "Accent clicked".into();
                                        cx.notify();
                                    });
                                },
                            ))
                            .child(widgets::button(
                                "btn-subtle",
                                "Subtle",
                                ButtonVariant::Subtle,
                                &wctx,
                                move |_, cx| {
                                    view_btn_subtle.update(cx, |this, cx| {
                                        this.click_count += 1;
                                        this.last_action = "Subtle clicked".into();
                                        cx.notify();
                                    });
                                },
                            ))
                            .child(widgets::button(
                                "btn-destructive",
                                "Destructive",
                                ButtonVariant::Destructive,
                                &wctx,
                                move |_, cx| {
                                    view_btn3.update(cx, |this, cx| {
                                        this.click_count += 1;
                                        this.last_action = "Destructive clicked".into();
                                        cx.notify();
                                    });
                                },
                            )),
                    )
                    .child(
                        div()
                            .pt(px(4.))
                            .border_t_1()
                            .border_color(colors.divider)
                            .flex()
                            .flex_row_dir(dir)
                            .flex_wrap()
                            .items_center()
                            .gap_sm(&style)
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(theme.text_muted())
                                    .child("Disabled:"),
                            )
                            .child(widgets::button_disabled(
                                "btn-dis-sec",
                                "Standard",
                                ButtonVariant::Secondary,
                                &wctx,
                            ))
                            .child(widgets::button_disabled(
                                "btn-dis-pri",
                                "Accent",
                                ButtonVariant::Primary,
                                &wctx,
                            ))
                            .child(widgets::button_disabled(
                                "btn-dis-des",
                                "Destructive",
                                ButtonVariant::Destructive,
                                &wctx,
                            )),
                    ),
            ))
            .child(widgets::card(
                &wctx,
                div()
                    .space_y_md(&style)
                    .child(
                        div()
                            .flex()
                            .flex_row_dir(dir)
                            .items_center()
                            .justify_between()
                            .child(Self::section_header("3 · SWITCHES (CLICK OR DRAG)", theme))
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(theme.accent.ink)
                                    .child(format!(
                                        "Camera: {} · Audio: {} · Cursor: {}",
                                        if self.switch_camera { "On" } else { "Off" },
                                        if self.switch_audio { "On" } else { "Off" },
                                        if self.switch_cursor { "On" } else { "Off" },
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row_dir(dir)
                            .flex_wrap()
                            .items_center()
                            .gap(px(20.))
                            .child(
                                div()
                                    .flex()
                                    .flex_row_dir(dir)
                                    .items_center()
                                    .gap_sm(&style)
                                    .child(widgets::switch(
                                        "sw-camera",
                                        self.switch_camera,
                                        &wctx,
                                        move |next, _, cx| {
                                            view_sw1.update(cx, |this, cx| {
                                                this.switch_camera = next;
                                                this.last_action =
                                                    format!("Camera: {next}").into();
                                                cx.notify();
                                            });
                                        },
                                    ))
                                    .child(
                                        div()
                                            .text_size(px(13.))
                                            .text_color(colors.foreground)
                                            .child("On (Camera)"),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row_dir(dir)
                                    .items_center()
                                    .gap_sm(&style)
                                    .child(widgets::switch(
                                        "sw-audio",
                                        self.switch_audio,
                                        &wctx,
                                        move |next, _, cx| {
                                            view_sw2.update(cx, |this, cx| {
                                                this.switch_audio = next;
                                                this.last_action =
                                                    format!("Audio: {next}").into();
                                                cx.notify();
                                            });
                                        },
                                    ))
                                    .child(
                                        div()
                                            .text_size(px(13.))
                                            .text_color(colors.foreground)
                                            .child("Off (Audio)"),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row_dir(dir)
                                    .items_center()
                                    .gap_sm(&style)
                                    .child(widgets::switch(
                                        "sw-cursor",
                                        self.switch_cursor,
                                        &wctx,
                                        move |next, _, cx| {
                                            view_sw3.update(cx, |this, cx| {
                                                this.switch_cursor = next;
                                                this.last_action =
                                                    format!("Cursor: {next}").into();
                                                cx.notify();
                                            });
                                        },
                                    ))
                                    .child(
                                        div()
                                            .text_size(px(13.))
                                            .text_color(colors.foreground)
                                            .child("Draggable"),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row_dir(dir)
                                    .items_center()
                                    .gap_sm(&style)
                                    .child(widgets::switch_disabled("sw-dis", true, &wctx))
                                    .child(
                                        div()
                                            .text_size(px(13.))
                                            .text_color(theme.text_muted())
                                            .child("Disabled"),
                                    ),
                            ),
                    ),
            ))
            .child(widgets::card(
                &wctx,
                div()
                    .space_y_md(&style)
                    .child(Self::section_header("4 · SLIDERS (DRAG OR CLICK TRACK)", theme))
                    .child(
                        div()
                            .space_y_sm(&style)
                            .child(
                                div()
                                    .flex()
                                    .flex_row_dir(dir)
                                    .justify_between()
                                    .text_size(px(12.))
                                    .child(
                                        div()
                                            .text_color(colors.foreground)
                                            .child("Continuous · Microphone Gain"),
                                    )
                                    .child(
                                        div()
                                            .text_color(theme.accent.ink)
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(format!(
                                                "{}%",
                                                (self.slider_volume * 100.0).round() as u32
                                            )),
                                    ),
                            )
                            .child(widgets::slider(
                                "slider-volume",
                                self.slider_volume,
                                &wctx,
                                move |next, _, cx| {
                                    view_sl1.update(cx, |this, cx| {
                                        this.slider_volume = next;
                                        this.last_action =
                                            format!("Gain: {}%", (next * 100.0).round() as u32)
                                                .into();
                                        cx.notify();
                                    });
                                },
                            )),
                    )
                    .child(
                        div()
                            .space_y_sm(&style)
                            .child(
                                div()
                                    .flex()
                                    .flex_row_dir(dir)
                                    .justify_between()
                                    .text_size(px(12.))
                                    .child(
                                        div()
                                            .text_color(colors.foreground)
                                            .child("Secondary · Background Blur"),
                                    )
                                    .child(
                                        div()
                                            .text_color(theme.accent.ink)
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(format!(
                                                "{}%",
                                                (self.slider_blur * 100.0).round() as u32
                                            )),
                                    ),
                            )
                            .child(widgets::slider(
                                "slider-blur",
                                self.slider_blur,
                                &wctx,
                                move |next, _, cx| {
                                    view_sl2.update(cx, |this, cx| {
                                        this.slider_blur = next;
                                        this.last_action =
                                            format!("Blur: {}%", (next * 100.0).round() as u32)
                                                .into();
                                        cx.notify();
                                    });
                                },
                            )),
                    )
                    .child(
                        div()
                            .space_y_sm(&style)
                            .child(
                                div()
                                    .flex()
                                    .flex_row_dir(dir)
                                    .justify_between()
                                    .text_size(px(12.))
                                    .child(div().text_color(theme.text_muted()).child("Disabled"))
                                    .child(div().text_color(theme.text_muted()).child("50%")),
                            )
                            .child(widgets::slider_disabled("slider-dis", 0.5, &wctx)),
                    ),
            ))
            .child(widgets::card(
                &wctx,
                div()
                    .space_y_md(&style)
                    .child(
                        div()
                            .flex()
                            .flex_row_dir(dir)
                            .items_center()
                            .justify_between()
                            .child(Self::section_header("5 · SEGMENTED CONTROLS", theme))
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(theme.accent.ink)
                                    .child(format!(
                                        "{} · {}",
                                        mode_labels[self.segmented_mode],
                                        quality_labels[self.segmented_quality],
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row_dir(dir)
                            .flex_wrap()
                            .items_center()
                            .gap_md(&style)
                            .child(widgets::segmented_control(
                                "seg-mode",
                                &mode_labels,
                                self.segmented_mode,
                                &wctx,
                                move |idx, _, cx| {
                                    view_seg1.update(cx, |this, cx| {
                                        this.segmented_mode = idx;
                                        this.last_action =
                                            format!("Mode: {}", mode_labels[idx]).into();
                                        cx.notify();
                                    });
                                },
                            ))
                            .child(widgets::segmented_control(
                                "seg-quality",
                                &quality_labels,
                                self.segmented_quality,
                                &wctx,
                                move |idx, _, cx| {
                                    view_seg2.update(cx, |this, cx| {
                                        this.segmented_quality = idx;
                                        this.last_action =
                                            format!("Quality: {}", quality_labels[idx]).into();
                                        cx.notify();
                                    });
                                },
                            )),
                    ),
            ))
            .child(widgets::card(
                &wctx,
                div()
                    .space_y_md(&style)
                    .child(Self::section_header(
                        "6 · FOCUS RING, TYPOGRAPHY & HEROUI COLOR ROLES",
                        theme,
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_row_dir(dir)
                            .flex_wrap()
                            .items_center()
                            .gap_md(&style)
                            .child(widgets::focus_ring_preview("Focus Ring Demo", &wctx))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.))
                                    .child(
                                        div()
                                            .text_size(px(15.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(colors.foreground)
                                            .child("Display & Heading — 15px Semibold"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(12.))
                                            .text_color(theme.text_muted())
                                            .child("Secondary caption copy — 12px Regular · OKLab contrast-safe accent ink"),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row_dir(dir)
                            .flex_wrap()
                            .gap_sm(&style)
                            .child(Self::role_swatch_card("default", colors.default, theme))
                            .child(Self::role_swatch_card("primary", colors.primary, theme))
                            .child(Self::role_swatch_card("secondary", colors.secondary, theme))
                            .child(Self::role_swatch_card("success", colors.success, theme))
                            .child(Self::role_swatch_card("warning", colors.warning, theme))
                            .child(Self::role_swatch_card("danger", colors.danger, theme)),
                    ),
            ));

        div()
            .relative()
            .size_full()
            .font_family(theme.font_family)
            .text_color(colors.foreground)
            .child(backdrop::backdrop_layer(&theme))
            .child(
                div()
                    .relative()
                    .size_full()
                    .flex()
                    .flex_row_dir(dir)
                    .child(self.render_tuning_sidebar(theme, cx))
                    .child(stage),
            )
    }
}

fn main() {
    let app = gpui_platform::application();
    app.run(|cx: &mut App| {
        theme::init(ThemePreference::System, cx);

        #[cfg(target_os = "macos")]
        {
            let (tx, rx) = flume::bounded::<()>(4);
            let _observer = cap_ui::platform::macos::appearance::subscribe_system_colors(tx);
            cx.spawn(async move |cx| {
                let _keep_observer = _observer;
                while rx.recv_async().await.is_ok() {
                    cx.update(|cx| {
                        backdrop::invalidate_system_tint(cx);
                        theme::refresh_system_colors(cx);
                    });
                }
            })
            .detach();
        }

        let bounds = Bounds::centered(None, size(px(1160.), px(800.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(gpui::TitlebarOptions {
                title: Some("CapUI Theme Editor & Widget Gallery".into()),
                appears_transparent: true,
                ..Default::default()
            }),
            window_min_size: Some(size(px(800.), px(560.))),
            ..Default::default()
        };
        let _ = cx.open_window_sync(options, |_, cx| cx.new(|_| GalleryView::default()));
        cx.activate(true);
    });
}
