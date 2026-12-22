use std::time::Duration;

use cap_ui::backdrop;
use cap_ui::elements::{
    BadgeVariant, SelectSpec, SemanticTone, TextInput, alert, badge, checkbox, chip_button,
    divider, field_row, hsla_to_hex, panel, parse_hex_color, popover_card, progress_bar,
    radio_item, section_title, select_popup, swatch_button,
};
use cap_ui::style::{self, Density, StyleStyled};
use cap_ui::theme::{
    self, AccentSource, Appearance, FontChoice, RgbaHex, Theme, ThemePreference, ThemePresetId,
    blend_hsla,
};
use cap_ui::visual_platform::{self, LayoutDirection, RtlStyled, VisualPlatform};
use cap_ui::widgets::{self, ButtonVariant, WidgetContext};
use gpui::{
    AnyElement, App, AppContext as _, Bounds, ClipboardItem, Context, Entity, FontWeight, Hsla,
    InteractiveElement, IntoElement, ParentElement, Render, SharedString,
    StatefulInteractiveElement, Styled, Window, WindowBounds, WindowOptions, div, point,
    prelude::FluentBuilder, px, rgb, size,
};

const ROLE_SWATCHES: &[u32] = &[
    0x0A84FF, 0x3B82F6, 0x6366F1, 0x8B5CF6, 0xEC4899, 0xF43F5E, 0xEF4444, 0xF97316, 0xF59E0B,
    0x10B981, 0x14B8A6, 0x06B6D4,
];

const SURFACE_SWATCHES_DARK: &[u32] = &[
    0x09090B, 0x18181B, 0x1F1F23, 0x0F172A, 0x1E293B, 0x1A1625, 0x141B18, 0x1C1917, 0x27272A,
    0x3F3F46, 0xE4E4E7, 0xF4F4F5,
];

const SURFACE_SWATCHES_LIGHT: &[u32] = &[
    0xFFFFFF, 0xFAFAFA, 0xF5F5F7, 0xF1F5F9, 0xEFF6FF, 0xF8F5FF, 0xF2FBF7, 0xFAF6EF, 0xE4E4E7,
    0x71717A, 0x27272A, 0x18181B,
];

const CAMERA_OPTIONS: &[&str] = &[
    "FaceTime HD Camera",
    "Sony A7 IV (USB)",
    "Continuity Camera",
    "No Camera",
];

const RESOLUTION_OPTIONS: &[&str] = &[
    "4K · 60 fps",
    "1440p · 60 fps",
    "1080p · 60 fps",
    "1080p · 30 fps",
];

const ACCESS_OPTIONS: &[&str] = &[
    "Anyone with the link",
    "Cap workspace members",
    "Invited reviewers only",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EditableColorSlot {
    Primary,
    Secondary,
    Success,
    Warning,
    Danger,
    Background,
    Surface,
    Foreground,
}

impl EditableColorSlot {
    const ALL: &'static [Self] = &[
        Self::Primary,
        Self::Secondary,
        Self::Success,
        Self::Warning,
        Self::Danger,
        Self::Background,
        Self::Surface,
        Self::Foreground,
    ];

    const fn label(self) -> &'static str {
        match self {
            Self::Primary => "Primary",
            Self::Secondary => "Secondary",
            Self::Success => "Success",
            Self::Warning => "Warning",
            Self::Danger => "Danger",
            Self::Background => "Base",
            Self::Surface => "Surface",
            Self::Foreground => "Ink",
        }
    }

    const fn is_surface(self) -> bool {
        matches!(self, Self::Background | Self::Surface | Self::Foreground)
    }

    fn current_color(self, theme: &Theme) -> Hsla {
        match self {
            Self::Primary => theme.colors.primary.base,
            Self::Secondary => theme.colors.secondary.base,
            Self::Success => theme.colors.success.base,
            Self::Warning => theme.colors.warning.base,
            Self::Danger => theme.colors.danger.base,
            Self::Background => theme.colors.background,
            Self::Surface => theme.colors.content_primary,
            Self::Foreground => theme.colors.foreground,
        }
    }

    fn apply(self, hex: u32, appearance: Appearance, cx: &mut App) {
        let color: Hsla = rgb(hex).into();
        match self {
            Self::Primary => theme::set_accent_source(AccentSource::Custom(RgbaHex(hex)), cx),
            Self::Secondary => {
                theme::update_color_overrides(appearance, cx, |o| o.secondary_base = Some(color))
            }
            Self::Success => {
                theme::update_color_overrides(appearance, cx, |o| o.success_base = Some(color))
            }
            Self::Warning => {
                theme::update_color_overrides(appearance, cx, |o| o.warning_base = Some(color))
            }
            Self::Danger => {
                theme::update_color_overrides(appearance, cx, |o| o.danger_base = Some(color))
            }
            Self::Background => {
                theme::update_color_overrides(appearance, cx, |o| o.background = Some(color))
            }
            Self::Surface => {
                theme::update_color_overrides(appearance, cx, |o| o.content_primary = Some(color))
            }
            Self::Foreground => {
                theme::update_color_overrides(appearance, cx, |o| o.foreground = Some(color))
            }
        }
    }

    fn reset(self, appearance: Appearance, cx: &mut App) {
        match self {
            Self::Primary => theme::set_accent_source(AccentSource::System, cx),
            Self::Secondary => {
                theme::update_color_overrides(appearance, cx, |o| o.secondary_base = None)
            }
            Self::Success => {
                theme::update_color_overrides(appearance, cx, |o| o.success_base = None)
            }
            Self::Warning => {
                theme::update_color_overrides(appearance, cx, |o| o.warning_base = None)
            }
            Self::Danger => theme::update_color_overrides(appearance, cx, |o| o.danger_base = None),
            Self::Background => {
                theme::update_color_overrides(appearance, cx, |o| o.background = None)
            }
            Self::Surface => {
                theme::update_color_overrides(appearance, cx, |o| o.content_primary = None)
            }
            Self::Foreground => {
                theme::update_color_overrides(appearance, cx, |o| o.foreground = None)
            }
        }
    }
}

struct GalleryView {
    active_color_slot: Option<EditableColorSlot>,
    hex_input: Entity<TextInput>,
    title_input: Entity<TextInput>,
    copied_feedback: bool,
    capture_mode: usize,
    camera_index: usize,
    camera_open: bool,
    resolution_index: usize,
    resolution_open: bool,
    access_index: usize,
    access_open: bool,
    camera_bubble: bool,
    system_audio: bool,
    hide_desktop_icons: bool,
    mic_gain: f32,
    background_blur: f32,
    voice_isolation: bool,
    auto_level_gain: bool,
    noise_gate: bool,
    export_format: usize,
    export_quality: usize,
    public_link: bool,
    allow_comments: bool,
    require_password: bool,
    status_message: SharedString,
}

