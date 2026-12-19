# Cap Desktop GPUI Redesign Notes

## Conversion & FFI Deduplication Pass (Follow-Up)

Shared macOS AppKit/Foundation conversion traits live in `src/platform/macos/convert.rs` (starting with `SrgbColor`, `TryFrom<&NSColor>`, `From<SrgbColor> for Retained<NSColor>`, and `NsColorExt`).

**TODO (dedicated cleanup pass):** Audit existing macOS FFI code across `src/platform.rs` and `src/platform/macos_*` and replace duplicate ad-hoc conversions (`NSColor` ↔ `Rgba`/`Hsla`, `NSRect` ↔ `Bounds`, `CGColor`, etc.) with shared `From` / `TryFrom` implementations in `src/platform/macos/convert.rs`.

## Linux Desktop Environment (DE) Integration Roadmap

Linux desktop environments vary widely (GNOME/Adwaita, KDE Plasma/Breeze, COSMIC, tiling WMs). Instead of hardcoding Adwaita assumptions:

- `VisualPlatform::Linux` pairs with `LinuxDesktop` (`Adwaita`, `Breeze`, `Cosmic`, `Generic`), detected via `XDG_CURRENT_DESKTOP` / `XDG_SESSION_DESKTOP` and overridable under `--features cap-ui-tuning`.
- Future live DE settings should flow through the XDG Desktop Portal (`org.freedesktop.portal.Settings` via `ashpd`, already in `Cargo.toml`):
  - `org.freedesktop.appearance` → `color-scheme`, `accent-color`, `contrast`
  - Window button layout (`close,minimize,maximize` side & order) via DE settings / portal
  - System UI font via portal / `fontconfig` sans-serif resolution

## Next Steps (Post-Point 2)

1. **Unified `CapUI Tuning` Window (`src/dev/cap_ui_tuning.rs`, `--features cap-ui-tuning`)**:
   - Wire live controls for `AccentSource` (`System` / `Cap` / `Custom`), `FontChoice` (`System` / `Geist`), independent Light & Dark `ThemePresetId` pickers, `VisualPlatform` (`MacOs` / `Windows` / `Linux`), `LinuxDesktop` (`Adwaita` / `Breeze` / `Cosmic` / `Generic`), and `LayoutDirection` (`Ltr` / `Rtl`).
2. **Wire Backdrop & Focus Rings into App Windows**:
   - Mount `ui::backdrop::backdrop_layer(&theme)` and call `platform::apply_native_window_background(&native)` on Editor, Settings, and other non-material windows so the Default Cap theme shows live `NSColor::windowBackgroundColor()` (with wallpaper tinting) and custom gradient presets render underneath GPUI content/filters with zero banding.
   - Migrate remaining `keyboard_nav::ring` callers to `keyboard_nav::ring_for(el, &theme, visual_platform(cx))` and wire `Theme::accent` into `EditorPalette` and Settings controls.
3. **AppKit `NativeToolbarBackend` Implementation (`src/platform/macos/toolbar.rs`)**:
   - Implement `NativeToolbarBackend` backed by `NSToolbar` for `ToolbarPresentation::AppKit`, so switching `VisualPlatform` to `Windows` or `Linux` in `CapUI Tuning` cleanly detaches `NSToolbar` and renders `render_cap_toolbar`.
4. **macOS FFI Conversion Deduplication Pass**:
   - Replace duplicate `NSColor` / `CGColor` / `NSRect` conversions across `src/platform.rs` and `src/platform/macos_*` with shared `From` / `TryFrom` traits in `src/platform/macos/convert.rs`.
5. **Standalone GPUI Test Target Cleanup**:
   - Fix pre-existing `Keystroke::parse(&'static str)` test-only errors on `feat/gpui-standalone-migration` so `cargo test -p cap-desktop-gpui --bin cap-gpui` runs green.
6. **Phase 2 Platform & Persistence**:
   - Wire Linux XDG Desktop Portal (`ashpd`) for live `accent-color` / `color-scheme` / DE hints and Windows `UISettings` / `WM_DWMCOLORIZATIONCOLORCHANGED`.
   - Build the dedicated Settings `Appearance` page and decide persistence (`store.json` vs `NSUserDefaults` on macOS / Registry on Windows).

