pub mod schema;

use std::io::Cursor;
use std::time::Instant;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use image::ImageEncoder;
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use serde_json::{Value, json};

use crate::core::recording::{Recorder, find_ffmpeg};
use crate::core::state::{CapturedFrame, SessionState, random_id, validate_text_input};
use crate::core::{
    AccessibilityBackend, BackendHealthEntry, BackendStatus, DesktopBackend, DisplayInfo,
    IndicatorBackend, IndicatorHealth, MouseAction, RecordingHealth, RgbImage, ServerConfig,
};
use crate::platform;

pub const SUPPORTED_VERSIONS: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
const MAX_IMAGE_WIDTH: u32 = 1600;

pub struct Server {
    helper: Option<platform::helper::Helper>,
    ext: schema::Extensions,
    desktop: Option<Box<dyn DesktopBackend>>,
    desktop_error: Option<String>,
    accessibility: Option<Box<dyn AccessibilityBackend>>,
    accessibility_error: Option<String>,
    indicator: Box<dyn IndicatorBackend>,
    indicator_enabled: bool,
    background_only: bool,
    recorder: Option<Recorder>,
    recording_reason: Option<String>,
    state: SessionState,
}

impl Server {
    pub fn new(config: ServerConfig) -> Self {
        let (desktop, desktop_error) = match platform::create_desktop() {
            Ok(backend) => (Some(backend), None),
            Err(err) => {
                eprintln!("desktop backend did not initialize: {err}");
                (None, Some(err))
            }
        };
        let (accessibility, accessibility_error) = match platform::create_accessibility() {
            Ok(backend) => (Some(backend), None),
            Err(err) => {
                eprintln!("accessibility backend did not initialize: {err}");
                (None, Some(err))
            }
        };

        let mut recording_reason = None;
        let recorder = match config.recordings_dir {
            Some(dir) => match find_ffmpeg() {
                Some(ffmpeg) => Some(Recorder::new(ffmpeg, dir)),
                None => {
                    recording_reason = Some("FFmpeg was not found on PATH.".to_string());
                    None
                }
            },
            None => None,
        };

        let indicator_enabled = config.indicator_enabled;
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        let indicator_enabled = indicator_enabled && platform::indicator_available();
        let indicator = platform::create_indicator(indicator_enabled);

        Self {
            helper: None,
            ext: schema::Extensions::default(),
            desktop,
            desktop_error,
            accessibility,
            accessibility_error,
            indicator,
            indicator_enabled,
            background_only: config.background_only,
            recorder,
            recording_reason,
            state: SessionState::default(),
        }
    }

    pub fn enable_extensions(&mut self) -> Result<(), String> {
        self.helper = platform::helper::Helper::start()?;
        self.ext.accessibility = self.helper.is_some();
        self.ext.portal = self.helper.as_ref().is_some_and(|h| h.portal);
        self.ext.xdotool = cfg!(target_os = "linux") && std::path::Path::new("/usr/bin/xdotool").is_file();
        if self.ext.portal {
            self.desktop = None;
            self.desktop_error = None;
        }
        if self.ext.accessibility {
            self.accessibility = None;
            self.accessibility_error = None;
        }
        Ok(())
    }

    fn tools(&self) -> Vec<Value> {
        schema::list_tools(self.desktop.is_some() || self.ext.portal,
            self.accessibility.is_some() || self.ext.accessibility,
            self.recorder.is_some(), self.background_only, self.ext)
    }

    pub fn backend_status(&self) -> BackendStatus {
        let tools = self.tools();
        let count = |group: &str| tools.iter()
            .filter(|t| schema::category(t["name"].as_str().unwrap()) == group).count();
        BackendStatus {
            desktop: BackendHealthEntry {
                available: self.desktop.is_some() || self.ext.portal,
                tools: (self.desktop.is_some() || self.ext.portal).then(|| count("desktop")),
                error: self.desktop_error.clone(),
            },
            accessibility: BackendHealthEntry {
                available: self.accessibility.is_some() || self.ext.accessibility,
                tools: (self.accessibility.is_some() || self.ext.accessibility).then(|| count("accessibility")),
                error: self.accessibility_error.clone(),
            },
            recording: RecordingHealth {
                enabled: self.recorder.is_some(),
                reason: self.recording_reason.clone(),
            },
            indicator: IndicatorHealth {
                enabled: self.indicator_enabled,
            },
        }
    }

