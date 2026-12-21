use std::sync::{
    OnceLock,
    atomic::{AtomicBool, AtomicU8, Ordering},
};

use gpui::{App, LayoutDirection};

include!(concat!(env!("OUT_DIR"), "/i18n.rs"));

pub const SETTING_KEY: &str = "uiLanguage";
/// Wins over the setting and the system language, for example
/// `CAP_GPUI_LOCALE=ja` (or `pseudo` in a debug build).
pub const LOCALE_ENV: &str = "CAP_GPUI_LOCALE";
pub const RTL_ENV: &str = "CAP_GPUI_RTL";
const SYSTEM_SETTING: &str = "system";

static CURRENT: AtomicU8 = AtomicU8::new(Locale::En as u8);
static PREFERENCE_IS_SYSTEM: AtomicBool = AtomicBool::new(true);
static DIRECTION_OVERRIDE: AtomicU8 = AtomicU8::new(0);

fn index() -> usize {
    CURRENT.load(Ordering::Relaxed) as usize
}

pub fn current() -> Locale {
    Locale::ALL[index()]
}

/// A number for a translated sentence, with the decimal comma French,
/// Spanish and German write (`1,5 GB`).
pub fn decimal(value: impl std::fmt::Display) -> String {
    let text = value.to_string();
    match current() {
        Locale::Fr | Locale::Es | Locale::De => text.replace('.', ","),
        _ => text,
    }
}

/// What the language picker stores: follow the system, or one catalog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preference {
    System,
    Fixed(Locale),
}

impl Preference {
    /// Absent, `"system"` and codes this build has no catalog for (written by
    /// a newer build, or `pseudo` from a debug one) all follow the system.
    /// The stored value is left as it is until the picker writes a new one.
    pub fn from_setting(value: Option<&str>) -> Self {
        value
            .and_then(Locale::from_code)
            .map_or(Self::System, Self::Fixed)
    }

    pub fn setting(self) -> &'static str {
        match self {
            Self::System => SYSTEM_SETTING,
            Self::Fixed(locale) => locale.code(),
        }
    }

    /// Picker order: System default, then every catalog.
    pub fn options() -> impl Iterator<Item = Self> {
        std::iter::once(Self::System).chain(Locale::ALL.into_iter().map(Self::Fixed))
    }
}

/// Before the first lookup: `main` calls this ahead of the theme, menus and
/// tray.
pub fn init(setting: Option<&str>) {
    let preference = Preference::from_setting(setting);
    PREFERENCE_IS_SYSTEM.store(matches!(preference, Preference::System), Ordering::Relaxed);
    set(resolve(preference));
}

pub fn parse_rtl_override(value: &str) -> Option<LayoutDirection> {
    match value.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" | "rtl" => Some(LayoutDirection::Rtl),
        "0" | "false" | "no" | "off" | "ltr" => Some(LayoutDirection::Ltr),
        _ => None,
    }
}

pub fn is_rtl_tag(tag: &str) -> bool {
    let tag = tag.split(['.', '@']).next().unwrap_or_default();
    let mut subtags = tag.split(['-', '_']).filter(|subtag| !subtag.is_empty());
    let Some(language) = subtags.next() else {
        return false;
    };

    for subtag in subtags {
        if subtag.len() == 4 && subtag.bytes().all(|byte| byte.is_ascii_alphabetic()) {
            return matches!(
                subtag.to_ascii_lowercase().as_str(),
                "arab"
                    | "hebr"
                    | "syrc"
                    | "thaa"
                    | "nkoo"
                    | "adlm"
                    | "mend"
                    | "rohg"
                    | "samr"
                    | "mand"
            );
        }
    }

    matches!(
        language.to_ascii_lowercase().as_str(),
        "ar" | "arc"
            | "ckb"
            | "dv"
            | "fa"
            | "he"
            | "iw"
            | "ji"
            | "khw"
            | "ks"
            | "ps"
            | "sd"
            | "syr"
            | "ug"
            | "ur"
            | "yi"
    )
}

fn current_preference() -> Preference {
    if PREFERENCE_IS_SYSTEM.load(Ordering::Relaxed) {
        Preference::System
    } else {
        Preference::Fixed(current())
    }
}

fn load_direction_override() -> Option<LayoutDirection> {
    match DIRECTION_OVERRIDE.load(Ordering::Relaxed) {
        1 => Some(LayoutDirection::Ltr),
        2 => Some(LayoutDirection::Rtl),
        _ => None,
    }
}

fn store_direction_override(direction: Option<LayoutDirection>) {
    let encoded = match direction {
        None => 0,
        Some(LayoutDirection::Ltr) => 1,
        Some(LayoutDirection::Rtl) => 2,
    };
    DIRECTION_OVERRIDE.store(encoded, Ordering::Relaxed);
}

fn system_locales() -> &'static [String] {
    static LOCALES: OnceLock<Vec<String>> = OnceLock::new();
    LOCALES.get_or_init(|| sys_locale::get_locales().collect())
}

