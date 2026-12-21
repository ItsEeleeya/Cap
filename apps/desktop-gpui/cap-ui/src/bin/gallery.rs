use cap_ui::backdrop;
use cap_ui::theme::{
    self, AccentSource, Appearance, FontChoice, RgbaHex, Theme, ThemePreference, ThemePresetId,
};
use cap_ui::toolbar::{
    ToolbarItemKind, ToolbarItemSpec, ToolbarPlacement, ToolbarSpec, render_cap_toolbar,
};
use cap_ui::visual_platform::{self, LayoutDirection, RtlStyled, VisualPlatform};
use cap_ui::widgets::{self, ButtonVariant, WidgetContext, continuous};
use gpui::{
    AnyElement, App, AppContext as _, Bounds, Context, FontWeight, Hsla, InteractiveElement,
    IntoElement, ParentElement, Render, SharedString, StatefulInteractiveElement, Styled, Window,
    WindowBounds, WindowOptions, div, prelude::FluentBuilder, px, rgb, size,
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
        div()
            .id(id)
            .px(px(9.))
            .py(px(4.))
            .rounded(px(6.))
            .when(theme.platform.is_macos(), continuous)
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

    fn accent_swatch_card(label: &'static str, color: Hsla, theme: Theme) -> AnyElement {
        div()
            .flex_1()
            .min_w(px(96.))
            .p(px(8.))
            .rounded(px(10.))
            .when(theme.platform.is_macos(), continuous)
            .bg(theme.control_bg())
            .border_1()
            .border_color(theme.border())
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(
                div()
                    .w_full()
                    .h(px(28.))
                    .rounded(px(6.))
                    .when(theme.platform.is_macos(), continuous)
                    .bg(color)
                    .border_1()
                    .border_color(theme.border()),
            )
            .child(
                div()
                    .text_size(px(11.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme.text())
                    .child(label),
            )
            .into_any_element()
    }

    fn render_tuning_sidebar(&self, theme: Theme, cx: &Context<Self>) -> AnyElement {
        let state = theme::current_state(cx);
        let active_platform = visual_platform::visual_platform(cx);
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
                            .child("CapUI Workbench"),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(theme.text_muted())
                            .child("macOS · WinUI 3 · COSMIC"),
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
        let view_sw3 = cx.entity().clone();
        let view_sl1 = cx.entity().clone();
        let view_sl2 = cx.entity().clone();
        let view_seg1 = cx.entity().clone();
        let view_seg2 = cx.entity().clone();

        let platform_flavor = match wctx.platform {
            VisualPlatform::MacOs => {
                if wctx.solarium_glass {
                    "Solarium Glass (26+)"
                } else {
                    "Sequoia (Pre-26)"
                }
            }
            VisualPlatform::Windows => "Fluent 2 / WinUI 3",
            VisualPlatform::Linux => "COSMIC (libcosmic)",
        };

        let status_badge = format!(
            "{} · {} · {} · {} · {}",
            wctx.platform.label(),
            platform_flavor,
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
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(
                div()
                    .flex()
                    .flex_row_dir(dir)
                    .items_center()
                    .justify_between()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .text_size(px(19.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.text())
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
                            .px(px(11.))
                            .py(px(5.))
                            .rounded_full()
                            .when(theme.platform.is_macos(), continuous)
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
            .child(widgets::card(
                &wctx,
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .child(Self::section_header("1 · WINDOW CHROME & TOOLBAR", theme))
                    .child(widgets::window_caption_chrome(
                        "Cap — Recording Studio",
                        &wctx,
                    ))
                    .child(
                        div()
                            .rounded(px(10.))
                            .when(theme.platform.is_macos(), continuous)
                            .overflow_hidden()
                            .border_1()
                            .border_color(theme.border())
                            .child(toolbar_el),
                    ),
            ))
            .child(widgets::card(
                &wctx,
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(Self::section_header("2 · BUTTONS", theme))
                    .child(
                        div()
                            .flex()
                            .flex_row_dir(dir)
                            .flex_wrap()
                            .items_center()
                            .gap(px(10.))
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
                            .border_color(theme.border())
                            .flex()
                            .flex_row_dir(dir)
                            .flex_wrap()
                            .items_center()
                            .gap(px(10.))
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
                    .flex()
                    .flex_col()
                    .gap(px(12.))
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
                                    .gap(px(8.))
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
                                            .text_color(theme.text())
                                            .child("On (Camera)"),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row_dir(dir)
                                    .items_center()
                                    .gap(px(8.))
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
                                            .text_color(theme.text())
                                            .child("Off (Audio)"),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row_dir(dir)
                                    .items_center()
                                    .gap(px(8.))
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
                                            .text_color(theme.text())
                                            .child("Draggable"),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row_dir(dir)
                                    .items_center()
                                    .gap(px(8.))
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
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(Self::section_header("4 · SLIDERS (DRAG OR CLICK TRACK)", theme))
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
                                    .child(
                                        div()
                                            .text_color(theme.text())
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
                            .flex()
                            .flex_col()
                            .gap(px(6.))
                            .child(
                                div()
                                    .flex()
                                    .flex_row_dir(dir)
                                    .justify_between()
                                    .text_size(px(12.))
                                    .child(
                                        div()
                                            .text_color(theme.text())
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
                            .flex()
                            .flex_col()
                            .gap(px(6.))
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
                    .flex()
                    .flex_col()
                    .gap(px(12.))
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
                            .gap(px(16.))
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
                    .flex()
                    .flex_col()
                    .gap(px(14.))
                    .child(Self::section_header(
                        "6 · CARDS, TYPOGRAPHY & ACCENT SWATCHES",
                        theme,
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_row_dir(dir)
                            .flex_wrap()
                            .items_center()
                            .gap(px(14.))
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
                                            .text_color(theme.text())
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
                            .gap(px(8.))
                            .child(Self::accent_swatch_card("base", theme.accent.base, theme))
                            .child(Self::accent_swatch_card("ink", theme.accent.ink, theme))
                            .child(Self::accent_swatch_card("fill", theme.accent.fill, theme))
                            .child(Self::accent_swatch_card(
                                "soft_wash",
                                theme.accent.soft_wash,
                                theme,
                            ))
                            .child(Self::accent_swatch_card(
                                "focus_ring",
                                theme.accent.focus_ring,
                                theme,
                            )),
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

        let bounds = Bounds::centered(None, size(px(1120.), px(780.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(gpui::TitlebarOptions {
                title: Some("CapUI Tuning & Widget Gallery".into()),
                appears_transparent: true,
                ..Default::default()
            }),
            window_min_size: Some(size(px(780.), px(540.))),
            ..Default::default()
        };
        let _ = cx.open_window_sync(options, |_, cx| cx.new(|_| GalleryView::default()));
        cx.activate(true);
    });
}