    pub fn handle_line(&mut self, line: &str) -> Option<Value> {
        let message: Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(_) => return Some(jsonrpc_error(Value::Null, -32700, "Parse error")),
        };

        let id = message.get("id").cloned();
        let method = message.get("method").and_then(Value::as_str);

        let Some(method) = method else {
            return id.map(|req_id| jsonrpc_error(req_id, -32600, "Invalid Request"));
        };

        // Notifications have no id and expect no response.
        let id = id?;

        let response = match method {
            "initialize" => {
                let requested = message
                    .get("params")
                    .and_then(|p| p.get("protocolVersion"))
                    .and_then(Value::as_str)
                    .unwrap_or(SUPPORTED_VERSIONS[0]);
                let version = if SUPPORTED_VERSIONS.contains(&requested) {
                    requested
                } else {
                    SUPPORTED_VERSIONS[0]
                };
                let instructions = if self.background_only {
                    "Background-only mode. Use only the tools returned by tools/list."
                } else {
                    "Prefer available window and accessibility tools. Foreground input interrupts the user. Confirm the active target before sending input."
                };
                jsonrpc_ok(
                    id,
                    json!({
                        "protocolVersion": version,
                        "capabilities": { "tools": {} },
                        "serverInfo": {
                            "name": "desktop-control-mcp",
                            "version": env!("CARGO_PKG_VERSION"),
                        },
                        "instructions": instructions
                    }),
                )
            }
            "ping" => jsonrpc_ok(id, json!({})),
            "tools/list" => {
                let tools = self.tools();
                jsonrpc_ok(id, json!({ "tools": tools }))
            }
            "tools/call" => {
                let params = message.get("params").cloned().unwrap_or(Value::Null);
                if !params.is_object() && !params.is_null() {
                    return Some(jsonrpc_error(id, -32602, "Invalid params"));
                }
                let name = params.get("name").and_then(Value::as_str).unwrap_or("");
                let args = match params.get("arguments") {
                    None | Some(Value::Null) => json!({}),
                    Some(v) => v.clone(),
                };
                let result = self.call_tool(name, &args);
                jsonrpc_ok(id, result)
            }
            _ => jsonrpc_error(id, -32601, &format!("Method not found: {method}")),
        };

