use serde_json::Value;

use crate::core::{
    AccessibilityBackend, AppInfo, DesktopBackend, DisplayInfo, IndicatorBackend, MouseAction,
    RgbaImage, TreeNode, WindowInfo,
};

const DESKTOP_MSG: &str = "Whole-desktop backend is not yet ported to Rust for this OS.";
const A11Y_MSG: &str = "Accessibility backend is not yet ported to Rust for this OS.";

pub struct NoopIndicator;

impl IndicatorBackend for NoopIndicator {
    fn show(&mut self, _label: &str) {}
    fn idle(&mut self) {}
}

pub fn create_desktop() -> Result<Box<dyn DesktopBackend>, String> {
    Err(DESKTOP_MSG.to_string())
}

pub fn create_accessibility() -> Result<Box<dyn AccessibilityBackend>, String> {
    Err(A11Y_MSG.to_string())
}

pub fn create_indicator(_enabled: bool) -> Box<dyn IndicatorBackend> {
    Box::new(NoopIndicator)
}

// Keep the trait imports referenced on platforms without a backend yet.
#[allow(dead_code)]
fn _assert_types(_: DisplayInfo, _: MouseAction, _: RgbaImage, _: TreeNode, _: WindowInfo, _: AppInfo, _: Value) {}
