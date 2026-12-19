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