        Some(response)
    }

    fn call_tool(&mut self, name: &str, args: &Value) -> Value {
        if let Err(msg) = schema::validate_arguments(name, args) {
            return tool_error(&msg);
        }
        if self.background_only && schema::FOREGROUND_TOOLS.contains(&name) {
            return tool_error(
                "This tool is disabled by --background-only so the human can keep working. \
                 Use window_* or accessibility_* tools instead.",
            );
        }

        if !schema::supported(name, self.ext) {
            return tool_error("This tool is unavailable on this platform.");
        }

        #[cfg(any(target_os = "macos", target_os = "linux"))]
        if name != "desktop_mouse" && schema::FOREGROUND_TOOLS.contains(&name) && !self.ext.portal {
            if let Err(msg) = platform::ensure_idle() {
                return tool_error(&msg);
            }
        }
        let label = describe_action(name, args);
        if let Some(text) = &label {
            self.indicator.show(text);
        }

        let outcome = match name {
            "desktop_backend_status" => Ok(tool_json(&self.backend_status())),
            n if n.starts_with("desktop_record_") => self.call_recording(n, args),
            n if self.ext.portal && n.starts_with("desktop_") =>
                self.helper.as_mut().unwrap().call(name, args)
                    .map(|content| json!({"content": content, "isError": false})),
            n if self.ext.accessibility && n.starts_with("accessibility_") =>
                self.helper.as_mut().unwrap().call(name, args).map(|v| tool_json(&v)),
            n if n.starts_with("desktop_") => self.call_desktop(n, args),
            n if n.starts_with("window_") => self.call_window(n, args),
            n if n.starts_with("accessibility_") => self.call_accessibility(n, args),
            _ => Err(format!("Unknown tool: {name}")),
        };

        if label.is_some() {
            self.indicator.idle();
        }

        match outcome {
            Ok(val) => val,
            Err(msg) => tool_error(&msg),
        }
    }

    fn call_desktop(&mut self, name: &str, args: &Value) -> Result<Value, String> {
        let Some(backend) = self.desktop.as_mut() else {
            return Err("Desktop backend is unavailable.".to_string());
        };

        match name {
            "desktop_status" => {
                let request = args.get("request").and_then(Value::as_bool).unwrap_or(false);
                Ok(tool_text(&backend.status(request)?))
            }
            "desktop_screen" => {
                self.state.invalidate_frame();
                let index = args.get("display").and_then(Value::as_i64).unwrap_or(1);
                let displays = backend.displays()?;
                let index = usize::try_from(index)
                    .ok()
                    .filter(|i| (1..=displays.len()).contains(i))
                    .ok_or_else(|| "Invalid display".to_string())?;
                let display = displays[index - 1].clone();
                let (bytes, w, h) = encode_jpeg(backend.capture(&display)?)?;
                self.state.frame = Some(CapturedFrame {
                    display_index: index,
                    display,
                    width: w,
                    height: h,
                    captured_at: Instant::now(),
                });
                let front = backend.front().unwrap_or_default();
                Ok(image_result(
                    &format!("Display {index} of {}, ({w}, {h}), front: {front}", displays.len()),
                    &bytes,
                ))
            }
            "desktop_focus" => {
                self.state.invalidate_frame();
                backend.focus(require_str(args, "app")?)?;
                Ok(front_text(backend))
            }
            "desktop_mouse" => {
                let frame = self
                    .state
                    .frame
                    .clone()
                    .ok_or_else(|| "Call desktop_screen first".to_string())?;
                if !frame.is_fresh(Instant::now()) {
                    return Err("Stale screenshot. Call desktop_screen again".to_string());
                }
                let displays = backend.displays()?;
                if displays.get(frame.display_index.wrapping_sub(1)) != Some(&frame.display) {
                    return Err("Stale screenshot. Call desktop_screen again".to_string());
                }
                let (action, start) = parse_mouse(args, &frame)?;
                #[cfg(any(target_os = "macos", target_os = "linux"))]
                platform::ensure_idle()?;
                backend.mouse(action, start)?;
                Ok(front_text(backend))
            }
            "desktop_type" => {
                let text = require_str(args, "text")?;
                validate_text_input(text)?;
                backend.type_text(text)?;
                Ok(front_text(backend))
            }
            "desktop_key" => {
                backend.key(require_str(args, "key")?)?;
                Ok(front_text(backend))
            }
            _ => Err(format!("Unknown desktop tool: {name}")),
        }
    }

    fn call_window(&mut self, name: &str, args: &Value) -> Result<Value, String> {
        let Some(backend) = self.desktop.as_mut() else {
            return Err("Desktop backend is unavailable.".to_string());
        };

        if name == "window_list" {
            let listed = backend.window_list()?;
            let live: Vec<&str> = listed.iter().map(|w| w.id.as_str()).collect();
            self.state.window_frames.retain(|id, _| live.contains(&id.as_str()));
            return Ok(tool_json(&json!({ "windows": listed })));
        }

        let window = require_str(args, "window")?.to_string();
        match name {
            "window_screen" => {
                self.state.window_frames.remove(&window);
                let (raw, rect) = backend.window_capture(&window)?;
                let (bytes, w, h) = encode_jpeg(raw)?;
                self.state.window_frames.insert(
                    window,
                    CapturedFrame {
                        display_index: 0,
                        display: rect,
                        width: w,
                        height: h,
                        captured_at: Instant::now(),
                    },
                );
                Ok(image_result(
                    &format!("Window capture ({w}, {h}). Use these pixel coordinates with window_mouse."),
                    &bytes,
                ))
            }
            "window_mouse" => {
                let frame = self
                    .state
                    .window_frames
                    .get(&window)
                    .cloned()
                    .ok_or_else(|| "Call window_screen for this window first".to_string())?;
                if !frame.is_fresh(Instant::now()) || backend.window_rect(&window)? != frame.display {
                    self.state.window_frames.remove(&window);
                    return Err("Stale window capture. Call window_screen again".to_string());
                }
                let (action, start) = parse_mouse(args, &frame)?;
                backend.window_mouse(&window, action, start)?;
                Ok(tool_text("Sent to the window in the background."))
            }
            "window_type" => {
                let text = require_str(args, "text")?;
                validate_text_input(text)?;
                backend.window_type(&window, text)?;
                Ok(tool_text("Typed into the window in the background."))
            }
            "window_key" => {
                backend.window_key(&window, require_str(args, "key")?)?;
                Ok(tool_text("Sent to the window in the background."))
            }
            _ => Err(format!("Unknown window tool: {name}")),
        }
    }

    fn call_accessibility(&mut self, name: &str, args: &Value) -> Result<Value, String> {
        let Some(backend) = self.accessibility.as_mut() else {
            return Err("Accessibility backend is unavailable.".to_string());
        };

        match name {
            "accessibility_status" => Ok(tool_json(&backend.status()?)),
            "accessibility_windows" => {
                let listed = backend.windows()?;
                self.state.windows = listed
                    .iter()
                    .map(|w| (w.id.clone(), w.title.clone()))
                    .collect();
                Ok(tool_json(&json!({ "windows": listed })))
            }
            "accessibility_activate" => {
                self.state.invalidate_snapshot();
                let window_id = require_str(args, "window")?;
                if !self.state.windows.contains_key(window_id) {
                    return Err("Window unavailable. List windows again.".to_string());
                }
                backend.activate(window_id)?;
                Ok(tool_json(&json!({ "activated": true })))
            }
            "accessibility_apps" => {
                let matches = backend.apps(require_str(args, "query")?)?;
                self.state.apps = matches
                    .iter()
                    .map(|a| (a.id.clone(), a.name.clone()))
                    .collect();
                Ok(tool_json(&json!({ "apps": matches })))
            }
            "accessibility_launch" => {
                let app_id = require_str(args, "app")?;
                if !self.state.apps.contains_key(app_id) {
                    return Err("Search for the application before launching it.".to_string());
                }
                self.state.invalidate_snapshot();
                backend.launch(app_id)?;
                Ok(tool_json(&json!({ "launched": true })))
            }
            "accessibility_tree" => {
                self.state.invalidate_snapshot();
                let window_id = require_str(args, "window")?;
                if !self.state.windows.contains_key(window_id) {
                    return Err("Window unavailable. List windows again.".to_string());
                }
                let nodes = backend.tree(window_id)?;
                let token = random_id();
                self.state.snapshot_token = Some((token.clone(), Instant::now(), nodes.len()));
                Ok(tool_json(&json!({
                    "snapshot": token,
                    "nodes": nodes,
                    "node_limit": crate::core::state::MAX_TREE_NODES,
                    "depth_limit": crate::core::state::MAX_TREE_DEPTH,
                })))
            }
            "accessibility_invoke" => {
                let snapshot = require_str(args, "snapshot")?;
                let element = require_usize(args, "element")?;
                let action = require_str(args, "action")?;
                self.state.verify_snapshot(snapshot, element, Instant::now())?;
                self.state.invalidate_snapshot();
                backend.invoke(element, action)?;
                Ok(tool_json(&json!({ "invoked": action })))
            }
            "accessibility_set_value" => {
                let snapshot = require_str(args, "snapshot")?;
                let element = require_usize(args, "element")?;
                let value = args
                    .get("value")
                    .ok_or_else(|| "Missing argument: value".to_string())?;
                self.state.verify_snapshot(snapshot, element, Instant::now())?;
                self.state.invalidate_snapshot();
                backend.set_value(element, value)?;
                Ok(tool_json(&json!({ "updated": true })))
            }
            _ => Err(format!("Unknown accessibility tool: {name}")),
        }
    }

    fn call_recording(&mut self, name: &str, args: &Value) -> Result<Value, String> {
        let Some(recorder) = self.recorder.as_mut() else {
            return Err("Recording tools are disabled (start with --recordings-dir).".to_string());
        };
        match name {
            "desktop_record_status" => Ok(tool_json(&recorder.status())),
            "desktop_record_stop" => Ok(tool_json(&recorder.stop()?)),
            "desktop_record_start" => {
                let consent = args.get("consent").and_then(Value::as_bool).unwrap_or(false);
                let fps = args.get("fps").and_then(Value::as_i64).unwrap_or(30);
                Ok(tool_json(&recorder.start(consent, fps)?))
            }
            _ => Err(format!("Unknown recording tool: {name}")),
        }
    }
}

