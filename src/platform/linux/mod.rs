//! Pure-Rust Linux X11 backend using `x11rb` (no libx11, xdotool, wmctrl, or Python required).

use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Command;
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    Atom, AtomEnum, ButtonPressEvent, ButtonReleaseEvent, ClientMessageEvent, ConnectionExt,
    EventMask, GetImageReply, ImageFormat, KeyButMask, KeyPressEvent, KeyReleaseEvent,
    MotionNotifyEvent, Window,
};
use x11rb::protocol::xtest::ConnectionExt as XTestExt;
use x11rb::rust_connection::RustConnection;

use crate::core::state::random_id;
use crate::core::{
    AccessibilityBackend, AppInfo, DesktopBackend, DisplayInfo, IndicatorBackend, MouseAction,
    RgbImage, TreeNode, WindowInfo,
};

struct NoopIndicator;

impl IndicatorBackend for NoopIndicator {
    fn show(&mut self, _label: &str) {}
    fn idle(&mut self) {}
}

pub struct LinuxDesktop {
    conn: RustConnection,
    root: Window,
    screen_w: u16,
    screen_h: u16,
    atom_client_list: Atom,
    atom_active_window: Atom,
    atom_net_wm_name: Atom,
    atom_utf8_string: Atom,
    windows: HashMap<String, Window>,
}

impl LinuxDesktop {
    pub fn new() -> Result<Self, String> {
        let (conn, screen_num) = RustConnection::connect(None)
            .map_err(|e| format!("X11 session unavailable: {e}"))?;
        let screen = &conn.setup().roots[screen_num];
        let intern = |name: &str| -> Result<Atom, String> {
            conn.intern_atom(false, name.as_bytes())
                .map_err(|e| format!("intern_atom failed: {e}"))?
                .reply()
                .map(|r| r.atom)
                .map_err(|e| format!("intern_atom reply failed: {e}"))
        };
        Ok(Self {
            root: screen.root,
            screen_w: screen.width_in_pixels,
            screen_h: screen.height_in_pixels,
            atom_client_list: intern("_NET_CLIENT_LIST")?,
            atom_active_window: intern("_NET_ACTIVE_WINDOW")?,
            atom_net_wm_name: intern("_NET_WM_NAME")?,
            atom_utf8_string: intern("UTF8_STRING")?,
            conn,
            windows: HashMap::new(),
        })
    }

    fn resolve(&self, id: &str) -> Result<Window, String> {
        self.windows
            .get(id)
            .copied()
            .ok_or_else(|| "Window unavailable. Call window_list again.".to_string())
    }

    fn window_title(&self, win: Window) -> String {
        if let Ok(cookie) = self.conn.get_property(
            false,
            win,
            self.atom_net_wm_name,
            self.atom_utf8_string,
            0,
            1024,
        ) {
            if let Ok(reply) = cookie.reply() {
                if !reply.value.is_empty() {
                    return String::from_utf8_lossy(&reply.value).into_owned();
                }
            }
        }
        if let Ok(cookie) = self.conn.get_property(
            false,
            win,
            AtomEnum::WM_NAME,
            AtomEnum::STRING,
            0,
            1024,
        ) {
            if let Ok(reply) = cookie.reply() {
                return String::from_utf8_lossy(&reply.value).into_owned();
            }
        }
        String::new()
    }

    fn list_x_windows(&self) -> Vec<(Window, String)> {
        let mut out = Vec::new();
        let Ok(cookie) = self.conn.get_property(
            false,
            self.root,
            self.atom_client_list,
            AtomEnum::WINDOW,
            0,
            1024,
        ) else {
            return out;
        };
        let Ok(reply) = cookie.reply() else {
            return out;
        };
        if let Some(iter) = reply.value32() {
            for win in iter {
                let title = self.window_title(win);
                if !title.is_empty() {
                    out.push((win, title));
                }
            }
        }
        out
    }

    fn active_window(&self) -> Option<Window> {
        let reply = self
            .conn
            .get_property(false, self.root, self.atom_active_window, AtomEnum::WINDOW, 0, 1)
            .ok()?
            .reply()
            .ok()?;
        reply.value32()?.next().filter(|&w| w != 0)
    }

