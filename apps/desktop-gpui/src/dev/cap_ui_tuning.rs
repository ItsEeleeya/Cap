use gpui::{
    App, AppContext as _, Bounds, Context, Global, Hsla, InteractiveElement, IntoElement,
    ParentElement, Render, StatefulInteractiveElement, Styled, Window, WindowBounds, WindowHandle,
    WindowOptions, div, prelude::FluentBuilder, px, rgb, size,
};

use crate::store::AppTheme;
use crate::theme::{self, AccentSource, Appearance, FontChoice, RgbaHex, Theme, ThemePresetId};
use crate::ui::backdrop;
use crate::ui::visual_platform::{
    self, LayoutDirection, LinuxDesktop, VisualOverrides, VisualPlatform,
};

const ACCENT_SWATCHES: &[(&str, u32)] = &[
    ("Blue", 0x0A84FF),
    ("Purple", 0x8B5CF6),
    ("Rose", 0xF43F5E),
    ("Orange", 0xF97316),
    ("Emerald", 0x10B981),
    ("Amber", 0xF59E0B),
];

#[derive(Default)]
struct TuningWindowSlot(Option<WindowHandle<CapUiTuningWindow>>);
impl Global for TuningWindowSlot {}

pub fn open(cx: &mut App) {
    if let Some(handle) = cx.try_global::<TuningWindowSlot>().and_then(|s| s.0) {
        let activated = handle
            .update(cx, |_, window, _| {
                window.activate_window();
            })
            .is_ok();
        if activated {
            return;
        }
    }

    let bounds = Bounds::centered(None, size(px(460.), px(620.)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(gpui::TitlebarOptions {
            title: Some("CapUI Tuning".into()),
            appears_transparent: true,
            ..Default::default()
        }),
        window_min_size: Some(size(px(380.), px(460.))),
        ..Default::default()
    };

    if let Ok(handle) = cx.open_window_sync(options, |_, cx| cx.new(|_| CapUiTuningWindow)) {
        cx.set_global(TuningWindowSlot(Some(handle)));
    }
}

pub struct CapUiTuningWindow;

impl CapUiTuningWindow {
    fn section_label(label: &'static str, theme: Theme) -> impl IntoElement {
        div()
            .text_xs()
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .text_color(theme.settings_muted())
            .child(label)
    }

    fn pill_button(
        id: (&'static str, usize),
        label: &'static str,
        active: bool,
        theme: Theme,
        on_click: impl Fn(&mut App) + 'static,
    ) -> impl IntoElement {
        let bg = if active {
            theme.accent.fill
        } else {
            theme.settings_card_bg()
        };
        let fg = if active {
            Hsla::from(rgb(0xFFFFFF))
        } else {
            theme.settings_text()
        };
        div()
            .id(id)
            .px(px(10.))
            .py(px(5.))
            .rounded(px(7.))
            .border_1()
            .border_color(if active {
                theme.accent.fill
            } else {
                theme.settings_border()
            })
            .bg(bg)
            .text_xs()
            .font_weight(if active {
                gpui::FontWeight::SEMIBOLD
            } else {
                gpui::FontWeight::MEDIUM
            })
            .text_color(fg)
            .cursor_pointer()
            .on_click(move |_, _, cx| on_click(cx))
            .child(label)
    }
}

impl Render for CapUiTuningWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::for_window(window, cx, false);
        let state = theme::current_state(cx);
        let overrides = cx
            .try_global::<VisualOverrides>()
            .copied()
            .unwrap_or_default();
        let active_platform = visual_platform::visual_platform(cx);
        let is_dark = theme.appearance == Appearance::Dark;
        let current_preset = if is_dark {
            state.dark_preset
        } else {
            state.light_preset
        };

        let platform_row = div().flex().flex_row().flex_wrap().gap(px(6.)).children([
            Self::pill_button(
                ("tune-plat", 0),
                "Auto",
                overrides.platform.is_none(),
                theme,
                |cx| visual_platform::set_visual_platform(None, cx),
            )
            .into_any_element(),
            Self::pill_button(
                ("tune-plat", 1),
                "macOS",
                overrides.platform == Some(VisualPlatform::MacOs),
                theme,
                |cx| visual_platform::set_visual_platform(Some(VisualPlatform::MacOs), cx),
            )
            .into_any_element(),
            Self::pill_button(
                ("tune-plat", 2),
                "Windows",
                overrides.platform == Some(VisualPlatform::Windows),
                theme,
                |cx| visual_platform::set_visual_platform(Some(VisualPlatform::Windows), cx),
            )
            .into_any_element(),
            Self::pill_button(
                ("tune-plat", 3),
                "Linux",
                overrides.platform == Some(VisualPlatform::Linux),
                theme,
                |cx| visual_platform::set_visual_platform(Some(VisualPlatform::Linux), cx),
            )
            .into_any_element(),
        ]);

        let linux_row = active_platform.is_linux().then(|| {
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(Self::section_label("LINUX DESKTOP", theme))
                .child(
                    div().flex().flex_row().flex_wrap().gap(px(6.)).children([
                        Self::pill_button(
                            ("tune-de", 0),
                            "Auto",
                            overrides.linux_desktop.is_none(),
                            theme,
                            |cx| visual_platform::set_linux_desktop(None, cx),
                        )
                        .into_any_element(),
                        Self::pill_button(
                            ("tune-de", 1),
                            "Adwaita",
                            overrides.linux_desktop == Some(LinuxDesktop::Adwaita),
                            theme,
                            |cx| {
                                visual_platform::set_linux_desktop(Some(LinuxDesktop::Adwaita), cx)
                            },
                        )
                        .into_any_element(),
                        Self::pill_button(
                            ("tune-de", 2),
                            "Breeze",
                            overrides.linux_desktop == Some(LinuxDesktop::Breeze),
                            theme,
                            |cx| visual_platform::set_linux_desktop(Some(LinuxDesktop::Breeze), cx),
                        )
                        .into_any_element(),
                        Self::pill_button(
                            ("tune-de", 3),
                            "COSMIC",
                            overrides.linux_desktop == Some(LinuxDesktop::Cosmic),
                            theme,
                            |cx| visual_platform::set_linux_desktop(Some(LinuxDesktop::Cosmic), cx),
                        )
                        .into_any_element(),
                    ]),
                )
        });

        let dir_row = div().flex().flex_row().flex_wrap().gap(px(6.)).children([
            Self::pill_button(
                ("tune-dir", 0),
                "Auto",
                overrides.direction.is_none(),
                theme,
                |cx| {
                    visual_platform::set_layout_direction(None, cx);
                    cx.set_layout_direction(gpui::LayoutDirection::Ltr);
                },
            )
            .into_any_element(),
            Self::pill_button(
                ("tune-dir", 1),
                "LTR",
                overrides.direction == Some(LayoutDirection::Ltr),
                theme,
                |cx| {
                    visual_platform::set_layout_direction(Some(LayoutDirection::Ltr), cx);
                    cx.set_layout_direction(gpui::LayoutDirection::Ltr);
                },
            )
            .into_any_element(),
            Self::pill_button(
                ("tune-dir", 2),
                "RTL",
                overrides.direction == Some(LayoutDirection::Rtl),
                theme,
                |cx| {
                    visual_platform::set_layout_direction(Some(LayoutDirection::Rtl), cx);
                    cx.set_layout_direction(gpui::LayoutDirection::Rtl);
                },
            )
            .into_any_element(),
        ]);

        let appearance_row = div().flex().flex_row().flex_wrap().gap(px(6.)).children([
            Self::pill_button(
                ("tune-app", 0),
                "System",
                state.preference == AppTheme::System,
                theme,
                |cx| {
                    theme::set_preference(AppTheme::System, cx);
                    crate::app_windows::broadcast_theme(cx);
                },
            )
            .into_any_element(),
            Self::pill_button(
                ("tune-app", 1),
                "Light",
                state.preference == AppTheme::Light,
                theme,
                |cx| {
                    theme::set_preference(AppTheme::Light, cx);
                    crate::app_windows::broadcast_theme(cx);
                },
            )
            .into_any_element(),
            Self::pill_button(
                ("tune-app", 2),
                "Dark",
                state.preference == AppTheme::Dark,
                theme,
                |cx| {
                    theme::set_preference(AppTheme::Dark, cx);
                    crate::app_windows::broadcast_theme(cx);
                },
            )
            .into_any_element(),
        ]);

        let accent_row = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(6.))
            .child(Self::pill_button(
                ("tune-acc", 0),
                "System",
                state.accent_source == AccentSource::System,
                theme,
                |cx| {
                    theme::set_accent_source(AccentSource::System, cx);
                    crate::app_windows::broadcast_theme(cx);
                },
            ))
            .child(Self::pill_button(
                ("tune-acc", 1),
                "Cap",
                state.accent_source == AccentSource::Cap,
                theme,
                |cx| {
                    theme::set_accent_source(AccentSource::Cap, cx);
                    crate::app_windows::broadcast_theme(cx);
                },
            ))
            .children(ACCENT_SWATCHES.iter().enumerate().map(|(i, (_, hex))| {
                let selected = state.accent_source == AccentSource::Custom(RgbaHex(*hex));
                let hex_val = *hex;
                div()
                    .id(("tune-swatch", i))
                    .size(px(22.))
                    .rounded_full()
                    .bg(rgb(hex_val))
                    .border_2()
                    .border_color(if selected {
                        theme.settings_text()
                    } else {
                        gpui::transparent_black()
                    })
                    .cursor_pointer()
                    .on_click(move |_, _, cx| {
                        theme::set_accent_source(AccentSource::Custom(RgbaHex(hex_val)), cx);
                        crate::app_windows::broadcast_theme(cx);
                    })
            }));

        let font_row = div().flex().flex_row().flex_wrap().gap(px(6.)).children([
            Self::pill_button(
                ("tune-font", 0),
                "System UI",
                state.font == FontChoice::System,
                theme,
                |cx| {
                    theme::set_font_choice(FontChoice::System, cx);
                    crate::app_windows::broadcast_theme(cx);
                },
            )
            .into_any_element(),
            Self::pill_button(
                ("tune-font", 1),
                "Geist",
                state.font == FontChoice::Geist,
                theme,
                |cx| {
                    theme::set_font_choice(FontChoice::Geist, cx);
                    crate::app_windows::broadcast_theme(cx);
                },
            )
            .into_any_element(),
        ]);

        let preset_row = div().flex().flex_row().flex_wrap().gap(px(6.)).children(
            ThemePresetId::ALL.iter().enumerate().map(|(i, preset)| {
                let p = *preset;
                Self::pill_button(
                    ("tune-preset", i),
                    p.label(),
                    current_preset == p,
                    theme,
                    move |cx| {
                        if is_dark {
                            theme::set_dark_preset(p, cx);
                        } else {
                            theme::set_light_preset(p, cx);
                        }
                        crate::app_windows::broadcast_theme(cx);
                    },
                )
            }),
        );

        let footer = div()
            .flex()
            .flex_row()
            .justify_between()
            .pt(px(8.))
            .border_t_1()
            .border_color(theme.settings_border())
            .child(Self::pill_button(
                ("tune-action", 0),
                "Open Settings",
                false,
                theme,
                |cx| {
                    crate::app_windows::open_settings(crate::settings_window::Page::Appearance, cx);
                },
            ))
            .child(Self::pill_button(
                ("tune-action", 1),
                "Reset Overrides",
                false,
                theme,
                |cx| {
                    visual_platform::clear_overrides(cx);
                    cx.set_layout_direction(gpui::LayoutDirection::Ltr);
                    theme::set_accent_source(AccentSource::System, cx);
                    theme::set_font_choice(FontChoice::System, cx);
                    theme::set_light_preset(ThemePresetId::CapDefault, cx);
                    theme::set_dark_preset(ThemePresetId::CapDefault, cx);
                    crate::app_windows::broadcast_theme(cx);
                },
            ));

        div()
            .relative()
            .size_full()
            .bg(theme.shell_bg())
            .text_color(theme.settings_text())
            .font_family(state.font.family_name(active_platform))
            .child(backdrop::backdrop_layer(&theme))
            .child(
                div()
                    .relative()
                    .size_full()
                    .flex()
                    .flex_col()
                    .gap(px(14.))
                    .px(px(18.))
                    .pt(px(40.))
                    .pb(px(16.))
                    .child(
                        div()
                            .text_base()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child("CapUI Tuning"),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.))
                            .child(Self::section_label("VISUAL PLATFORM", theme))
                            .child(platform_row),
                    )
                    .when_some(linux_row, |this, row| this.child(row))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.))
                            .child(Self::section_label("LAYOUT DIRECTION", theme))
                            .child(dir_row),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.))
                            .child(Self::section_label("APPEARANCE", theme))
                            .child(appearance_row),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.))
                            .child(Self::section_label("ACCENT COLOR", theme))
                            .child(accent_row),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.))
                            .child(Self::section_label("FONT FAMILY", theme))
                            .child(font_row),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.))
                            .child(Self::section_label("WINDOW BACKDROP PRESET", theme))
                            .child(preset_row),
                    )
                    .child(div().flex_1())
                    .child(footer),
            )
    }
}