fn parse_mouse(args: &Value, frame: &CapturedFrame) -> Result<(MouseAction, (i32, i32)), String> {
    let start = frame.map_point(require_i32(args, "x")?, require_i32(args, "y")?)?;
    let action = match require_str(args, "action")? {
        "move" => MouseAction::Move,
        "click" => MouseAction::Click,
        "double_click" => MouseAction::DoubleClick,
        "right_click" => MouseAction::RightClick,
        "drag" => MouseAction::Drag {
            end: frame.map_point(require_i32(args, "endX")?, require_i32(args, "endY")?)?,
        },
        "scroll" => {
            let lines = require_i32(args, "lines")?;
            if !(1..=100).contains(&lines.abs()) {
                return Err("Supply 1 to 100 lines, negative for down".to_string());
            }
            MouseAction::Scroll { lines }
        }
        _ => return Err("Unknown action".to_string()),
    };
    Ok((action, start))
}

fn encode_jpeg(raw: RgbImage) -> Result<(Vec<u8>, u32, u32), String> {
    let rgb = image::RgbImage::from_raw(raw.width, raw.height, raw.pixels)
        .ok_or_else(|| "Captured image buffer size mismatch".to_string())?;
    let resized = if rgb.width() > MAX_IMAGE_WIDTH {
        let new_h = ((rgb.height() as u64 * MAX_IMAGE_WIDTH as u64) / rgb.width() as u64).max(1) as u32;
        image::imageops::resize(&rgb, MAX_IMAGE_WIDTH, new_h, FilterType::Triangle)
    } else {
        rgb
    };
    let (w, h) = (resized.width(), resized.height());
    let mut bytes = Vec::with_capacity(256 * 1024);
    JpegEncoder::new_with_quality(Cursor::new(&mut bytes), 86)
        .write_image(resized.as_raw(), w, h, image::ExtendedColorType::Rgb8)
        .map_err(|e| format!("JPEG encode failed: {e}"))?;
    Ok((bytes, w, h))
}

