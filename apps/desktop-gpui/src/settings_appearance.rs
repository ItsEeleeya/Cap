use gpui::{
    AnyElement, App, Hsla, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px, rgb,
};

use crate::store::AppTheme;
use crate::theme::{self, AccentSource, Appearance, FontChoice, RgbaHex, Theme, ThemePresetId};
use crate::ui::visual_platform::{self, LinuxDesktop, VisualPlatform};

const ACCENT_PRESETS: &[(&str, u32)] = &[
    ("Blue", 0x0A84FF),
    ("Purple", 0x8B5CF6),
    ("Rose", 0xF43F5E),
    ("Orange", 0xF97316),
    ("Emerald", 0x10B981),
    ("Amber", 0xF59E0B),
];

fn save_theme_preference(preference: AppTheme, cx: &mut App) {
    theme::set_preference(preference, cx);
    crate::app_windows::broadcast_theme(cx);
}

fn section(
    title: &'static str,
    subtitle: &'static str,
    theme: Theme,
    body: impl IntoElement,
) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .text_sm()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme.settings_text())
                        .child(title),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.settings_muted())
                        .child(subtitle),
                ),
        )
        .child(body)
        .into_any_element()
}

fn mode_card(
    id: (&'static str, usize),
    label: &'static str,
    preference: AppTheme,
    active: bool,
    theme: Theme,
    preview_bg: u32,
    preview_sidebar: u32,
    preview_accent: Hsla,
) -> AnyElement {
    div()
        .id(id)
        .flex_1()
        .flex()
        .flex_col()
        .gap(px(8.))
        .p(px(10.))
        .rounded(px(10.))
        .border_1()
        .border_color(if active {
            theme.accent.fill
        } else {
            theme.settings_border()
        })
        .bg(if active {
            theme.settings_fill()
        } else {
            theme.settings_card_bg()
        })
        .cursor_pointer()
        .on_click(move |_, _, cx| save_theme_preference(preference, cx))
        .child(
            div()
                .h(px(58.))
                .w_full()
                .rounded(px(7.))
                .overflow_hidden()
                .border_1()
                .border_color(theme.settings_border())
                .bg(rgb(preview_bg))
                .flex()
                .flex_row()
                .child(
                    div()
                        .w(px(34.))
                        .h_full()
                        .bg(rgb(preview_sidebar))
                        .p(px(6.))
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(div().h(px(5.)).w_full().rounded(px(2.)).bg(preview_accent))
                        .child(
                            div()
                                .h(px(4.))
                                .w(px(18.))
                                .rounded(px(2.))
                                .bg(theme.settings_border()),
                        ),
                )
                .child(
                    div()
                        .flex_1()
                        .p(px(8.))
                        .flex()
                        .flex_col()
                        .gap(px(5.))
                        .child(
                            div()
                                .h(px(6.))
                                .w(px(48.))
                                .rounded(px(3.))
                                .bg(theme.settings_border()),
                        )
                        .child(
                            div()
                                .h(px(14.))
                                .w_full()
                                .rounded(px(4.))
                                .bg(rgb(preview_sidebar)),
                        ),
                ),
        )
        .child(
            div()
                .text_xs()
                .font_weight(if active {
                    gpui::FontWeight::SEMIBOLD
                } else {
                    gpui::FontWeight::MEDIUM
                })
                .text_color(if active {
                    theme.settings_text()
                } else {
                    theme.settings_muted()
                })
                .child(label),
        )
        .into_any_element()
}

fn chip(
    id: (&'static str, usize),
    label: &'static str,
    active: bool,
    theme: Theme,
    on_click: impl Fn(&mut App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .px(px(12.))
        .py(px(6.))
        .rounded(px(8.))
        .border_1()
        .border_color(if active {
            theme.accent.fill
        } else {
            theme.settings_border()
        })
        .bg(if active {
            theme.accent.fill
        } else {
            theme.settings_card_bg()
        })
        .text_xs()
        .font_weight(if active {
            gpui::FontWeight::SEMIBOLD
        } else {
            gpui::FontWeight::MEDIUM
        })
        .text_color(if active {
            Hsla::from(rgb(0xFFFFFF))
        } else {
            theme.settings_text()
        })
        .cursor_pointer()
        .on_click(move |_, _, cx| on_click(cx))
        .child(label)
        .into_any_element()
}

pub fn render_appearance_page(theme: Theme, cx: &App) -> Vec<AnyElement> {
    let state = theme::current_state(cx);
    let platform = visual_platform::visual_platform(cx);
    let is_dark = theme.appearance == Appearance::Dark;
    let current_preset = if is_dark {
        state.dark_preset
    } else {
        state.light_preset
    };
    let platform_caption = match platform {
        VisualPlatform::MacOs => "macOS AppKit shell",
        VisualPlatform::Windows => "Windows WinUI 3 shell",
        VisualPlatform::Linux => match visual_platform::linux_desktop(cx) {
            LinuxDesktop::Adwaita => "Linux Adwaita shell",
            LinuxDesktop::Breeze => "Linux KDE Breeze shell",
            LinuxDesktop::Cosmic => "Linux COSMIC shell",
            LinuxDesktop::Generic => "Linux shell",
        },
    };

    let mode_cards = div().flex().flex_row().gap(px(10.)).children([
        mode_card(
            ("app-mode", 0),
            "System",
            AppTheme::System,
            state.preference == AppTheme::System,
            theme,
            if is_dark { 0x1C1C1E } else { 0xF5F5F7 },
            if is_dark { 0x262629 } else { 0xE8E8ED },
            theme.accent.fill,
        ),
        mode_card(
            ("app-mode", 1),
            "Light",
            AppTheme::Light,
            state.preference == AppTheme::Light,
            theme,
            0xF5F5F7,
            0xE8E8ED,
            theme.accent.fill,
        ),
        mode_card(
            ("app-mode", 2),
            "Dark",
            AppTheme::Dark,
            state.preference == AppTheme::Dark,
            theme,
            0x18181B,
            0x232327,
            theme.accent.fill,
        ),
    ]);

    let accent_picker = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(8.))
        .child(chip(
            ("app-accent", 0),
            "System",
            state.accent_source == AccentSource::System,
            theme,
            |cx| {
                theme::set_accent_source(AccentSource::System, cx);
                crate::app_windows::broadcast_theme(cx);
            },
        ))
        .child(chip(
            ("app-accent", 1),
            "Cap Blue",
            state.accent_source == AccentSource::Cap,
            theme,
            |cx| {
                theme::set_accent_source(AccentSource::Cap, cx);
                crate::app_windows::broadcast_theme(cx);
            },
        ))
        .children(ACCENT_PRESETS.iter().enumerate().map(|(i, (_, hex))| {
            let hex_val = *hex;
            let active = state.accent_source == AccentSource::Custom(RgbaHex(hex_val));
            div()
                .id(("app-swatch", i))
                .size(px(24.))
                .rounded_full()
                .bg(rgb(hex_val))
                .border_2()
                .border_color(if active {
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

    let font_picker = div().flex().flex_row().gap(px(8.)).children([
        chip(
            ("app-font", 0),
            "System UI",
            state.font == FontChoice::System,
            theme,
            |cx| {
                theme::set_font_choice(FontChoice::System, cx);
                crate::app_windows::broadcast_theme(cx);
            },
        ),
        chip(
            ("app-font", 1),
            "Geist",
            state.font == FontChoice::Geist,
            theme,
            |cx| {
                theme::set_font_choice(FontChoice::Geist, cx);
                crate::app_windows::broadcast_theme(cx);
            },
        ),
    ]);

    let backdrop_picker = div().flex().flex_row().flex_wrap().gap(px(8.)).children(
        ThemePresetId::ALL.iter().enumerate().map(|(i, preset)| {
            let p = *preset;
            chip(
                ("app-preset", i),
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

    vec![
        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_lg()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(theme.settings_text())
                    .child("Appearance"),
            )
            .child(
                div()
                    .px(px(8.))
                    .py(px(3.))
                    .rounded(px(6.))
                    .bg(theme.settings_card_bg())
                    .border_1()
                    .border_color(theme.settings_border())
                    .text_xs()
                    .text_color(theme.settings_muted())
                    .child(platform_caption),
            )
            .into_any_element(),
        section(
            "Theme Mode",
            "Follow your operating system appearance or lock Cap to Light or Dark.",
            theme,
            mode_cards,
        ),
        section(
            "Accent Color",
            "Match your system accent color or choose a custom highlight across all windows.",
            theme,
            accent_picker,
        ),
        section(
            "Interface Font",
            "Choose between the native platform UI font and Cap's Geist typeface.",
            theme,
            font_picker,
        ),
        section(
            "Window Backdrop",
            "Cap Default uses the native OS window surface; presets layer an OKLab blue-noise dithered gradient underneath.",
            theme,
            backdrop_picker,
        ),
    ]
}