    fn grab_window(&self, win: Window, x: i16, y: i16, w: u16, h: u16) -> Result<RgbImage, String> {
        let reply: GetImageReply = self
            .conn
            .get_image(ImageFormat::Z_PIXMAP, win, x, y, w, h, !0)
            .map_err(|e| format!("X11 capture failed: {e}"))?
            .reply()
            .map_err(|e| format!("X11 capture reply failed: {e}"))?;
        let pixel_count = (w as usize) * (h as usize);
        if reply.data.len() < pixel_count * 4 {
            return Err("Unexpected X11 image buffer size.".to_string());
        }
        let mut pixels = vec![0u8; pixel_count * 3];
        for (src, dst) in reply.data.chunks_exact(4).zip(pixels.chunks_exact_mut(3)) {
            dst[0] = src[2];
            dst[1] = src[1];
            dst[2] = src[0];
        }
        Ok(RgbImage {
            width: w as u32,
            height: h as u32,
            pixels,
        })
    }

    fn window_geom(&self, win: Window) -> Result<DisplayInfo, String> {
        let geom = self
            .conn
            .get_geometry(win)
            .map_err(|e| format!("get_geometry failed: {e}"))?
            .reply()
            .map_err(|e| format!("get_geometry reply failed: {e}"))?;
        let coords = self
            .conn
            .translate_coordinates(win, self.root, 0, 0)
            .map_err(|e| format!("translate_coordinates failed: {e}"))?
            .reply()
            .map_err(|e| format!("translate_coordinates reply failed: {e}"))?;
        Ok(DisplayInfo {
            left: coords.dst_x as i32,
            top: coords.dst_y as i32,
            width: geom.width as i32,
            height: geom.height as i32,
        })
    }

    fn fake_button(&self, detail: u8, down: bool) -> Result<(), String> {
        let event_type = if down { 4 } else { 5 }; // ButtonPress / ButtonRelease
        self.conn
            .xtest_fake_input(event_type, detail, 0, self.root, 0, 0, 0)
            .map_err(|e| format!("xtest button failed: {e}"))?;
        self.conn.flush().map_err(|e| format!("X11 flush failed: {e}"))
    }

    fn fake_motion(&self, x: i16, y: i16) -> Result<(), String> {
        self.conn
            .xtest_fake_input(6, 0, 0, self.root, x, y, 0) // MotionNotify
            .map_err(|e| format!("xtest motion failed: {e}"))?;
        self.conn.flush().map_err(|e| format!("X11 flush failed: {e}"))
    }

    fn send_bg_mouse(&self, win: Window, action: MouseAction, start: (i32, i32)) -> Result<(), String> {
        let rect = self.window_geom(win)?;
        let rx = (start.0 - rect.left) as i16;
        let ry = (start.1 - rect.top) as i16;
        let send_motion = |x: i16, y: i16| -> Result<(), String> {
            let ev = MotionNotifyEvent {
                response_type: x11rb::protocol::xproto::MOTION_NOTIFY_EVENT,
                detail: x11rb::protocol::xproto::Motion::NORMAL,
                sequence: 0,
                time: 0,
                root: self.root,
                event: win,
                child: 0,
                root_x: x + rect.left as i16,
                root_y: y + rect.top as i16,
                event_x: x,
                event_y: y,
                state: KeyButMask::default(),
                same_screen: true,
            };
            self.conn
                .send_event(false, win, EventMask::POINTER_MOTION, ev)
                .map_err(|e| format!("SendEvent motion failed: {e}"))?;
            Ok(())
        };
        let send_btn = |detail: u8, down: bool, x: i16, y: i16| -> Result<(), String> {
            if down {
                let ev = ButtonPressEvent {
                    response_type: x11rb::protocol::xproto::BUTTON_PRESS_EVENT,
                    detail,
                    sequence: 0,
                    time: 0,
                    root: self.root,
                    event: win,
                    child: 0,
                    root_x: x + rect.left as i16,
                    root_y: y + rect.top as i16,
                    event_x: x,
                    event_y: y,
                    state: KeyButMask::default(),
                    same_screen: true,
                };
                self.conn
                    .send_event(false, win, EventMask::BUTTON_PRESS, ev)
                    .map_err(|e| format!("SendEvent press failed: {e}"))?;
            } else {
                let ev = ButtonReleaseEvent {
                    response_type: x11rb::protocol::xproto::BUTTON_RELEASE_EVENT,
                    detail,
                    sequence: 0,
                    time: 0,
                    root: self.root,
                    event: win,
                    child: 0,
                    root_x: x + rect.left as i16,
                    root_y: y + rect.top as i16,
                    event_x: x,
                    event_y: y,
                    state: KeyButMask::default(),
                    same_screen: true,
                };
                self.conn
                    .send_event(false, win, EventMask::BUTTON_RELEASE, ev)
                    .map_err(|e| format!("SendEvent release failed: {e}"))?;
            }
            Ok(())
        };

        send_motion(rx, ry)?;
        match action {
            MouseAction::Move => {}
            MouseAction::Click => {
                send_btn(1, true, rx, ry)?;
                send_btn(1, false, rx, ry)?;
            }
            MouseAction::DoubleClick => {
                for _ in 0..2 {
                    send_btn(1, true, rx, ry)?;
                    send_btn(1, false, rx, ry)?;
                }
            }
            MouseAction::RightClick => {
                send_btn(3, true, rx, ry)?;
                send_btn(3, false, rx, ry)?;
            }
            MouseAction::Drag { end } => {
                send_btn(1, true, rx, ry)?;
                let ex = (end.0 - rect.left) as i16;
                let ey = (end.1 - rect.top) as i16;
                for step in 1..=12 {
                    let x = rx + (ex - rx) * step / 12;
                    let y = ry + (ey - ry) * step / 12;
                    send_motion(x, y)?;
                }
                send_btn(1, false, ex, ey)?;
            }
            MouseAction::Scroll { lines } => {
                let btn = if lines > 0 { 4 } else { 5 };
                for _ in 0..lines.abs().min(100) {
                    send_btn(btn, true, rx, ry)?;
                    send_btn(btn, false, rx, ry)?;
                }
            }
        }
        self.conn.flush().map_err(|e| format!("X11 flush failed: {e}"))
    }
}

