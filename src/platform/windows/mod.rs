mod accessibility;
mod desktop;
mod indicator;

use crate::core::{AccessibilityBackend, DesktopBackend, IndicatorBackend};

pub fn create_desktop() -> Result<Box<dyn DesktopBackend>, String> {
    desktop::WindowsDesktop::new().map(|d| Box::new(d) as Box<dyn DesktopBackend>)
}

pub fn create_accessibility() -> Result<Box<dyn AccessibilityBackend>, String> {
    accessibility::WindowsAccessibility::new().map(|a| Box::new(a) as Box<dyn AccessibilityBackend>)
}

pub fn create_indicator(enabled: bool) -> Box<dyn IndicatorBackend> {
    indicator::create(enabled)
}

/// Convert a UTF-16 buffer (possibly NUL terminated) into a Rust string.
pub(crate) fn wide_to_string(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

pub(crate) fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}
