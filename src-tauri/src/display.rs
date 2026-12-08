//! Windows Text size → webview zoom (specs/007-release-hardening research.md R9).
//!
//! WebView2 follows display scaling but not the separate accessibility Text size
//! (Settings → Accessibility → Text size), so the app reads it and zooms the page to match.

/// The Text size when the setting has never been changed.
pub const DEFAULT_PERCENT: u32 = 100;
/// The largest Text size Windows offers.
pub const MAX_PERCENT: u32 = 225;

/// A stored value as a usable percentage: missing means 100; out-of-range values are clamped.
pub fn clamp_percent(raw: Option<u32>) -> u32 {
    raw.unwrap_or(DEFAULT_PERCENT)
        .clamp(DEFAULT_PERCENT, MAX_PERCENT)
}

/// The current Text size, 100–225.
pub fn text_scale_percent() -> u32 {
    #[cfg(windows)]
    {
        let raw = windows_registry::CURRENT_USER
            .open(r"Software\Microsoft\Accessibility")
            .and_then(|key| key.get_u32("TextScaleFactor"))
            .ok();
        clamp_percent(raw)
    }
    #[cfg(not(windows))]
    {
        DEFAULT_PERCENT
    }
}

/// The webview zoom for a percentage.
pub fn zoom_factor(percent: u32) -> f64 {
    f64::from(percent) / 100.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_and_out_of_range_values_are_clamped() {
        assert_eq!(clamp_percent(None), 100);
        assert_eq!(clamp_percent(Some(0)), 100);
        assert_eq!(clamp_percent(Some(99)), 100);
        assert_eq!(clamp_percent(Some(150)), 150);
        assert_eq!(clamp_percent(Some(225)), 225);
        assert_eq!(clamp_percent(Some(500)), 225);
    }

    #[test]
    fn the_zoom_is_the_percentage_as_a_factor() {
        assert_eq!(zoom_factor(100), 1.0);
        assert_eq!(zoom_factor(150), 1.5);
        assert_eq!(zoom_factor(200), 2.0);
    }

    #[test]
    fn the_setting_reads_as_a_valid_percentage() {
        let percent = text_scale_percent();
        assert!((DEFAULT_PERCENT..=MAX_PERCENT).contains(&percent));
    }
}