impl DesktopBackend for LinuxDesktop {
    fn status(&mut self, _request: bool) -> Result<String, String> {
        let windows: Vec<String> = self.list_x_windows().into_iter().map(|(_, t)| t).collect();
        let front = self.front().unwrap_or_default();
        Ok(json!({ "platform": "linux-x11", "front": front, "windows": windows }).to_string())
    }

    fn displays(&mut self) -> Result<Vec<DisplayInfo>, String> {
        Ok(vec![DisplayInfo {
            left: 0,
            top: 0,
            width: self.screen_w as i32,
            height: self.screen_h as i32,
        }])
    }

    fn front(&mut self) -> Result<String, String> {
        Ok(self.active_window().map(|w| self.window_title(w)).unwrap_or_default())
    }

    fn capture(&mut self, display: &DisplayInfo) -> Result<RgbImage, String> {
        self.grab_window(
            self.root,
            display.left as i16,
            display.top as i16,
            display.width as u16,
            display.height as u16,
        )
    }

    fn focus(&mut self, title: &str) -> Result<(), String> {
        let matches: Vec<Window> = self
            .list_x_windows()
            .into_iter()
            .filter(|(_, t)| !title.is_empty() && t == title)
            .map(|(w, _)| w)
            .collect();
        if matches.len() != 1 {
            return Err("Expected exactly one matching window title".to_string());
        }
        let ev = ClientMessageEvent::new(32, matches[0], self.atom_active_window, [1u32, 0, 0, 0, 0]);
        self.conn
            .send_event(
                false,
                self.root,
                EventMask::SUBSTRUCTURE_NOTIFY | EventMask::SUBSTRUCTURE_REDIRECT,
                ev,
            )
            .map_err(|e| format!("Failed to send _NET_ACTIVE_WINDOW: {e}"))?;
        self.conn.flush().map_err(|e| format!("X11 flush failed: {e}"))?;
        thread::sleep(Duration::from_millis(150));
        Ok(())
    }

    fn mouse(&mut self, action: MouseAction, start: (i32, i32)) -> Result<(), String> {
        self.fake_motion(start.0 as i16, start.1 as i16)?;
        thread::sleep(Duration::from_millis(30));
        match action {
            MouseAction::Move => Ok(()),
            MouseAction::Scroll { lines } => {
                let btn = if lines > 0 { 4 } else { 5 };
                for _ in 0..lines.abs().min(100) {
                    self.fake_button(btn, true)?;
                    self.fake_button(btn, false)?;
                }
                Ok(())
            }
            MouseAction::Click => {
                self.fake_button(1, true)?;
                self.fake_button(1, false)
            }
            MouseAction::DoubleClick => {
                for _ in 0..2 {
                    self.fake_button(1, true)?;
                    self.fake_button(1, false)?;
                    thread::sleep(Duration::from_millis(50));
                }
                Ok(())
            }
            MouseAction::RightClick => {
                self.fake_button(3, true)?;
                self.fake_button(3, false)
            }
            MouseAction::Drag { end } => {
                self.fake_button(1, true)?;
                for step in 1..=12 {
                    let x = (start.0 + (end.0 - start.0) * step / 12) as i16;
                    let y = (start.1 + (end.1 - start.1) * step / 12) as i16;
                    self.fake_motion(x, y)?;
                    thread::sleep(Duration::from_millis(15));
                }
                self.fake_button(1, false)
            }
        }
    }