fn resolve_layout_direction(
    env_rtl: Option<&str>,
    runtime_override: Option<LayoutDirection>,
    env_locale: Option<&str>,
    preference: Preference,
    system_locales: &[String],
    platform_direction: LayoutDirection,
) -> LayoutDirection {
    if let Some(direction) = env_rtl.and_then(parse_rtl_override) {
        return direction;
    }
    if let Some(direction) = runtime_override {
        return direction;
    }
    if let Some(tag) = env_locale.filter(|tag| !tag.trim().is_empty()) {
        return if is_rtl_tag(tag) {
            LayoutDirection::Rtl
        } else {
            LayoutDirection::Ltr
        };
    }
    match preference {
        Preference::Fixed(locale) => {
            if is_rtl_tag(locale.code()) {
                LayoutDirection::Rtl
            } else {
                LayoutDirection::Ltr
            }
        }
        Preference::System => {
            if platform_direction.is_rtl()
                || system_locales.first().is_some_and(|tag| is_rtl_tag(tag))
            {
                LayoutDirection::Rtl
            } else {
                LayoutDirection::Ltr
            }
        }
    }
}

pub fn layout_direction(cx: &App) -> LayoutDirection {
    let env_rtl = std::env::var(RTL_ENV).ok();
    let env_locale = std::env::var(LOCALE_ENV).ok();
    resolve_layout_direction(
        env_rtl.as_deref(),
        load_direction_override(),
        env_locale.as_deref(),
        current_preference(),
        system_locales(),
        cx.system_layout_direction(),
    )
}

pub fn sync_layout_direction(cx: &mut App) {
    let direction = layout_direction(cx);
    if cx.layout_direction() != direction {
        tracing::info!(?direction, "ui layout direction changed");
        cx.set_layout_direction(direction);
    }
}

pub fn toggle_layout_direction(cx: &mut App) -> LayoutDirection {
    let next = if cx.layout_direction().is_rtl() {
        LayoutDirection::Ltr
    } else {
        LayoutDirection::Rtl
    };
    store_direction_override(Some(next));
    tracing::info!(?next, "toggled ui layout direction");
    cx.set_layout_direction(next);
    next
}

pub fn resolve(preference: Preference) -> Locale {
    if let Some(locale) = std::env::var(LOCALE_ENV)
        .ok()
        .as_deref()
        .and_then(match_tag)
    {
        return locale;
    }
    resolve_preference(preference, system)
}

fn resolve_preference(preference: Preference, system: impl FnOnce() -> Locale) -> Locale {
    match preference {
        Preference::Fixed(locale) => locale,
        Preference::System => system(),
    }
}

/// The first of the user's preferred system languages that has a catalog,
/// read once: the picker labels its System default row with it every render.
pub fn system() -> Locale {
    static SYSTEM: OnceLock<Locale> = OnceLock::new();
    *SYSTEM.get_or_init(|| first_supported(sys_locale::get_locales()))
}

fn first_supported(tags: impl IntoIterator<Item = String>) -> Locale {
    tags.into_iter()
        .find_map(|tag| match_tag(&tag))
        .unwrap_or(Locale::En)
}

/// A BCP 47 (`zh-Hans-CN`) or POSIX (`de_DE.UTF-8`) tag to a catalog, by
/// language subtag. Simplified Chinese (`Hans`, `CN`, `SG`, or no qualifier)
/// is `zh-CN`. Traditional Chinese has no catalog, so it returns `None` and
/// the next preferred language is tried rather than showing Simplified.
fn match_tag(tag: &str) -> Option<Locale> {
    let tag = tag.split(['.', '@']).next().unwrap_or_default();
    let mut subtags = tag.split(['-', '_']).filter(|subtag| !subtag.is_empty());
    let language = subtags.next()?;
    if language.eq_ignore_ascii_case("zh") {
        for subtag in subtags {
            if ["hans", "cn", "sg"]
                .iter()
                .any(|simplified| subtag.eq_ignore_ascii_case(simplified))
            {
                return Some(Locale::ZhCn);
            }
            if ["hant", "tw", "hk", "mo"]
                .iter()
                .any(|traditional| subtag.eq_ignore_ascii_case(traditional))
            {
                return None;
            }
        }
        return Some(Locale::ZhCn);
    }
    Locale::ALL
        .into_iter()
        .find(|locale| locale.code().eq_ignore_ascii_case(language))
}

fn set(locale: Locale) {
    CURRENT.store(locale as u8, Ordering::Relaxed);
}

/// Switch languages without a restart. Rendered text reads the new tables on
/// the next frame; the menu bar and the tray hold their strings natively, so
/// they are rebuilt, and every window is redrawn past its view caches.
pub fn apply(preference: Preference, cx: &mut App) {
    PREFERENCE_IS_SYSTEM.store(matches!(preference, Preference::System), Ordering::Relaxed);
    let locale = resolve(preference);
    let locale_changed = locale != current();
    if locale_changed {
        set(locale);
        tracing::info!(locale = locale.code(), "ui language changed");
        crate::menus::refresh(cx);
        crate::tray::refresh_menu(cx);
    }
    sync_layout_direction(cx);
    if locale_changed {
        cx.refresh_windows();
    }
}

pub mod messages;

#[cfg(test)]
mod dialogs_surface_tests;
#[cfg(test)]
mod editor_panels_surface_tests;
#[cfg(test)]
mod editor_shell_surface_tests;
#[cfg(test)]
mod settings_surface_tests;
#[cfg(test)]
mod surface_tests;
#[cfg(test)]
mod tests;
