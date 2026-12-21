use cap_ui::backdrop;
use cap_ui::theme::{
    self, AccentSource, Appearance, FontChoice, RgbaHex, Theme, ThemePreference, ThemePresetId,
};
use cap_ui::toolbar::{
    ToolbarItemKind, ToolbarItemSpec, ToolbarPlacement, ToolbarSpec, render_cap_toolbar,
};
use cap_ui::visual_platform::{self, LayoutDirection, LinuxDesktop, RtlStyled, VisualPlatform};
use cap_ui::widgets::{self, ButtonVariant, WidgetContext};
use gpui::{
    AnyElement, App, AppContext as _, Bounds, Context, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Render, SharedString, StatefulInteractiveElement, Styled, Window, WindowBounds,
    WindowOptions, div, prelude::FluentBuilder, px, rgb, size,
};

const ACCENT_SWATCHES: &[(&str, u32)] = &[
    ("Blue", 0x0A84FF),
    ("Purple", 0x8B5CF6),
    ("Rose", 0xF43F5E),
    ("Orange", 0xF97316),
    ("Emerald", 0x10B981),
    ("Amber", 0xF59E0B),
];

struct GalleryView {
    click_count: usize,
    toolbar_pinned: bool,
    toolbar_segment: usize,
    switch_a: bool,
    switch_b: bool,
    slider_volume: f32,
    slider_blur: f32,
    segmented_mode: usize,
    last_action: SharedString,
}

