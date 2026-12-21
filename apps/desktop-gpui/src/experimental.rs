use std::sync::OnceLock;
#[cfg(feature = "experimental-redesign")]
use std::sync::atomic::{AtomicBool, Ordering};

pub const UNLOCK_DEFAULTS_KEY: &str = "_CapEnableExperimentalDesktopRedesignOption";
pub const UNLOCK_ENV_VAR: &str = "CAP_EXPERIMENTAL_DESKTOP_REDESIGN";

fn env_var_enables(val: Option<&str>) -> bool {
    val.is_some_and(|v| {
        let v = v.trim();
        v == "1" || v.eq_ignore_ascii_case("true")
    })
}

fn defaults_unlocked() -> bool {
    #[cfg(target_os = "macos")]
    {
        use objc2_foundation::{NSString, NSUserDefaults};
        NSUserDefaults::standardUserDefaults().boolForKey(&NSString::from_str(UNLOCK_DEFAULTS_KEY))
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

pub fn is_desktop_redesign_unlocked() -> bool {
    if cfg!(feature = "experimental-redesign") {
        return true;
    }
    static UNLOCKED: OnceLock<bool> = OnceLock::new();
    *UNLOCKED.get_or_init(|| {
        env_var_enables(std::env::var(UNLOCK_ENV_VAR).ok().as_deref()) || defaults_unlocked()
    })
}

#[cfg(feature = "experimental-redesign")]
fn cached_redesign_setting() -> &'static AtomicBool {
    static ENABLED: OnceLock<AtomicBool> = OnceLock::new();
    ENABLED.get_or_init(|| {
        let enabled = crate::store::GeneralSettings::load().experimental_desktop_redesign;
        cap_ui::solarium_controls::set_solarium_default(is_desktop_redesign_unlocked() && enabled);
        AtomicBool::new(enabled)
    })
}

pub fn is_desktop_redesign_enabled_cached() -> bool {
    #[cfg(feature = "experimental-redesign")]
    {
        is_desktop_redesign_unlocked() && cached_redesign_setting().load(Ordering::Relaxed)
    }
    #[cfg(not(feature = "experimental-redesign"))]
    {
        false
    }
}

pub fn sync_redesign_defaults(enabled: bool) {
    cap_ui::solarium_controls::set_solarium_default(enabled);
    #[cfg(all(target_os = "macos", feature = "gpui-continuous-corners"))]
    gpui::set_default_corner_curve(if enabled {
        gpui::CornerCurve::Continuous
    } else {
        gpui::CornerCurve::Circular
    });
}

pub fn set_desktop_redesign_enabled_cached(enabled: bool) {
    #[cfg(feature = "experimental-redesign")]
    {
        cached_redesign_setting().store(enabled, Ordering::Relaxed);
        sync_redesign_defaults(is_desktop_redesign_unlocked() && enabled);
    }
    #[cfg(not(feature = "experimental-redesign"))]
    let _ = enabled;
}

#[macro_export]
macro_rules! cfg_redesign {
    (feature = $feat:literal, { $($item:item)* }) => {
        $(
            #[cfg(all(feature = "experimental-redesign", feature = $feat))]
            $item
        )*
    };
    ({ $($item:item)* }) => {
        $crate::cfg_redesign!(feature = "experimental-redesign", { $($item)* });
    };
    ($($item:item)*) => {
        $crate::cfg_redesign!(feature = "experimental-redesign", { $($item)* });
    };
}

#[macro_export]
macro_rules! cfg_redesign_expr {
    (feature = $feat:literal, $new:expr, $fallback:expr) => {{
        #[cfg(all(feature = "experimental-redesign", feature = $feat))]
        {
            $new
        }
        #[cfg(not(all(feature = "experimental-redesign", feature = $feat)))]
        {
            $fallback
        }
    }};
    ($new:expr, $fallback:expr) => {
        $crate::cfg_redesign_expr!(feature = "experimental-redesign", $new, $fallback)
    };
}

#[macro_export]
macro_rules! if_redesign {
    (feature = $feat:literal, $enabled:expr, { $($new:tt)* }, { $($fallback:tt)* }) => {{
        #[cfg(all(feature = "experimental-redesign", feature = $feat))]
        {
            if $enabled { $($new)* } else { $($fallback)* }
        }
        #[cfg(not(all(feature = "experimental-redesign", feature = $feat)))]
        {
            let _ = $enabled;
            { $($fallback)* }
        }
    }};
    ($enabled:expr, { $($new:tt)* }, { $($fallback:tt)* }) => {
        $crate::if_redesign!(feature = "experimental-redesign", $enabled, { $($new)* }, { $($fallback)* })
    };
}

#[macro_export]
macro_rules! apply_redesign {
    ($el:expr, $enabled:expr, feature = $feat:literal, $f:expr) => {{
        #[cfg(all(feature = "experimental-redesign", feature = $feat))]
        {
            let el = $el;
            if $enabled { ($f)(el) } else { el }
        }
        #[cfg(not(all(feature = "experimental-redesign", feature = $feat)))]
        {
            let _ = $enabled;
            $el
        }
    }};
    ($el:expr, $enabled:expr, $f:expr) => {
        $crate::apply_redesign!($el, $enabled, feature = "experimental-redesign", $f)
    };
}

#[macro_export]
macro_rules! if_solarium {
    ({ $($solarium:tt)* }, { $($fallback:tt)* }) => {{
        if $crate::platform::glass_lens::is_solarium_os() {
            $($solarium)*
        } else {
            $($fallback)*
        }
    }};
    ({ $($solarium:tt)* }) => {{
        if $crate::platform::glass_lens::is_solarium_os() {
            $($solarium)*
        }
    }};
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_var_parsing() {
        assert!(env_var_enables(Some("1")));
        assert!(env_var_enables(Some("true")));
        assert!(env_var_enables(Some("TRUE")));
        assert!(env_var_enables(Some(" True ")));
        assert!(!env_var_enables(Some("0")));
        assert!(!env_var_enables(Some("")));
        assert!(!env_var_enables(Some("yes")));
        assert!(!env_var_enables(None));
    }

    #[test]
    fn redesign_macros_select_expected_branches() {
        cfg_redesign! { const GATED: u8 = 1; }
        cfg_redesign!(feature = "experimental-redesign", {
            const GATED_FEATURE: u8 = 2;
        });
        #[cfg(feature = "experimental-redesign")]
        assert_eq!(GATED + GATED_FEATURE, 3);

        let expected = cfg!(feature = "experimental-redesign");
        assert_eq!(cfg_redesign_expr!(true, false), expected);
        assert_eq!(
            if_redesign!(true, { 1 }, { 2 }),
            if expected { 1 } else { 2 }
        );
        assert_eq!(if_redesign!(false, { 1 }, { 2 }), 2);
        assert_eq!(
            apply_redesign!(1, true, |v| v + 10),
            if expected { 11 } else { 1 }
        );
        assert_eq!(apply_redesign!(1, false, |v| v + 10), 1);
    }
}