fn describe_action(name: &str, args: &Value) -> Option<String> {
    let s = |key: &str, max: usize| -> Option<String> {
        args.get(key).and_then(Value::as_str).map(|v| v.chars().take(max).collect())
    };
    let prefix = "AI Controlling Desktop";
    let background = "AI working in background";
    Some(match name {
        "desktop_screen" => format!("{prefix} · Capturing screen"),
        "desktop_focus" => format!("{prefix} · Focus {}", s("app", 32).unwrap_or_default()),
        "desktop_mouse" => {
            let action = s("action", 16).unwrap_or_else(|| "mouse".into());
            match (args.get("x").and_then(Value::as_i64), args.get("y").and_then(Value::as_i64)) {
                (Some(x), Some(y)) => format!("{prefix} · {action} ({x}, {y})"),
                _ => format!("{prefix} · {action}"),
            }
        }
        "desktop_type" => format!("{prefix} · Typing text"),
        "desktop_key" => format!("{prefix} · Key {}", s("key", 24).unwrap_or_default()),
        "window_screen" => format!("{background} · Capturing window"),
        "window_mouse" => format!("{background} · {}", s("action", 16).unwrap_or_default()),
        "window_type" => format!("{background} · Typing text"),
        "window_key" => format!("{background} · Key {}", s("key", 24).unwrap_or_default()),
        "accessibility_activate" => format!("{prefix} · Activating window"),
        "accessibility_launch" => format!("{prefix} · Launching app"),
        "accessibility_tree" => format!("{background} · Inspecting UI tree"),
        "accessibility_invoke" => format!("{background} · {}", s("action", 24).unwrap_or_default()),
        "accessibility_set_value" => format!("{background} · Updating UI value"),
        _ => return None,
    })
}

fn front_text(backend: &mut Box<dyn DesktopBackend>) -> Value {
    tool_text(&format!("Front: {}", backend.front().unwrap_or_default()))
}

fn require_str<'a>(args: &'a Value, key: &str) -> Result<&'a str, String> {
    args.get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("Invalid argument: {key}"))
}

fn require_i32(args: &Value, key: &str) -> Result<i32, String> {
    args.get(key)
        .and_then(Value::as_i64)
        .and_then(|v| i32::try_from(v).ok())
        .ok_or_else(|| format!("Invalid argument: {key}"))
}

fn require_usize(args: &Value, key: &str) -> Result<usize, String> {
    args.get(key)
        .and_then(Value::as_u64)
        .and_then(|v| usize::try_from(v).ok())
        .ok_or_else(|| format!("Invalid argument: {key}"))
}