impl Default for GalleryView {
    fn default() -> Self {
        Self {
            click_count: 0,
            toolbar_pinned: true,
            toolbar_segment: 0,
            switch_a: true,
            switch_b: false,
            slider_volume: 0.68,
            slider_blur: 0.35,
            segmented_mode: 0,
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
        div()
            .id(id)
            .px(px(9.))
            .py(px(4.))
            .rounded(px(6.))
            .border_1()
            .border_color(if active {
                theme.accent.fill
            } else {
                theme.border()
            })
            .bg(if active {
                theme.accent.fill
            } else {
                theme.control_bg()
            })
            .text_size(px(11.))
            .font_weight(if active {
                FontWeight::SEMIBOLD
            } else {
                FontWeight::MEDIUM
            })
            .text_color(if active { gpui::white() } else { theme.text() })
            .cursor_pointer()
            .on_click(move |_, _, cx| on_click(cx))
            .child(label)
            .into_any_element()
    }

    fn render_tuning_sidebar(&self, theme: Theme, cx: &Context<Self>) -> AnyElement {
        let state = theme::current_state(cx);
        let active_platform = visual_platform::visual_platform(cx);
        let active_de = visual_platform::linux_desktop(cx);
        let active_dir = visual_platform::layout_direction(cx);
        let active_glass = visual_platform::solarium_glass(cx);

        let platform_row = div().flex().flex_row().flex_wrap().gap(px(5.)).children(
            VisualPlatform::ALL.iter().enumerate().map(|(i, plat)| {
                let p = *plat;
                Self::tune_chip(
                    ("gal-plat", i),
                    p.label(),
                    active_platform == p,
                    theme,
                    move |cx| {
                        #[cfg(feature = "cap-ui-tuning")]
                        visual_platform::set_visual_platform(Some(p), cx);
                        #[cfg(not(feature = "cap-ui-tuning"))]
                        let _ = (p, cx);
                    },
                )
            }),
        );

        let solarium_row = active_platform.is_macos().then(|| {
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(Self::section_header("MACOS SOLARIUM GLASS", theme))
                .child(div().flex().flex_row().gap(px(5.)).children([
                    Self::tune_chip(
                        ("gal-glass", 0),
                        "Liquid Glass (26+)",
                        active_glass,
                        theme,
                        |cx| {
                            #[cfg(feature = "cap-ui-tuning")]
                            visual_platform::set_solarium_glass(Some(true), cx);
                            #[cfg(not(feature = "cap-ui-tuning"))]
                            let _ = cx;
                        },
                    ),
                    Self::tune_chip(("gal-glass", 1), "Pre-26", !active_glass, theme, |cx| {
                        #[cfg(feature = "cap-ui-tuning")]
                        visual_platform::set_solarium_glass(Some(false), cx);
                        #[cfg(not(feature = "cap-ui-tuning"))]
                        let _ = cx;
                    }),
                ]))
        });

        let linux_row = active_platform.is_linux().then(|| {
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(Self::section_header("LINUX DESKTOP", theme))
                .child(div().flex().flex_row().flex_wrap().gap(px(5.)).children(
                    LinuxDesktop::ALL.iter().enumerate().map(|(i, de)| {
                        let d = *de;
                        Self::tune_chip(
                            ("gal-de", i),
                            d.label(),
                            active_de == d,
                            theme,
                            move |cx| {
                                #[cfg(feature = "cap-ui-tuning")]
                                visual_platform::set_linux_desktop(Some(d), cx);
                                #[cfg(not(feature = "cap-ui-tuning"))]
                                let _ = (d, cx);
                            },
                        )
                    }),
                ))
        });

        let dir_row = div().flex().flex_row().gap(px(5.)).children([
            Self::tune_chip(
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
            ),
            Self::tune_chip(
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
            ),
        ]);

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
                    .size(px(20.))
                    .rounded_full()
                    .bg(rgb(hex_val))
                    .border_2()
                    .border_color(if selected {
                        theme.text()
                    } else {
                        gpui::transparent_black()
                    })
                    .cursor_pointer()
                    .on_click(move |_, _, cx| {
                        theme::set_accent_source(AccentSource::Custom(RgbaHex(hex_val)), cx);
                    })
            }));

        let font_row = div().flex().flex_row().gap(px(5.)).children([
            Self::tune_chip(
                ("gal-font", 0),
                "System UI",
                state.font == FontChoice::System,
                theme,
                |cx| theme::set_font_choice(FontChoice::System, cx),
            ),
            Self::tune_chip(
                ("gal-font", 1),
                "Geist",
                state.font == FontChoice::Geist,
                theme,
                |cx| theme::set_font_choice(FontChoice::Geist, cx),
            ),
        ]);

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
            .id("tuning-sidebar")
            .w(px(280.))
            .h_full()
            .overflow_y_scroll()
            .bg(theme.sidebar_bg())
            .border_e_1(active_dir)
            .border_color(theme.border())
            .px(px(16.))
            .pt(px(38.))
            .pb(px(16.))
            .flex()
            .flex_col()
            .gap(px(14.))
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
                            .child("CapUI Tuning"),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(theme.text_muted())
                            .child("Live multi-platform widget gallery"),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(Self::section_header("PLATFORM", theme))
                    .child(platform_row),
            )
            .when_some(solarium_row, |el, row| el.child(row))
            .when_some(linux_row, |el, row| el.child(row))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(Self::section_header("LAYOUT DIRECTION", theme))
                    .child(dir_row),
            )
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
                    .child(Self::section_header("ACCENT COLOR", theme))
                    .child(accent_row),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(Self::section_header("FONT FAMILY", theme))
                    .child(font_row),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(Self::section_header("LIGHT THEME PRESET", theme))
                    .child(light_preset_row),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(Self::section_header("DARK THEME PRESET", theme))
                    .child(dark_preset_row),
            )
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
        let view_sl1 = cx.entity().clone();
        let view_sl2 = cx.entity().clone();
        let view_seg = cx.entity().clone();

        let status_badge = format!(
            "{} · {} · {} · {} · {}",
            wctx.platform.label(),
            if wctx.platform.is_macos() {
                if wctx.solarium_glass {
                    "Solarium Glass"
                } else {
                    "Pre-26"
                }
            } else if wctx.platform.is_linux() {
                wctx.linux_desktop.label()
            } else {
                "Fluent 2 / WinUI 3"
            },
            match theme.appearance {
                Appearance::Light => "Light",
                Appearance::Dark => "Dark",
            },
            theme.preset.label(),
            if dir.is_rtl() { "RTL" } else { "LTR" },
        );

        let stage = div()
            .id("gallery-stage")
            .flex_1()
            .h_full()
            .overflow_y_scroll()
            .px(px(24.))
            .pt(px(36.))
            .pb(px(28.))
            .flex()
            .flex_col()
            .gap(px(18.))
            .child(
                div()
                    .flex()
                    .flex_row_dir(dir)
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .text_size(px(18.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.text())
                                    .child("Widget Gallery"),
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
                            .px(px(10.))
                            .py(px(4.))
                            .rounded_full()
                            .bg(theme.accent.soft_wash)
                            .text_size(px(11.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme.accent.ink)
                            .child(format!(
                                "{} · clicks: {}",
                                self.last_action, self.click_count
                            )),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(Self::section_header("WINDOW CAPTION CHROME", theme))
                    .child(widgets::window_caption_chrome(
                        "Cap — Recording Studio",
                        &wctx,
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(Self::section_header("ADAPTIVE TOOLBAR", theme))
                    .child(
                        div()
                            .rounded(px(10.))
                            .overflow_hidden()
                            .border_1()
                            .border_color(theme.border())
                            .child(toolbar_el),
                    ),
            )
            .child(widgets::card(
                &wctx,
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(Self::section_header("BUTTONS", theme))
                    .child(
                        div()
                            .flex()
                            .flex_row_dir(dir)
                            .flex_wrap()
                            .items_center()
                            .gap(px(10.))
                            .child(widgets::button(
                                "btn-primary",
                                "Start Recording",
                                ButtonVariant::Primary,
                                &wctx,
                                move |_, cx| {
                                    view_btn1.update(cx, |this, cx| {
                                        this.click_count += 1;
                                        this.last_action = "Primary clicked".into();
                                        cx.notify();
                                    });
                                },
                            ))
                            .child(widgets::button(
                                "btn-secondary",
                                "Open Library",
                                ButtonVariant::Secondary,
                                &wctx,
                                move |_, cx| {
                                    view_btn2.update(cx, |this, cx| {
                                        this.click_count += 1;
                                        this.last_action = "Secondary clicked".into();
                                        cx.notify();
                                    });
                                },
                            ))
                            .child(widgets::button(
                                "btn-subtle",
                                "Preferences",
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
                                "Delete Clip",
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
                    ),
            ))
            .child(widgets::card(
                &wctx,
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(Self::section_header("SWITCHES & SEGMENTED CONTROLS", theme))
                    .child(
                        div()
                            .flex()
                            .flex_row_dir(dir)
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .flex_row_dir(dir)
                                    .items_center()
                                    .gap(px(16.))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_row_dir(dir)
                                            .items_center()
                                            .gap(px(8.))
                                            .child(widgets::switch(
                                                "sw-a",
                                                self.switch_a,
                                                &wctx,
                                                move |next, _, cx| {
                                                    view_sw1.update(cx, |this, cx| {
                                                        this.switch_a = next;
                                                        this.last_action =
                                                            format!("Switch A: {next}").into();
                                                        cx.notify();
                                                    });
                                                },
                                            ))
                                            .child(
                                                div()
                                                    .text_size(px(13.))
                                                    .text_color(theme.text())
                                                    .child("Camera Overlay"),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .flex_row_dir(dir)
                                            .items_center()
                                            .gap(px(8.))
                                            .child(widgets::switch(
                                                "sw-b",
                                                self.switch_b,
                                                &wctx,
                                                move |next, _, cx| {
                                                    view_sw2.update(cx, |this, cx| {
                                                        this.switch_b = next;
                                                        this.last_action =
                                                            format!("Switch B: {next}").into();
                                                        cx.notify();
                                                    });
                                                },
                                            ))
                                            .child(
                                                div()
                                                    .text_size(px(13.))
                                                    .text_color(theme.text())
                                                    .child("System Audio"),
                                            ),
                                    ),
                            )
                            .child(widgets::segmented_control(
                                "seg-mode",
                                &["Studio", "Instant", "Screenshot"],
                                self.segmented_mode,
                                &wctx,
                                move |idx, _, cx| {
                                    view_seg.update(cx, |this, cx| {
                                        this.segmented_mode = idx;
                                        this.last_action = format!("Segment #{idx}").into();
                                        cx.notify();
                                    });
                                },
                            )),
                    ),
            ))
            .child(widgets::card(
                &wctx,
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(Self::section_header("SLIDERS (DRAG OR CLICK TRACK)", theme))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.))
                            .child(
                                div()
                                    .flex()
                                    .flex_row_dir(dir)
                                    .justify_between()
                                    .text_size(px(12.))
                                    .child(div().text_color(theme.text()).child("Microphone Gain"))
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
                            .flex()
                            .flex_col()
                            .gap(px(6.))
                            .child(
                                div()
                                    .flex()
                                    .flex_row_dir(dir)
                                    .justify_between()
                                    .text_size(px(12.))
                                    .child(div().text_color(theme.text()).child("Background Blur"))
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
                    ),
            ))
            .child(widgets::card(
                &wctx,
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(Self::section_header("FOCUS RINGS & ACCENT INK", theme))
                    .child(
                        div()
                            .flex()
                            .flex_row_dir(dir)
                            .flex_wrap()
                            .items_center()
                            .gap(px(14.))
                            .child(widgets::focus_ring_preview("Focused Control", &wctx))
                            .child(
                                div()
                                    .px(px(12.))
                                    .py(px(6.))
                                    .rounded(px(8.))
                                    .bg(theme.accent.soft_wash)
                                    .text_size(px(12.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.accent.ink)
                                    .child("OKLab Contrast-Safe Accent Ink"),
                            ),
                    ),
            ));

        div()
            .relative()
            .size_full()
            .font_family(theme.font_family)
            .text_color(theme.text())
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

        let bounds = Bounds::centered(None, size(px(1080.), px(760.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(gpui::TitlebarOptions {
                title: Some("CapUI Tuning & Widget Gallery".into()),
                appears_transparent: true,
                ..Default::default()
            }),
            window_min_size: Some(size(px(760.), px(520.))),
            ..Default::default()
        };
        let _ = cx.open_window_sync(options, |_, cx| cx.new(|_| GalleryView::default()));
        cx.activate(true);
    });
}