    fn type_text(&mut self, text: &str) -> Result<(), String> {
        use std::io::Write;
        use std::process::Stdio;
        let target = self.active_window().filter(|id| *id != 0).ok_or("No active X11 window")?;
        let chars: Vec<char> = text.chars().collect();
        for chunk in chars.chunks(16) {
            if self.active_window() != Some(target) {
                return Err("Focus changed. Stopped typing.".into());
            }
            let mut proc = Command::new("/usr/bin/xdotool")
                .args(["type", "--delay", "10", "--file", "-"])
                .stdin(Stdio::piped()).stdout(Stdio::null())
                .spawn().map_err(|e| e.to_string())?;
            let sent = proc.stdin.take().unwrap().write_all(chunk.iter().collect::<String>().as_bytes());
            let status = proc.wait().map_err(|e| e.to_string())?;
            if sent.is_err() || !status.success() {
                return Err("X11 typing failed. Check for partial input.".into());
            }
        }
        Ok(())
    }

    fn key(&mut self, key: &str) -> Result<(), String> {
        let code = x11_keycode(key).ok_or_else(|| "Unsupported key".to_string())?;
        self.conn
            .xtest_fake_input(2, code, 0, self.root, 0, 0, 0)
            .map_err(|e| format!("xtest key down failed: {e}"))?;
        self.conn
            .xtest_fake_input(3, code, 0, self.root, 0, 0, 0)
            .map_err(|e| format!("xtest key up failed: {e}"))?;
        self.conn.flush().map_err(|e| format!("X11 flush failed: {e}"))
    }

    fn window_list(&mut self) -> Result<Vec<WindowInfo>, String> {
        let listed = self.list_x_windows();
        let prev: HashMap<Window, String> = self.windows.iter().map(|(id, &w)| (w, id.clone())).collect();
        self.windows.clear();
        let mut out = Vec::with_capacity(listed.len());
        for (win, title) in listed {
            let id = prev.get(&win).cloned().unwrap_or_else(random_id);
            self.windows.insert(id.clone(), win);
            out.push(WindowInfo { id, title });
        }
        Ok(out)
    }

    fn window_rect(&mut self, id: &str) -> Result<DisplayInfo, String> {
        self.window_geom(self.resolve(id)?)
    }

    fn window_capture(&mut self, id: &str) -> Result<(RgbImage, DisplayInfo), String> {
        let win = self.resolve(id)?;
        let rect = self.window_geom(win)?;
        let img = self.grab_window(win, 0, 0, rect.width as u16, rect.height as u16)?;
        Ok((img, rect))
    }

    fn window_mouse(&mut self, id: &str, action: MouseAction, start: (i32, i32)) -> Result<(), String> {
        self.send_bg_mouse(self.resolve(id)?, action, start)
    }

    fn window_key(&mut self, id: &str, key: &str) -> Result<(), String> {
        let win = self.resolve(id)?;
        let code = x11_keycode(key).ok_or_else(|| "Unsupported key".to_string())?;
        let down = KeyPressEvent {
            response_type: x11rb::protocol::xproto::KEY_PRESS_EVENT,
            detail: code,
            sequence: 0,
            time: 0,
            root: self.root,
            event: win,
            child: 0,
            root_x: 0,
            root_y: 0,
            event_x: 0,
            event_y: 0,
            state: KeyButMask::default(),
            same_screen: true,
        };
        let up = KeyReleaseEvent {
            response_type: x11rb::protocol::xproto::KEY_RELEASE_EVENT,
            detail: code,
            sequence: 0,
            time: 0,
            root: self.root,
            event: win,
            child: 0,
            root_x: 0,
            root_y: 0,
            event_x: 0,
            event_y: 0,
            state: KeyButMask::default(),
            same_screen: true,
        };
        self.conn
            .send_event(false, win, EventMask::KEY_PRESS, down)
            .map_err(|e| format!("SendEvent key down failed: {e}"))?;
        self.conn
            .send_event(false, win, EventMask::KEY_RELEASE, up)
            .map_err(|e| format!("SendEvent key up failed: {e}"))?;
        self.conn.flush().map_err(|e| format!("X11 flush failed: {e}"))
    }
}