fn jsonrpc_ok(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn jsonrpc_error(id: Value, code: i32, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

fn tool_text(text: &str) -> Value {
    json!({ "isError": false, "content": [{ "type": "text", "text": text }] })
}

fn image_result(text: &str, jpeg: &[u8]) -> Value {
    json!({
        "isError": false,
        "content": [
            { "type": "text", "text": text },
            { "type": "image", "mimeType": "image/jpeg", "data": BASE64.encode(jpeg) }
        ]
    })
}

fn tool_json<T: serde::Serialize>(data: &T) -> Value {
    tool_text(&serde_json::to_string(data).unwrap_or_else(|_| "{}".to_string()))
}

fn tool_error(message: &str) -> Value {
    json!({ "isError": true, "content": [{ "type": "text", "text": message }] })
}

#[allow(dead_code)]
fn _display_type_check(_: DisplayInfo) {}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_server(background_only: bool) -> Server {
        Server::new(ServerConfig {
            recordings_dir: None,
            indicator_enabled: false,
            background_only,
        })
    }

    fn call(server: &mut Server, name: &str, args: Value) -> Value {
        let req = json!({ "jsonrpc": "2.0", "id": 9, "method": "tools/call", "params": { "name": name, "arguments": args } });
        server.handle_line(&req.to_string()).unwrap()["result"].clone()
    }

    #[test]
    fn initializes_and_lists_tools() {
        let mut server = test_server(false);
        let init = server
            .handle_line(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#)
            .unwrap();
        assert_eq!(init["result"]["protocolVersion"], "2025-06-18");
        assert!(server.handle_line(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#).is_none());
        let ping = server.handle_line(r#"{"jsonrpc":"2.0","id":2,"method":"ping"}"#).unwrap();
        assert_eq!(ping["result"], json!({}));
        let unknown = server.handle_line(r#"{"jsonrpc":"2.0","id":3,"method":"unknown"}"#).unwrap();
        assert_eq!(unknown["error"]["code"], -32601);
        let bad = server.handle_line("{not json").unwrap();
        assert_eq!(bad["error"]["code"], -32700);
    }

    #[test]
    fn validates_tool_arguments_like_python_server() {
        let mut server = test_server(false);
        let cases = [
            ("desktop_status", json!({ "request": 1 }), "Invalid argument"),
            ("desktop_screen", json!([]), "Expected an arguments object"),
            ("desktop_screen", json!({ "display": false }), "Invalid argument"),
            ("desktop_key", json!({}), "missing argument"),
            ("desktop_type", json!({ "text": 23 }), "Invalid argument"),
            ("desktop_focus", json!({ "app": "example", "extra": "" }), "Invalid argument"),
            ("unknown", json!({}), "Unknown tool"),
        ];
        for (name, args, expected) in cases {
            let res = call(&mut server, name, args);
            assert_eq!(res["isError"], true, "{name}");
            assert!(res["content"][0]["text"].as_str().unwrap().contains(expected), "{name}: {res}");
        }
    }

    #[test]
    fn mouse_requires_a_capture_first() {
        let mut server = test_server(false);
        if server.desktop.is_none() {
            return;
        }
        let res = call(&mut server, "desktop_mouse", json!({ "action": "move", "x": 1, "y": 2 }));
        assert!(res["content"][0]["text"].as_str().unwrap().contains("desktop_screen first"));
        if !schema::supported("window_mouse", server.ext) {
            return;
        }
        let res = call(&mut server, "window_mouse", json!({ "window": "nope", "action": "click", "x": 1, "y": 2 }));
        assert!(res["content"][0]["text"].as_str().unwrap().contains("window_screen"));
    }

    #[test]
    fn background_only_refuses_foreground_tools() {
        let mut server = test_server(true);
        let res = call(&mut server, "desktop_key", json!({ "key": "enter" }));
        assert_eq!(res["isError"], true);
        assert!(res["content"][0]["text"].as_str().unwrap().contains("--background-only"));
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn macos_rejects_untargeted_input() {
        let mut server = test_server(false);
        for (name, args) in [
            ("window_type", json!({"window":"invalid", "text":"test"})),
            ("window_key", json!({"window":"invalid", "key":"enter"})),
        ] {
            let res = call(&mut server, name, args);
            assert_eq!(res["isError"], true);
            assert!(res["content"][0]["text"].as_str().unwrap().contains("unavailable"));
        }
    }

    #[test]
    fn reports_backend_status() {
        let mut server = test_server(false);
        let res = call(&mut server, "desktop_backend_status", json!({}));
        assert_eq!(res["isError"], false);
        let body: Value = serde_json::from_str(res["content"][0]["text"].as_str().unwrap()).unwrap();
        assert!(body.get("desktop").is_some());
        assert!(body.get("accessibility").is_some());
        assert_eq!(body["recording"]["enabled"], false);
    }
}