impl GalleryView {
    fn new(cx: &mut Context<Self>) -> Self {
        let view = cx.entity().clone();
        let hex_input = cx.new(|cx| {
            let view_for_change = view.clone();
            let view_for_submit = view.clone();
            TextInput::new("0A84FF", "0A84FF", cx)
                .with_prefix("#")
                .monospace(true)
                .max_len(7)
                .on_change(move |raw, window, cx| {
                    let parsed = parse_hex_color(raw);
                    let appearance = Theme::for_window(window, cx).appearance;
                    view_for_change.update(cx, |this, cx| {
                        let invalid = !raw.trim().is_empty() && parsed.is_none();
                        this.hex_input
                            .update(cx, |input, cx| input.set_invalid(invalid, cx));
                        if let (Some(slot), Some(hex)) = (this.active_color_slot, parsed) {
                            slot.apply(hex, appearance, cx);
                        }
                    });
                })
                .on_submit(move |raw, window, cx| {
                    if let Some(hex) = parse_hex_color(raw) {
                        let appearance = Theme::for_window(window, cx).appearance;
                        view_for_submit.update(cx, |this, cx| {
                            if let Some(slot) = this.active_color_slot {
                                slot.apply(hex, appearance, cx);
                            }
                        });
                    }
                })
        });

        let title_input = cx
            .new(|cx| TextInput::new("Untitled recording…", "Product Walkthrough — Q4 Launch", cx));

        Self {
            active_color_slot: None,
            hex_input,
            title_input,
            copied_feedback: false,
            capture_mode: 0,
            camera_index: 0,
            camera_open: false,
            resolution_index: 0,
            resolution_open: false,
            access_index: 0,
            access_open: false,
            camera_bubble: true,
            system_audio: true,
            hide_desktop_icons: false,
            mic_gain: 0.72,
            background_blur: 0.35,
            voice_isolation: true,
            auto_level_gain: true,
            noise_gate: false,
            export_format: 0,
            export_quality: 2,
            public_link: true,
            allow_comments: true,
            require_password: false,
            status_message: "Ready to record".into(),
        }
    }

