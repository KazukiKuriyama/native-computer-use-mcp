pub mod recording;
pub mod state;

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone)]
pub struct ServerConfig {
    pub recordings_dir: Option<PathBuf>,
    pub indicator_enabled: bool,
    /// Hide every tool that moves the real pointer, sends real keystrokes or steals focus.
    pub background_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisplayInfo {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone)]
pub struct RgbImage {
    pub width: u32,
    pub height: u32,
    /// Packed 3-byte RGB pixels (skips alpha channel to cut capture memory/copy overhead).
    pub pixels: Vec<u8>,
}

#[derive(Debug, Clone, Serialize)]
pub struct WindowInfo {
    pub id: String,
    pub title: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct AppInfo {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct TreeNode {
    pub id: usize,
    pub parent: Option<usize>,
    pub role: String,
    pub name: String,
    pub actions: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BackendHealthEntry {
    pub available: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tools: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RecordingHealth {
    pub enabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct IndicatorHealth {
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct BackendStatus {
    pub desktop: BackendHealthEntry,
    pub accessibility: BackendHealthEntry,
    pub recording: RecordingHealth,
    pub indicator: IndicatorHealth,
}

#[derive(Debug, Clone, Copy)]
pub enum MouseAction {
    Move,
    Click,
    DoubleClick,
    RightClick,
    Drag { end: (i32, i32) },
    Scroll { lines: i32 },
}

pub const BACKGROUND_UNSUPPORTED: &str = "Background window control is not available on this OS yet.";

pub trait DesktopBackend {
    fn status(&mut self, request: bool) -> Result<String, String>;
    fn displays(&mut self) -> Result<Vec<DisplayInfo>, String>;
    fn front(&mut self) -> Result<String, String>;
    fn capture(&mut self, display: &DisplayInfo) -> Result<RgbImage, String>;
    fn focus(&mut self, title: &str) -> Result<(), String>;
    fn mouse(&mut self, action: MouseAction, start: (i32, i32)) -> Result<(), String>;
    fn type_text(&mut self, text: &str) -> Result<(), String>;
    fn key(&mut self, key: &str) -> Result<(), String>;

    // Background window control: never moves the real pointer or steals focus.
    fn window_list(&mut self) -> Result<Vec<WindowInfo>, String> {
        Err(BACKGROUND_UNSUPPORTED.to_string())
    }
    /// Screen-space rectangle of the whole window (including its frame).
    fn window_rect(&mut self, _id: &str) -> Result<DisplayInfo, String> {
        Err(BACKGROUND_UNSUPPORTED.to_string())
    }
    fn window_capture(&mut self, _id: &str) -> Result<(RgbImage, DisplayInfo), String> {
        Err(BACKGROUND_UNSUPPORTED.to_string())
    }
    fn window_mouse(&mut self, _id: &str, _action: MouseAction, _start: (i32, i32)) -> Result<(), String> {
        Err(BACKGROUND_UNSUPPORTED.to_string())
    }
    fn window_type(&mut self, _id: &str, _text: &str) -> Result<(), String> {
        Err(BACKGROUND_UNSUPPORTED.to_string())
    }
    fn window_key(&mut self, _id: &str, _key: &str) -> Result<(), String> {
        Err(BACKGROUND_UNSUPPORTED.to_string())
    }
}

pub trait AccessibilityBackend {
    fn status(&mut self) -> Result<Value, String>;
    fn windows(&mut self) -> Result<Vec<WindowInfo>, String>;
    fn activate(&mut self, window_id: &str) -> Result<(), String>;
    fn apps(&mut self, query: &str) -> Result<Vec<AppInfo>, String>;
    fn launch(&mut self, app_id: &str) -> Result<(), String>;
    fn tree(&mut self, window_id: &str) -> Result<Vec<TreeNode>, String>;
    fn invoke(&mut self, node_id: usize, action: &str) -> Result<(), String>;
    fn set_value(&mut self, node_id: usize, value: &Value) -> Result<(), String>;
}

pub trait IndicatorBackend {
    fn show(&mut self, label: &str);
    fn idle(&mut self);
}