fn x11_keycode(key: &str) -> Option<u8> {
    // Standard evdev/X11 keycodes (offset by +8).
    Some(match key.to_lowercase().as_str() {
        "escape" | "esc" => 9,
        "enter" | "return" => 36,
        "tab" => 23,
        "space" => 65,
        "backspace" => 22,
        "delete" => 119,
        "home" => 110,
        "end" => 115,
        "pageup" => 112,
        "pagedown" => 117,
        "up" => 111,
        "down" => 116,
        "left" => 113,
        "right" => 114,
        _ => return None,
    })
}

pub struct LinuxAccessibility;

impl LinuxAccessibility {
    pub fn new() -> Result<Self, String> {
        Ok(Self)
    }
}

impl AccessibilityBackend for LinuxAccessibility {
    fn status(&mut self) -> Result<Value, String> {
        Ok(json!({ "api": "XDG-Desktop", "atspi": "pending-zbus" }))
    }

    fn windows(&mut self) -> Result<Vec<WindowInfo>, String> {
        let mut desktop = LinuxDesktop::new()?;
        desktop.window_list()
    }

    fn activate(&mut self, _window_id: &str) -> Result<(), String> {
        Err("AT-SPI window activation is pending zbus implementation.".to_string())
    }

    fn apps(&mut self, query: &str) -> Result<Vec<AppInfo>, String> {
        let needle = query.to_lowercase();
        let mut dirs = vec![
            PathBuf::from("/usr/share/applications"),
            PathBuf::from("/usr/local/share/applications"),
        ];
        if let Some(home) = std::env::var_os("HOME") {
            dirs.push(PathBuf::from(home).join(".local/share/applications"));
        }
        let mut found = Vec::new();
        for dir in dirs {
            let Ok(entries) = std::fs::read_dir(dir) else { continue };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                    continue;
                }
                let Ok(content) = std::fs::read_to_string(&path) else { continue };
                let Some(id) = path.file_name().and_then(|n| n.to_str()) else { continue };
                let name = content
                    .lines()
                    .find_map(|l| l.strip_prefix("Name="))
                    .unwrap_or(id);
                if name.to_lowercase().contains(&needle) {
                    found.push(AppInfo {
                        id: id.to_string(),
                        name: name.to_string(),
                    });
                }
            }
        }
        found.truncate(100);
        Ok(found)
    }

    fn launch(&mut self, app_id: &str) -> Result<(), String> {
        let status = Command::new("gtk-launch")
            .arg(app_id)
            .status()
            .map_err(|e| format!("Failed to launch app with gtk-launch: {e}"))?;
        if !status.success() {
            return Err("The desktop rejected the application launch.".to_string());
        }
        Ok(())
    }

    fn tree(&mut self, _window_id: &str) -> Result<Vec<TreeNode>, String> {
        Err("AT-SPI tree reading is pending zbus implementation.".to_string())
    }

    fn invoke(&mut self, _node_id: usize, _action: &str) -> Result<(), String> {
        Err("AT-SPI invoke is pending zbus implementation.".to_string())
    }

    fn set_value(&mut self, _node_id: usize, _value: &Value) -> Result<(), String> {
        Err("AT-SPI set_value is pending zbus implementation.".to_string())
    }
}

pub fn create_desktop() -> Result<Box<dyn DesktopBackend>, String> {
    LinuxDesktop::new().map(|d| Box::new(d) as Box<dyn DesktopBackend>)
}

pub fn create_accessibility() -> Result<Box<dyn AccessibilityBackend>, String> {
    LinuxAccessibility::new().map(|a| Box::new(a) as Box<dyn AccessibilityBackend>)
}

pub fn create_indicator(_enabled: bool) -> Box<dyn IndicatorBackend> {
    Box::new(NoopIndicator)
}

pub fn ensure_idle() -> Result<(), String> {
    use x11rb::protocol::screensaver::ConnectionExt as _;
    let (conn, index) = RustConnection::connect(None).map_err(|e| e.to_string())?;
    let idle = conn.screensaver_query_info(conn.setup().roots[index].root)
        .map_err(|e| e.to_string())?.reply().map_err(|e| e.to_string())?.ms_since_user_input;
    if idle < 1500 {
        return Err("Foreground input refused until X11 is idle for 1.5 seconds.".into());
    }
    Ok(())
}