    fn copy_theme_rust(&mut self, theme: Theme, cx: &mut Context<Self>) {
        let code = format!(
            "let style = {};\n\nlet colors = {};\n",
            theme.style.to_rust_literal(),
            theme.colors.to_rust_literal(),
        );
        cx.write_to_clipboard(ClipboardItem::new_string(code));
        self.copied_feedback = true;
        self.status_message = "Copied StyleConfig + ColorTheme Rust literals".into();
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(1600))
                .await;
            let _ = this.update(cx, |this, cx| {
                this.copied_feedback = false;
                cx.notify();
            });
        })
        .detach();
    }

    fn render_preset_card(
        &self,
        preset: ThemePresetId,
        active: bool,
        appearance: Appearance,
        wctx: &WidgetContext,
    ) -> AnyElement {
        let style = wctx.style;
        let colors = wctx.colors;
        let preview_colors = theme::ColorTheme::resolve(
            appearance,
            preset,
            theme::ResolvedAccent::resolve(rgb(0x0A84FF).into(), appearance),
            wctx.platform,
            false,
            Default::default(),
        );
        let hover_bg = colors.default.soft;

        div()
            .id(("preset-card", preset as usize))
            .px(px(8.0 * style.density.scale()))
            .py(px(6.0 * style.density.scale()))
            .rounded_sm_style(&style)
            .border(px(if active {
                1.5
            } else {
                style.border_width.max(1.0)
            }))
            .border_color(if active {
                colors.primary.base
            } else {
                colors.divider
            })
            .bg(if active {
                colors.primary.soft
            } else {
                colors.content_secondary
            })
            .flex()
            .flex_row_dir(wctx.direction)
            .items_center()
            .justify_between()
            .gap(px(6.))
            .cursor_pointer()
            .hover(move |s| s.bg(hover_bg))
            .on_click(move |_, _, cx| {
                if appearance.is_dark() {
                    theme::set_dark_preset(preset, cx);
                } else {
                    theme::set_light_preset(preset, cx);
                }
            })
            .child(
                div()
                    .text_size(px(11.))
                    .font_weight(if active {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(if active {
                        colors.primary.base
                    } else {
                        colors.foreground
                    })
                    .child(preset.label()),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(2.))
                    .child(
                        div()
                            .size(px(8.))
                            .rounded_full()
                            .bg(preview_colors.background)
                            .border_1()
                            .border_color(colors.divider),
                    )
                    .child(
                        div()
                            .size(px(8.))
                            .rounded_full()
                            .bg(preview_colors.primary.base),
                    )
                    .child(
                        div()
                            .size(px(8.))
                            .rounded_full()
                            .bg(preview_colors.secondary.base),
                    )
                    .child(
                        div()
                            .size(px(8.))
                            .rounded_full()
                            .bg(preview_colors.success.base),
                    ),
            )
            .into_any_element()
    }

    fn render_radius_button(
        id: (&'static str, usize),
        label: &'static str,
        radius_px: f32,
        active: bool,
        wctx: &WidgetContext,
        on_click: impl Fn(&mut App) + 'static,
    ) -> AnyElement {
        let style = wctx.style;
        let colors = wctx.colors;
        let visual_r = radius_px.min(7.0);
        let hover_bg = if active {
            blend_hsla(colors.primary.base, colors.primary.foreground, 0.12)
        } else {
            colors.default.soft
        };

        div()
            .id(id)
            .flex_1()
            .py(px(5.0 * style.density.scale()))
            .px(px(4.))
            .rounded_sm_style(&style)
            .border(px(style.border_width.max(1.0)))
            .border_color(if active {
                colors.primary.base
            } else {
                colors.divider
            })
            .bg(if active {
                colors.primary.base
            } else {
                colors.content_secondary
            })
            .flex()
            .flex_col()
            .items_center()
            .gap(px(3.))
            .cursor_pointer()
            .hover(move |s| s.bg(hover_bg))
            .on_click(move |_, _, cx| on_click(cx))
            .child(
                div()
                    .size(px(14.))
                    .rounded(px(visual_r))
                    .border(px(1.5))
                    .border_color(if active {
                        colors.primary.foreground
                    } else {
                        colors.foreground
                    })
                    .bg(if active {
                        gpui::hsla(0., 0., 1., 0.16)
                    } else {
                        colors.default.base
                    }),
            )
            .child(
                div()
                    .text_size(px(10.))
                    .font_weight(if active {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(if active {
                        colors.primary.foreground
                    } else {
                        wctx.theme.text_muted()
                    })
                    .child(label),
            )
            .into_any_element()
    }

    fn render_color_slot_chip(
        &self,
        slot: EditableColorSlot,
        wctx: &WidgetContext,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let style = wctx.style;
        let colors = wctx.colors;
        let active = self.active_color_slot == Some(slot);
        let swatch = slot.current_color(&wctx.theme);
        let hex = hsla_to_hex(swatch);
        let hover_bg = colors.default.soft;

        div()
            .id(("color-slot", slot as usize))
            .px(px(7.0 * style.density.scale()))
            .py(px(5.0 * style.density.scale()))
            .rounded_sm_style(&style)
            .border(px(if active {
                1.5
            } else {
                style.border_width.max(1.0)
            }))
            .border_color(if active {
                colors.primary.base
            } else {
                colors.divider
            })
            .bg(if active {
                colors.primary.soft
            } else {
                colors.content_secondary
            })
            .flex()
            .flex_row_dir(wctx.direction)
            .items_center()
            .gap(px(6.))
            .cursor_pointer()
            .hover(move |s| s.bg(hover_bg))
            .on_click(cx.listener(move |this, _, window, cx| {
                if this.active_color_slot == Some(slot) {
                    this.active_color_slot = None;
                } else {
                    this.active_color_slot = Some(slot);
                    let hex_bare = hsla_to_hex(swatch).trim_start_matches('#').to_string();
                    this.hex_input.update(cx, |input, cx| {
                        input.set_value(hex_bare, cx);
                        input.set_invalid(false, cx);
                        input.focus(window, cx);
                    });
                }
                cx.notify();
            }))
            .child(
                div()
                    .size(px(14.))
                    .rounded_full()
                    .bg(swatch)
                    .border_1()
                    .border_color(colors.divider)
                    .flex_shrink_0(),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .child(
                        div()
                            .text_size(px(11.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(colors.foreground)
                            .child(slot.label()),
                    )
                    .child(
                        div()
                            .text_size(px(9.))
                            .font_family("Menlo")
                            .text_color(wctx.theme.text_muted())
                            .child(hex),
                    ),
            )
            .into_any_element()
    }

    fn render_color_popover(
        &self,
        slot: EditableColorSlot,
        wctx: &WidgetContext,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let style = wctx.style;
        let current = slot.current_color(&wctx.theme);
        let current_hex = hsla_to_hex(current);
        let swatches = if slot.is_surface() {
            if wctx.theme.appearance.is_dark() {
                SURFACE_SWATCHES_DARK
            } else {
                SURFACE_SWATCHES_LIGHT
            }
        } else {
            ROLE_SWATCHES
        };

        let mut swatch_row = div()
            .flex()
            .flex_row_dir(wctx.direction)
            .flex_wrap()
            .gap(px(6.));

        let appearance = wctx.theme.appearance;
        for (idx, &hex) in swatches.iter().enumerate() {
            let color: Hsla = rgb(hex).into();
            let is_selected = hsla_to_hex(color) == current_hex;
            let hex_input = self.hex_input.clone();
            swatch_row = swatch_row.child(swatch_button(
                ("popover-swatch", idx),
                color,
                is_selected,
                22.0,
                wctx,
                move |_, cx| {
                    slot.apply(hex, appearance, cx);
                    hex_input.update(cx, |input, cx| {
                        input.set_value(format!("{hex:06X}"), cx);
                        input.set_invalid(false, cx);
                    });
                },
            ));
        }

        let hex_input_reset = self.hex_input.clone();
        let view_close = cx.entity().clone();
        popover_card(
            wctx,
            div()
                .flex()
                .flex_col()
                .gap_sm(&style)
                .child(
                    div()
                        .flex()
                        .flex_row_dir(wctx.direction)
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(11.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(wctx.colors.foreground)
                                .child(format!("Edit {}", slot.label())),
                        )
                        .child(chip_button(
                            "reset-color-slot",
                            "Reset",
                            false,
                            wctx,
                            move |_, cx| {
                                slot.reset(appearance, cx);
                                hex_input_reset.update(cx, |input, cx| {
                                    input.set_invalid(false, cx);
                                });
                            },
                        )),
                )
                .child(swatch_row)
                .child(
                    div()
                        .flex()
                        .flex_row_dir(wctx.direction)
                        .items_center()
                        .gap_sm(&style)
                        .child(
                            div()
                                .size(px(24.))
                                .rounded_sm_style(&style)
                                .bg(current)
                                .border_1()
                                .border_color(wctx.colors.divider)
                                .flex_shrink_0(),
                        )
                        .child(div().flex_1().child(self.hex_input.clone()))
                        .child(chip_button(
                            "close-color-popover",
                            "Done",
                            true,
                            wctx,
                            move |_, cx| {
                                view_close.update(cx, |this, cx| {
                                    this.active_color_slot = None;
                                    cx.notify();
                                });
                            },
                        )),
                ),
        )
    }

    fn render_sidebar(&self, wctx: &WidgetContext, cx: &mut Context<Self>) -> AnyElement {
        let theme = wctx.theme;
        let style = wctx.style;
        let colors = wctx.colors;
        let dir = wctx.direction;
        let state = theme::current_state(cx);
        let appearance = theme.appearance;
        let active_preset = if appearance.is_dark() {
            state.dark_preset
        } else {
            state.light_preset
        };

        let mut presets_grid = div().grid().grid_cols(2).gap(px(6.));
        for &preset in ThemePresetId::ALL {
            presets_grid = presets_grid.child(self.render_preset_card(
                preset,
                active_preset == preset,
                appearance,
                wctx,
            ));
        }

        let mut color_slots_grid = div().grid().grid_cols(2).gap(px(6.));
        for &slot in EditableColorSlot::ALL {
            color_slots_grid = color_slots_grid.child(self.render_color_slot_chip(slot, wctx, cx));
        }

        let box_radii: &[(&'static str, f32)] = &[
            ("0", 0.0),
            ("6", 6.0),
            ("10", 10.0),
            ("14", 14.0),
            ("20", 20.0),
        ];
        let mut box_r_row = div().flex().flex_row_dir(dir).gap(px(4.));
        for (i, &(label, r)) in box_radii.iter().enumerate() {
            let active = (style.radius_box - r).abs() < 0.5;
            box_r_row = box_r_row.child(Self::render_radius_button(
                ("r-box", i),
                label,
                r,
                active,
                wctx,
                move |cx| style::update_style(cx, |s| s.radius_box = r),
            ));
        }

        let field_radii: &[(&'static str, f32)] = &[
            ("0", 0.0),
            ("4", 4.0),
            ("8", 8.0),
            ("12", 12.0),
            ("pill", 999.0),
        ];
        let mut field_r_row = div().flex().flex_row_dir(dir).gap(px(4.));
        for (i, &(label, r)) in field_radii.iter().enumerate() {
            let active = (style.radius_field - r).abs() < 0.5;
            field_r_row = field_r_row.child(Self::render_radius_button(
                ("r-field", i),
                label,
                r,
                active,
                wctx,
                move |cx| style::update_style(cx, |s| s.radius_field = r),
            ));
        }

        let sel_radii: &[(&'static str, f32)] =
            &[("0", 0.0), ("6", 6.0), ("10", 10.0), ("pill", 999.0)];
        let mut sel_r_row = div().flex().flex_row_dir(dir).gap(px(4.));
        for (i, &(label, r)) in sel_radii.iter().enumerate() {
            let active = (style.radius_selector - r).abs() < 0.5;
            sel_r_row = sel_r_row.child(Self::render_radius_button(
                ("r-sel", i),
                label,
                r,
                active,
                wctx,
                move |cx| style::update_style(cx, |s| s.radius_selector = r),
            ));
        }

        let border_widths: &[(&'static str, f32)] =
            &[("0px", 0.0), ("1px", 1.0), ("1.5px", 1.5), ("2px", 2.0)];
        let mut border_row = div().flex().flex_row_dir(dir).gap(px(4.));
        for (i, &(label, bw)) in border_widths.iter().enumerate() {
            let active = (style.border_width - bw).abs() < 0.1;
            border_row = border_row.child(chip_button(
                ("bw-chip", i),
                label,
                active,
                wctx,
                move |_, cx| style::update_style(cx, |s| s.border_width = bw),
            ));
        }

        let view_copy = cx.entity().clone();
        let copy_label = if self.copied_feedback {
            "Copied!"
        } else {
            "Copy Rust"
        };

        div()
            .id("theme-editor-sidebar")
            .w(px(320.))
            .h_full()
            .flex_shrink_0()
            .bg(colors.content_primary)
            .border_r(px(style.border_width.max(1.0)))
            .border_color(colors.divider)
            .pt(px(38.))
            .pb(style.scaled(12.0))
            .px_md(&style)
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_md(&style)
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
                            .child(
                                div()
                                    .text_size(px(14.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(colors.foreground)
                                    .child("Theme Editor"),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(theme.text_muted())
                                    .child("StyleConfig × ColorTheme"),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row_dir(dir)
                            .items_center()
                            .gap(px(6.))
                            .child(chip_button("reset-all", "Reset", false, wctx, |_, cx| {
                                style::reset_style(cx);
                                theme::reset_color_overrides(cx);
                                theme::set_accent_source(AccentSource::System, cx);
                                theme::set_font_choice(FontChoice::System, cx);
                            }))
                            .child(chip_button(
                                "copy-rust-top",
                                copy_label,
                                true,
                                wctx,
                                move |_, cx| {
                                    view_copy
                                        .update(cx, |this, cx| this.copy_theme_rust(theme, cx));
                                },
                            )),
                    ),
            )
            .child(divider(wctx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_xs(&style)
                    .child(section_title("THEMES", wctx))
                    .child(presets_grid),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_xs(&style)
                    .child(section_title("APPEARANCE & PLATFORM", wctx))
                    .child(
                        div()
                            .flex()
                            .flex_row_dir(dir)
                            .flex_wrap()
                            .gap(px(4.))
                            .child(chip_button(
                                "app-sys",
                                "System",
                                state.preference == ThemePreference::System,
                                wctx,
                                |_, cx| theme::set_preference(ThemePreference::System, cx),
                            ))
                            .child(chip_button(
                                "app-light",
                                "Light",
                                state.preference == ThemePreference::Light,
                                wctx,
                                |_, cx| theme::set_preference(ThemePreference::Light, cx),
                            ))
                            .child(chip_button(
                                "app-dark",
                                "Dark",
                                state.preference == ThemePreference::Dark,
                                wctx,
                                |_, cx| theme::set_preference(ThemePreference::Dark, cx),
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row_dir(dir)
                            .flex_wrap()
                            .gap(px(4.))
                            .child(chip_button(
                                "plat-mac",
                                "macOS",
                                wctx.platform == VisualPlatform::MacOs,
                                wctx,
                                |_, cx| {
                                    visual_platform::set_visual_platform(
                                        Some(VisualPlatform::MacOs),
                                        cx,
                                    );
                                    style::reset_style(cx);
                                },
                            ))
                            .child(chip_button(
                                "plat-win",
                                "WinUI",
                                wctx.platform == VisualPlatform::Windows,
                                wctx,
                                |_, cx| {
                                    visual_platform::set_visual_platform(
                                        Some(VisualPlatform::Windows),
                                        cx,
                                    );
                                    style::reset_style(cx);
                                },
                            ))
                            .child(chip_button(
                                "plat-lin",
                                "COSMIC",
                                wctx.platform == VisualPlatform::Linux,
                                wctx,
                                |_, cx| {
                                    visual_platform::set_visual_platform(
                                        Some(VisualPlatform::Linux),
                                        cx,
                                    );
                                    style::reset_style(cx);
                                },
                            ))
                            .child(chip_button(
                                "dir-rtl",
                                if dir == LayoutDirection::Rtl {
                                    "RTL"
                                } else {
                                    "LTR"
                                },
                                dir == LayoutDirection::Rtl,
                                wctx,
                                move |_, cx| {
                                    let next = if dir == LayoutDirection::Rtl {
                                        LayoutDirection::Ltr
                                    } else {
                                        LayoutDirection::Rtl
                                    };
                                    visual_platform::set_layout_direction(Some(next), cx);
                                },
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row_dir(dir)
                            .flex_wrap()
                            .gap(px(4.))
                            .when(wctx.platform.is_macos(), |el| {
                                el.child(chip_button(
                                    "glass-toggle",
                                    "Liquid Glass",
                                    style.glass,
                                    wctx,
                                    move |_, cx| {
                                        let next = !style.glass;
                                        visual_platform::set_solarium_glass(Some(next), cx);
                                        style::update_style(cx, |s| s.glass = next);
                                    },
                                ))
                            })
                            .child(chip_button(
                                "font-sys",
                                "System Font",
                                state.font == FontChoice::System,
                                wctx,
                                |_, cx| theme::set_font_choice(FontChoice::System, cx),
                            ))
                            .child(chip_button(
                                "font-geist",
                                "Geist",
                                state.font == FontChoice::Geist,
                                wctx,
                                |_, cx| theme::set_font_choice(FontChoice::Geist, cx),
                            )),
                    ),
            )
            .child(divider(wctx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_xs(&style)
                    .child(section_title("COLORS", wctx))
                    .child(color_slots_grid)
                    .when_some(self.active_color_slot, |el, slot| {
                        el.child(self.render_color_popover(slot, wctx, cx))
                    }),
            )
            .child(divider(wctx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_sm(&style)
                    .child(section_title("RADIUS", wctx))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(
                                div()
                                    .text_size(px(10.))
                                    .text_color(theme.text_muted())
                                    .child("Boxes & Cards"),
                            )
                            .child(box_r_row),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(
                                div()
                                    .text_size(px(10.))
                                    .text_color(theme.text_muted())
                                    .child("Fields & Inputs"),
                            )
                            .child(field_r_row),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(
                                div()
                                    .text_size(px(10.))
                                    .text_color(theme.text_muted())
                                    .child("Selectors & Pills"),
                            )
                            .child(sel_r_row),
                    ),
            )
            .child(divider(wctx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_sm(&style)
                    .child(section_title("SIZE, BORDER & DEPTH", wctx))
                    .child(div().flex().flex_row_dir(dir).gap(px(4.)).children(
                        Density::ALL.iter().enumerate().map(|(i, &density)| {
                            chip_button(
                                ("density-chip", i),
                                density.label(),
                                style.density == density,
                                wctx,
                                move |_, cx| style::update_style(cx, |s| s.density = density),
                            )
                        }),
                    ))
                    .child(border_row)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(
                                div()
                                    .flex()
                                    .flex_row_dir(dir)
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .text_size(px(11.))
                                            .text_color(theme.text_muted())
                                            .child("Depth"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.))
                                            .font_family("Menlo")
                                            .text_color(theme.text_muted())
                                            .child(format!("{:.0}%", style.depth * 100.0)),
                                    ),
                            )
                            .child(widgets::slider(
                                "sidebar-depth-slider",
                                style.depth,
                                wctx,
                                |next, _, cx| style::update_style(cx, |s| s.depth = next),
                            )),
                    )
                    .child(field_row(
                        "Continuous Corners",
                        None,
                        widgets::switch(
                            "sidebar-continuous-corners",
                            style.continuous_corners,
                            wctx,
                            |next, _, cx| {
                                style::update_style(cx, |s| s.continuous_corners = next);
                            },
                        ),
                        wctx,
                    )),
            )
            .into_any_element()
    }

    fn render_recording_card(&self, wctx: &WidgetContext, cx: &mut Context<Self>) -> AnyElement {
        let style = wctx.style;
        let dir = wctx.direction;
        let view = cx.entity().clone();

        widgets::card(
            wctx,
            div()
                .flex()
                .flex_col()
                .gap_md(&style)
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
                                        .text_size(px(14.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(wctx.colors.foreground)
                                        .child("Recording Studio"),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(wctx.theme.text_muted())
                                        .child("Configure capture source and scene overlays"),
                                ),
                        )
                        .child(badge(
                            "Studio Mode",
                            SemanticTone::Primary,
                            BadgeVariant::Soft,
                            true,
                            wctx,
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(section_title("Session Title", wctx))
                        .child(self.title_input.clone()),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .child(section_title("Capture Target", wctx))
                        .child(widgets::segmented_control(
                            "capture-mode-seg",
                            &["Display", "Window", "Area"],
                            self.capture_mode,
                            wctx,
                            {
                                let view = view.clone();
                                move |idx, _, cx| {
                                    view.update(cx, |this, cx| {
                                        this.capture_mode = idx;
                                        cx.notify();
                                    });
                                }
                            },
                        )),
                )
                .child(
                    div()
                        .grid()
                        .grid_cols(2)
                        .gap_sm(&style)
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(4.))
                                .child(section_title("Camera", wctx))
                                .child(select_popup(
                                    SelectSpec {
                                        id: "camera-select",
                                        options: CAMERA_OPTIONS,
                                        selected: self.camera_index,
                                        open: self.camera_open,
                                    },
                                    wctx,
                                    {
                                        let view = view.clone();
                                        move |_, cx| {
                                            view.update(cx, |this, cx| {
                                                this.camera_open = !this.camera_open;
                                                this.resolution_open = false;
                                                this.access_open = false;
                                                cx.notify();
                                            });
                                        }
                                    },
                                    {
                                        let view = view.clone();
                                        move |idx, _, cx| {
                                            view.update(cx, |this, cx| {
                                                this.camera_index = idx;
                                                this.camera_open = false;
                                                cx.notify();
                                            });
                                        }
                                    },
                                )),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(4.))
                                .child(section_title("Resolution", wctx))
                                .child(select_popup(
                                    SelectSpec {
                                        id: "resolution-select",
                                        options: RESOLUTION_OPTIONS,
                                        selected: self.resolution_index,
                                        open: self.resolution_open,
                                    },
                                    wctx,
                                    {
                                        let view = view.clone();
                                        move |_, cx| {
                                            view.update(cx, |this, cx| {
                                                this.resolution_open = !this.resolution_open;
                                                this.camera_open = false;
                                                this.access_open = false;
                                                cx.notify();
                                            });
                                        }
                                    },
                                    {
                                        let view = view.clone();
                                        move |idx, _, cx| {
                                            view.update(cx, |this, cx| {
                                                this.resolution_index = idx;
                                                this.resolution_open = false;
                                                cx.notify();
                                            });
                                        }
                                    },
                                )),
                        ),
                )
                .child(divider(wctx))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_sm(&style)
                        .child(field_row(
                            "Camera Bubble",
                            Some("Floating rounded webcam overlay".into()),
                            widgets::switch("sw-camera-bubble", self.camera_bubble, wctx, {
                                let view = view.clone();
                                move |next, _, cx| {
                                    view.update(cx, |this, cx| {
                                        this.camera_bubble = next;
                                        cx.notify();
                                    });
                                }
                            }),
                            wctx,
                        ))
                        .child(field_row(
                            "System Audio",
                            Some("Capture application & browser sound".into()),
                            widgets::switch("sw-system-audio", self.system_audio, wctx, {
                                let view = view.clone();
                                move |next, _, cx| {
                                    view.update(cx, |this, cx| {
                                        this.system_audio = next;
                                        cx.notify();
                                    });
                                }
                            }),
                            wctx,
                        ))
                        .child(field_row(
                            "Hide Desktop Icons",
                            Some("Keep the desktop clean during recording".into()),
                            widgets::switch("sw-hide-icons", self.hide_desktop_icons, wctx, {
                                let view = view.clone();
                                move |next, _, cx| {
                                    view.update(cx, |this, cx| {
                                        this.hide_desktop_icons = next;
                                        cx.notify();
                                    });
                                }
                            }),
                            wctx,
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_row_dir(dir)
                        .items_center()
                        .gap_sm(&style)
                        .child(widgets::button(
                            "btn-start-recording",
                            "Start Recording",
                            ButtonVariant::Primary,
                            wctx,
                            {
                                let view = view.clone();
                                move |_, cx| {
                                    view.update(cx, |this, cx| {
                                        let title = this.title_input.read(cx).value().to_string();
                                        this.status_message =
                                            format!("Recording \"{title}\"").into();
                                        cx.notify();
                                    });
                                }
                            },
                        ))
                        .child(widgets::button(
                            "btn-countdown",
                            "3s Timer",
                            ButtonVariant::Secondary,
                            wctx,
                            {
                                let view = view.clone();
                                move |_, cx| {
                                    view.update(cx, |this, cx| {
                                        this.status_message = "3-second countdown armed".into();
                                        cx.notify();
                                    });
                                }
                            },
                        ))
                        .child(widgets::button(
                            "btn-discard",
                            "Reset",
                            ButtonVariant::Subtle,
                            wctx,
                            move |_, cx| {
                                view.update(cx, |this, cx| {
                                    this.status_message = "Studio setup reset".into();
                                    cx.notify();
                                });
                            },
                        )),
                ),
        )
    }

    fn render_audio_mixer_card(&self, wctx: &WidgetContext, cx: &mut Context<Self>) -> AnyElement {
        let style = wctx.style;
        let dir = wctx.direction;
        let view = cx.entity().clone();
        let meter_tone = if self.mic_gain > 0.85 {
            SemanticTone::Warning
        } else {
            SemanticTone::Success
        };

        widgets::card(
            wctx,
            div()
                .flex()
                .flex_col()
                .gap_md(&style)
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
                                        .text_size(px(14.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(wctx.colors.foreground)
                                        .child("Audio & Mic Mixer"),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(wctx.theme.text_muted())
                                        .child("Shure MV7 · 48 kHz"),
                                ),
                        )
                        .child(badge(
                            if self.mic_gain > 0.85 { "Hot" } else { "Live" },
                            meter_tone,
                            BadgeVariant::Soft,
                            true,
                            wctx,
                        )),
                )
                .child(panel(
                    wctx,
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .child(
                            div()
                                .flex()
                                .flex_row_dir(dir)
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(wctx.colors.foreground)
                                        .child("Input Level"),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .font_family("Menlo")
                                        .text_color(wctx.theme.text_muted())
                                        .child(format!("{:.1} dB", -36.0 + self.mic_gain * 36.0)),
                                ),
                        )
                        .child(progress_bar(self.mic_gain, meter_tone, 6.0, wctx)),
                ))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .child(
                            div()
                                .flex()
                                .flex_row_dir(dir)
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(wctx.colors.foreground)
                                        .child("Microphone Gain"),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .font_family("Menlo")
                                        .text_color(wctx.theme.text_muted())
                                        .child(format!("{:.0}%", self.mic_gain * 100.0)),
                                ),
                        )
                        .child(widgets::slider("mic-gain-slider", self.mic_gain, wctx, {
                            let view = view.clone();
                            move |next, _, cx| {
                                view.update(cx, |this, cx| {
                                    this.mic_gain = next;
                                    cx.notify();
                                });
                            }
                        })),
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
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(wctx.colors.foreground)
                                        .child("Background Blur"),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .font_family("Menlo")
                                        .text_color(wctx.theme.text_muted())
                                        .child(format!("{:.0}%", self.background_blur * 100.0)),
                                ),
                        )
                        .child(widgets::slider(
                            "bg-blur-slider",
                            self.background_blur,
                            wctx,
                            {
                                let view = view.clone();
                                move |next, _, cx| {
                                    view.update(cx, |this, cx| {
                                        this.background_blur = next;
                                        cx.notify();
                                    });
                                }
                            },
                        )),
                )
                .child(divider(wctx))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .child(section_title("Signal Processing", wctx))
                        .child(checkbox(
                            "chk-voice-iso",
                            "Studio Voice Isolation",
                            Some("Suppress room reverb and fan hum".into()),
                            self.voice_isolation,
                            false,
                            wctx,
                            {
                                let view = view.clone();
                                move |next, _, cx| {
                                    view.update(cx, |this, cx| {
                                        this.voice_isolation = next;
                                        cx.notify();
                                    });
                                }
                            },
                        ))
                        .child(checkbox(
                            "chk-auto-gain",
                            "Auto-Level Gain",
                            Some("Target -14 LUFS loudness automatically".into()),
                            self.auto_level_gain,
                            false,
                            wctx,
                            {
                                let view = view.clone();
                                move |next, _, cx| {
                                    view.update(cx, |this, cx| {
                                        this.auto_level_gain = next;
                                        cx.notify();
                                    });
                                }
                            },
                        ))
                        .child(checkbox(
                            "chk-noise-gate",
                            "Keyboard Noise Gate",
                            None,
                            self.noise_gate,
                            false,
                            wctx,
                            {
                                let view = view.clone();
                                move |next, _, cx| {
                                    view.update(cx, |this, cx| {
                                        this.noise_gate = next;
                                        cx.notify();
                                    });
                                }
                            },
                        )),
                ),
        )
    }

    fn render_export_card(&self, wctx: &WidgetContext, cx: &mut Context<Self>) -> AnyElement {
        let style = wctx.style;
        let dir = wctx.direction;
        let view = cx.entity().clone();

        widgets::card(
            wctx,
            div()
                .flex()
                .flex_col()
                .gap_md(&style)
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
                                        .text_size(px(14.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(wctx.colors.foreground)
                                        .child("Export & Quality"),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(wctx.theme.text_muted())
                                        .child("Hardware-accelerated VideoToolbox pipeline"),
                                ),
                        )
                        .child(badge(
                            "H.265 · GPU",
                            SemanticTone::Secondary,
                            BadgeVariant::Outline,
                            false,
                            wctx,
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .child(section_title("Container Format", wctx))
                        .child(radio_item(
                            "rad-mp4",
                            "MP4 (H.265 Hardware)",
                            Some("Best balance of file size and crisp text".into()),
                            self.export_format == 0,
                            false,
                            wctx,
                            {
                                let view = view.clone();
                                move |_, cx| {
                                    view.update(cx, |this, cx| {
                                        this.export_format = 0;
                                        cx.notify();
                                    });
                                }
                            },
                        ))
                        .child(radio_item(
                            "rad-prores",
                            "Apple ProRes 422 LT",
                            Some("Editing mezzanine for Final Cut & Resolve".into()),
                            self.export_format == 1,
                            false,
                            wctx,
                            {
                                let view = view.clone();
                                move |_, cx| {
                                    view.update(cx, |this, cx| {
                                        this.export_format = 1;
                                        cx.notify();
                                    });
                                }
                            },
                        ))
                        .child(radio_item(
                            "rad-gif",
                            "Animated GIF",
                            Some("Lightweight loop for docs & PRs".into()),
                            self.export_format == 2,
                            false,
                            wctx,
                            {
                                let view = view.clone();
                                move |_, cx| {
                                    view.update(cx, |this, cx| {
                                        this.export_format = 2;
                                        cx.notify();
                                    });
                                }
                            },
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .child(section_title("Quality Preset", wctx))
                        .child(widgets::segmented_control(
                            "export-quality-seg",
                            &["Draft", "Balanced", "Studio"],
                            self.export_quality,
                            wctx,
                            {
                                let view = view.clone();
                                move |idx, _, cx| {
                                    view.update(cx, |this, cx| {
                                        this.export_quality = idx;
                                        cx.notify();
                                    });
                                }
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
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(wctx.colors.foreground)
                                        .child("Render Progress"),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .font_family("Menlo")
                                        .text_color(wctx.theme.text_muted())
                                        .child("72% · 0:04 left"),
                                ),
                        )
                        .child(progress_bar(0.72, SemanticTone::Primary, 6.0, wctx)),
                )
                .child(
                    div()
                        .flex()
                        .flex_row_dir(dir)
                        .items_center()
                        .gap_sm(&style)
                        .child(widgets::button(
                            "btn-export-now",
                            "Export Clip",
                            ButtonVariant::Primary,
                            wctx,
                            {
                                let view = view.clone();
                                move |_, cx| {
                                    view.update(cx, |this, cx| {
                                        this.status_message = "Export queued (VideoToolbox)".into();
                                        cx.notify();
                                    });
                                }
                            },
                        ))
                        .child(widgets::button(
                            "btn-cancel-export",
                            "Cancel",
                            ButtonVariant::Destructive,
                            wctx,
                            move |_, cx| {
                                view.update(cx, |this, cx| {
                                    this.status_message = "Export cancelled".into();
                                    cx.notify();
                                });
                            },
                        ))
                        .child(widgets::button_disabled(
                            "btn-upload-disabled",
                            "Uploading…",
                            ButtonVariant::Secondary,
                            wctx,
                        )),
                ),
        )
    }

    fn render_sharing_card(&self, wctx: &WidgetContext, cx: &mut Context<Self>) -> AnyElement {
        let style = wctx.style;
        let dir = wctx.direction;
        let view = cx.entity().clone();

        widgets::card(
            wctx,
            div()
                .flex()
                .flex_col()
                .gap_md(&style)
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
                                        .text_size(px(14.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(wctx.colors.foreground)
                                        .child("Share & Permissions"),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(wctx.theme.text_muted())
                                        .child("cap.so/s/q4-walkthrough"),
                                ),
                        )
                        .child(badge(
                            "Synced",
                            SemanticTone::Success,
                            BadgeVariant::Solid,
                            false,
                            wctx,
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(section_title("Link Access", wctx))
                        .child(select_popup(
                            SelectSpec {
                                id: "access-select",
                                options: ACCESS_OPTIONS,
                                selected: self.access_index,
                                open: self.access_open,
                            },
                            wctx,
                            {
                                let view = view.clone();
                                move |_, cx| {
                                    view.update(cx, |this, cx| {
                                        this.access_open = !this.access_open;
                                        this.camera_open = false;
                                        this.resolution_open = false;
                                        cx.notify();
                                    });
                                }
                            },
                            {
                                let view = view.clone();
                                move |idx, _, cx| {
                                    view.update(cx, |this, cx| {
                                        this.access_index = idx;
                                        this.access_open = false;
                                        cx.notify();
                                    });
                                }
                            },
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_sm(&style)
                        .child(field_row(
                            "Public Share Link",
                            Some("Instant playable URL on finish".into()),
                            widgets::switch("sw-public-link", self.public_link, wctx, {
                                let view = view.clone();
                                move |next, _, cx| {
                                    view.update(cx, |this, cx| {
                                        this.public_link = next;
                                        cx.notify();
                                    });
                                }
                            }),
                            wctx,
                        ))
                        .child(field_row(
                            "Timestamped Comments",
                            None,
                            widgets::switch("sw-comments", self.allow_comments, wctx, {
                                let view = view.clone();
                                move |next, _, cx| {
                                    view.update(cx, |this, cx| {
                                        this.allow_comments = next;
                                        cx.notify();
                                    });
                                }
                            }),
                            wctx,
                        ))
                        .child(field_row(
                            "Password Protection",
                            None,
                            widgets::switch("sw-password", self.require_password, wctx, {
                                let view = view.clone();
                                move |next, _, cx| {
                                    view.update(cx, |this, cx| {
                                        this.require_password = next;
                                        cx.notify();
                                    });
                                }
                            }),
                            wctx,
                        )),
                )
                .child(divider(wctx))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_xs(&style)
                        .child(section_title("Collaborators", wctx))
                        .child(field_row(
                            "Ilya",
                            Some("ilya@cap.so".into()),
                            badge(
                                "Owner",
                                SemanticTone::Primary,
                                BadgeVariant::Soft,
                                false,
                                wctx,
                            ),
                            wctx,
                        ))
                        .child(field_row(
                            "Richie",
                            Some("richie@cap.so".into()),
                            badge(
                                "Editor",
                                SemanticTone::Secondary,
                                BadgeVariant::Soft,
                                false,
                                wctx,
                            ),
                            wctx,
                        ))
                        .child(field_row(
                            "Design Review",
                            Some("External guest link".into()),
                            badge(
                                "Viewer",
                                SemanticTone::Default,
                                BadgeVariant::Outline,
                                false,
                                wctx,
                            ),
                            wctx,
                        )),
                ),
        )
    }

    fn render_alerts_and_tokens_section(
        &self,
        wctx: &WidgetContext,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let style = wctx.style;
        let dir = wctx.direction;
        let view = cx.entity().clone();

        div()
            .flex()
            .flex_col()
            .gap_md(&style)
            .child(
                div()
                    .grid()
                    .grid_cols(2)
                    .gap_sm(&style)
                    .child(alert(
                        "Cloud upload complete",
                        "Shareable link copied to clipboard and ready to paste.",
                        SemanticTone::Success,
                        wctx,
                        Some(widgets::button(
                            "alert-open-link",
                            "Open",
                            ButtonVariant::Secondary,
                            wctx,
                            {
                                let view = view.clone();
                                move |_, cx| {
                                    view.update(cx, |this, cx| {
                                        this.status_message = "Opened shared Cap link".into();
                                        cx.notify();
                                    });
                                }
                            },
                        )),
                    ))
                    .child(alert(
                        "Microphone level peaking",
                        "Lower input gain below 85% to prevent clipping on loud speech.",
                        SemanticTone::Warning,
                        wctx,
                        None,
                    ))
                    .child(alert(
                        "Screen Recording permission needed",
                        "Grant access in System Settings → Privacy to capture displays.",
                        SemanticTone::Danger,
                        wctx,
                        Some(widgets::button(
                            "alert-grant",
                            "Grant",
                            ButtonVariant::Destructive,
                            wctx,
                            move |_, cx| {
                                view.update(cx, |this, cx| {
                                    this.status_message = "Opened Privacy settings".into();
                                    cx.notify();
                                });
                            },
                        )),
                    ))
                    .child(alert(
                        "Theme tokens active",
                        "Every surface, radius, border, and semantic role updates live.",
                        SemanticTone::Primary,
                        wctx,
                        None,
                    )),
            )
            .child(widgets::card(
                wctx,
                div()
                    .flex()
                    .flex_col()
                    .gap_sm(&style)
                    .child(
                        div()
                            .flex()
                            .flex_row_dir(dir)
                            .items_center()
                            .justify_between()
                            .child(section_title("SEMANTIC BADGES & FOCUS RING", wctx))
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(wctx.theme.text_muted())
                                    .child(self.status_message.clone()),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row_dir(dir)
                            .flex_wrap()
                            .items_center()
                            .gap_sm(&style)
                            .child(badge(
                                "Default",
                                SemanticTone::Default,
                                BadgeVariant::Soft,
                                false,
                                wctx,
                            ))
                            .child(badge(
                                "Primary",
                                SemanticTone::Primary,
                                BadgeVariant::Solid,
                                false,
                                wctx,
                            ))
                            .child(badge(
                                "Secondary",
                                SemanticTone::Secondary,
                                BadgeVariant::Soft,
                                true,
                                wctx,
                            ))
                            .child(badge(
                                "Success",
                                SemanticTone::Success,
                                BadgeVariant::Soft,
                                true,
                                wctx,
                            ))
                            .child(badge(
                                "Warning",
                                SemanticTone::Warning,
                                BadgeVariant::Outline,
                                false,
                                wctx,
                            ))
                            .child(badge(
                                "Danger",
                                SemanticTone::Danger,
                                BadgeVariant::Solid,
                                false,
                                wctx,
                            ))
                            .child(widgets::focus_ring_preview("Focus Ring", wctx)),
                    ),
            ))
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

        let platform_label = match wctx.platform {
            VisualPlatform::MacOs => {
                if style.glass {
                    "macOS · Liquid Glass"
                } else {
                    "macOS · Solid"
                }
            }
            VisualPlatform::Windows => "Windows · WinUI 3",
            VisualPlatform::Linux => "Linux · COSMIC",
        };
        let appearance_label = if theme.appearance.is_dark() {
            "Dark"
        } else {
            "Light"
        };

        let preview_canvas = div()
            .id("theme-preview-canvas")
            .flex_1()
            .h_full()
            .overflow_y_scroll()
            .pt(px(28.))
            .pb(px(28.))
            .px(px(24.))
            .flex()
            .flex_col()
            .gap_md(&style)
            .child(
                div()
                    .flex()
                    .flex_row_dir(dir)
                    .items_center()
                    .justify_between()
                    .gap_sm(&style)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .text_size(px(18.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(colors.foreground)
                                    .child("Theme Preview"),
                            )
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(theme.text_muted())
                                    .child("Live Cap studio surfaces powered by cap-ui"),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row_dir(dir)
                            .items_center()
                            .gap(px(6.))
                            .child(badge(
                                platform_label,
                                SemanticTone::Default,
                                BadgeVariant::Soft,
                                false,
                                &wctx,
                            ))
                            .child(badge(
                                appearance_label,
                                SemanticTone::Primary,
                                BadgeVariant::Soft,
                                true,
                                &wctx,
                            )),
                    ),
            )
            .child(
                div()
                    .grid()
                    .grid_cols(2)
                    .gap_md(&style)
                    .child(self.render_recording_card(&wctx, cx))
                    .child(self.render_audio_mixer_card(&wctx, cx)),
            )
            .child(
                div()
                    .grid()
                    .grid_cols(2)
                    .gap_md(&style)
                    .child(self.render_export_card(&wctx, cx))
                    .child(self.render_sharing_card(&wctx, cx)),
            )
            .child(self.render_alerts_and_tokens_section(&wctx, cx));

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
                    .child(self.render_sidebar(&wctx, cx))
                    .child(preview_canvas),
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

        let bounds = Bounds::centered(None, size(px(1240.), px(840.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(gpui::TitlebarOptions {
                title: None,
                appears_transparent: true,
                traffic_light_position: Some(point(px(14.), px(14.))),
            }),
            window_min_size: Some(size(px(900.), px(600.))),
            ..Default::default()
        };
        let _ = cx.open_window_sync(options, |_, cx| cx.new(GalleryView::new));
        cx.activate(true);
    });
}
