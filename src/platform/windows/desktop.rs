use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::size_of;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::Duration;

use serde_json::json;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CAPTUREBLT, CreateCompatibleBitmap,
    CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject, EnumDisplayMonitors, GetDC,
    GetDIBits, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, ReleaseDC, SRCCOPY, ScreenToClient,
    SelectObject,
};
use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetLastInputInfo, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBD_EVENT_FLAGS, KEYBDINPUT,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, LASTINPUTINFO, MAPVK_VK_TO_VSC,
    MOUSE_EVENT_FLAGS, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_RIGHTDOWN,
    MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_WHEEL, MOUSEINPUT, MapVirtualKeyW, SendInput, VIRTUAL_KEY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CWP_SKIPDISABLED, CWP_SKIPINVISIBLE, CWP_SKIPTRANSPARENT, ChildWindowFromPointEx, EnumWindows,
    GUITHREADINFO, GetCursorPos, GetForegroundWindow, GetGUIThreadInfo, GetWindowRect,
    GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsChild, IsIconic, IsWindow,
    IsWindowVisible, PostMessageW, SW_RESTORE, SetCursorPos, SetForegroundWindow, ShowWindow,
    WM_CHAR, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_MOUSEWHEEL, WM_RBUTTONDOWN, WM_RBUTTONUP,
};
use windows::core::BOOL;

use super::wide_to_string;
use crate::core::state::random_id;
use crate::core::{DesktopBackend, DisplayInfo, MouseAction, RgbImage, WindowInfo};

/// Foreground input is refused if a human touched the mouse/keyboard this recently.
const USER_ACTIVE_GRACE_MS: u32 = 1500;
/// Tick count of our own most recent injected input, to tell it apart from human input.
static LAST_INJECTED: AtomicU32 = AtomicU32::new(0);

const MK_LBUTTON: usize = 0x0001;
const MK_RBUTTON: usize = 0x0002;
const PW_RENDERFULLCONTENT: u32 = 0x0000_0002;

pub struct WindowsDesktop {
    windows: HashMap<String, HWND>,
}

impl WindowsDesktop {
    pub fn new() -> Result<Self, String> {
        unsafe {
            // Ignore failure: the process may already have a DPI awareness set by a manifest.
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        }
        Ok(Self { windows: HashMap::new() })
    }

    fn resolve(&self, id: &str) -> Result<HWND, String> {
        let hwnd = *self
            .windows
            .get(id)
            .ok_or_else(|| "Window unavailable. Call window_list again.".to_string())?;
        if !unsafe { IsWindow(Some(hwnd)) }.as_bool() {
            return Err("Window was closed. Call window_list again.".to_string());
        }
        Ok(hwnd)
    }
}

pub(crate) fn window_title(hwnd: HWND) -> String {
    unsafe {
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; len as usize + 1];
        let copied = GetWindowTextW(hwnd, &mut buf);
        wide_to_string(&buf[..copied.max(0) as usize])
    }
}

fn is_own_window(hwnd: HWND) -> bool {
    let mut pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        pid == GetCurrentProcessId()
    }
}

/// Visible, titled top-level windows not owned by this process, in Z order.
pub(crate) fn visible_windows() -> Vec<(HWND, String)> {
    unsafe extern "system" fn collect(hwnd: HWND, lparam: LPARAM) -> BOOL {
        unsafe {
            let out = &mut *(lparam.0 as *mut Vec<(HWND, String)>);
            if IsWindowVisible(hwnd).as_bool() && !is_own_window(hwnd) {
                let title = window_title(hwnd);
                if !title.is_empty() {
                    out.push((hwnd, title));
                }
            }
        }
        BOOL(1)
    }
    let mut result: Vec<(HWND, String)> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(collect), LPARAM(&mut result as *mut _ as isize));
    }
    result
}

pub(crate) fn activate_window(hwnd: HWND, error: &str) -> Result<(), String> {
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        if GetForegroundWindow() != hwnd && !SetForegroundWindow(hwnd).as_bool() {
            return Err(error.to_string());
        }
        for _ in 0..12 {
            if GetForegroundWindow() == hwnd {
                return Ok(());
            }
            thread::sleep(Duration::from_millis(10));
        }
        Err(error.to_string())
    }
}

/// Milliseconds since the last human (non-injected) input, if any is newer than ours.
fn human_input_age_ms() -> Option<u32> {
    let mut info = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    if !unsafe { GetLastInputInfo(&mut info) }.as_bool() {
        return None;
    }
    let ours = LAST_INJECTED.load(Ordering::Relaxed);
    // Input recorded within 250 ms after our own injection is treated as ours.
    if ours != 0 && (info.dwTime.wrapping_sub(ours) as i32) <= 250 {
        return None;
    }
    Some(unsafe { GetTickCount() }.wrapping_sub(info.dwTime))
}

/// Refuse foreground input while a human is actively using the computer.
fn ensure_user_idle() -> Result<(), String> {
    match human_input_age_ms() {
        Some(age) if age < USER_ACTIVE_GRACE_MS => Err(
            "The user is actively using the mouse or keyboard, so real input was not sent. \
             Wait a moment, or use window_* / accessibility_* tools that work in the background."
                .to_string(),
        ),
        _ => Ok(()),
    }
}

fn mark_injected() {
    LAST_INJECTED.store(unsafe { GetTickCount() }, Ordering::Relaxed);
}

fn send(inputs: &[INPUT]) -> Result<(), String> {
    let sent = unsafe { SendInput(inputs, size_of::<INPUT>() as i32) };
    mark_injected();
    if sent as usize != inputs.len() {
        return Err("Windows blocked input. Check desktop and app privilege level.".to_string());
    }
    Ok(())
}

fn keyboard(code: u16, up: bool, unicode: bool) -> INPUT {
    let mut flags = KEYBD_EVENT_FLAGS(0);
    if unicode {
        flags |= KEYEVENTF_UNICODE;
    }
    if up {
        flags |= KEYEVENTF_KEYUP;
    }
    if !unicode && is_extended(code) {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(if unicode { 0 } else { code }),
                wScan: if unicode { code } else { 0 },
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn is_extended(code: u16) -> bool {
    matches!(code, 33..=40 | 45 | 46 | 91)
}

fn mouse_input(flags: MOUSE_EVENT_FLAGS, data: i32) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: 0,
                dy: 0,
                mouseData: data as _,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn move_to(x: i32, y: i32) -> Result<(), String> {
    let result = unsafe { SetCursorPos(x, y) }.map_err(|e| format!("Failed to move pointer: {e}"));
    mark_injected();
    result
}

fn button(right: bool, down: bool) -> Result<(), String> {
    let flags = match (right, down) {
        (false, true) => MOUSEEVENTF_LEFTDOWN,
        (false, false) => MOUSEEVENTF_LEFTUP,
        (true, true) => MOUSEEVENTF_RIGHTDOWN,
        (true, false) => MOUSEEVENTF_RIGHTUP,
    };
    send(&[mouse_input(flags, 0)])
}

/// Parse a shortcut such as `ctrl+shift+s` into virtual key codes (modifiers first).
pub(crate) fn parse_key(spec: &str) -> Result<Vec<u16>, String> {
    let lower = spec.to_lowercase();
    let mut parts: Vec<&str> = lower.split('+').collect();
    let key = parts.pop().unwrap_or_default();
    let mut mods: Vec<u16> = Vec::new();
    for m in parts {
        let code = match m {
            "ctrl" | "control" => 17,
            "shift" => 16,
            "alt" | "option" => 18,
            "cmd" | "super" | "win" => 91,
            _ => return Err("Invalid modifiers".to_string()),
        };
        if mods.contains(&code) {
            return Err("Invalid modifiers".to_string());
        }
        mods.push(code);
    }
    let code: u16 = match key {
        "enter" | "return" => 13,
        "tab" => 9,
        "escape" | "esc" => 27,
        "space" => 32,
        "backspace" => 8,
        "delete" => 46,
        "insert" => 45,
        "left" => 37,
        "up" => 38,
        "right" => 39,
        "down" => 40,
        "home" => 36,
        "end" => 35,
        "pageup" => 33,
        "pagedown" => 34,
        k if k.len() == 1 && k.as_bytes()[0].is_ascii_alphanumeric() => {
            k.as_bytes()[0].to_ascii_uppercase() as u16
        }
        k if k.len() >= 2 && k.starts_with('f') => match k[1..].parse::<u16>() {
            Ok(n @ 1..=12) => 0x6F + n,
            _ => return Err("Unsupported key".to_string()),
        },
        _ => return Err("Unsupported key".to_string()),
    };
    mods.push(code);
    Ok(mods)
}

/// Copy a `w` x `h` region directly into a packed RGB buffer using `draw` to fill a memory DC.
fn grab(w: i32, h: i32, draw: impl FnOnce(HDC, HDC) -> bool) -> Result<RgbImage, String> {
    if w <= 0 || h <= 0 {
        return Err("Invalid capture geometry".to_string());
    }
    unsafe {
        let screen = GetDC(None);
        if screen.0.is_null() {
            return Err("Unable to access the screen device context.".to_string());
        }
        let mem = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, w, h);
        let previous = SelectObject(mem, bitmap.into());
        let drawn = draw(mem, screen);
        SelectObject(mem, previous);

        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let pixel_count = (w as usize) * (h as usize);
        let mut bgra = vec![0u8; pixel_count * 4];
        let lines = GetDIBits(
            mem,
            bitmap,
            0,
            h as u32,
            Some(bgra.as_mut_ptr() as *mut c_void),
            &mut info,
            DIB_RGB_COLORS,
        );
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(mem);
        ReleaseDC(None, screen);

        if !drawn {
            return Err("Capture failed.".to_string());
        }
        if lines != h {
            return Err("Capture failed to read pixels.".to_string());
        }
        // Compact BGRA -> packed RGB in a single pass, avoiding a separate alpha->RGB copy during JPEG encode.
        let mut rgb = vec![0u8; pixel_count * 3];
        for (src, dst) in bgra.chunks_exact(4).zip(rgb.chunks_exact_mut(3)) {
            dst[0] = src[2];
            dst[1] = src[1];
            dst[2] = src[0];
        }
        Ok(RgbImage { width: w as u32, height: h as u32, pixels: rgb })
    }
}

fn rect_of(hwnd: HWND) -> Result<DisplayInfo, String> {
    let mut rc = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut rc) }.map_err(|e| format!("Unable to read window bounds: {e}"))?;
    Ok(DisplayInfo {
        left: rc.left,
        top: rc.top,
        width: rc.right - rc.left,
        height: rc.bottom - rc.top,
    })
}

fn make_lparam(x: i32, y: i32) -> LPARAM {
    LPARAM((((y as u16 as u32) << 16) | (x as u16 as u32)) as i32 as isize)
}

fn post(hwnd: HWND, msg: u32, wparam: usize, lparam: LPARAM) -> Result<(), String> {
    unsafe { PostMessageW(Some(hwnd), msg, WPARAM(wparam), lparam) }
        .map_err(|e| format!("The window rejected background input: {e}"))
}

/// Deepest enabled, visible child of `top` under a screen point, plus client coordinates.
fn child_at(top: HWND, screen: (i32, i32)) -> (HWND, POINT) {
    let mut current = top;
    loop {
        let mut pt = POINT { x: screen.0, y: screen.1 };
        unsafe {
            let _ = ScreenToClient(current, &mut pt);
            let child = ChildWindowFromPointEx(
                current,
                pt,
                CWP_SKIPINVISIBLE | CWP_SKIPDISABLED | CWP_SKIPTRANSPARENT,
            );
            if child.0.is_null() || child == current {
                return (current, pt);
            }
            current = child;
        }
    }
}

fn client_point(hwnd: HWND, screen: (i32, i32)) -> POINT {
    let mut pt = POINT { x: screen.0, y: screen.1 };
    unsafe {
        let _ = ScreenToClient(hwnd, &mut pt);
    }
    pt
}

/// The control that has keyboard focus inside `top`'s thread, or `top` itself.
fn focus_target(top: HWND) -> HWND {
    unsafe {
        let thread = GetWindowThreadProcessId(top, None);
        let mut info = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        if GetGUIThreadInfo(thread, &mut info).is_ok() {
            let focus = info.hwndFocus;
            if !focus.0.is_null() && (focus == top || IsChild(top, focus).as_bool()) {
                return focus;
            }
        }
    }
    top
}

impl DesktopBackend for WindowsDesktop {
    fn status(&mut self, _request: bool) -> Result<String, String> {
        let windows: Vec<String> = visible_windows().into_iter().map(|(_, t)| t).collect();
        let front = self.front().unwrap_or_default();
        Ok(json!({ "platform": "win32", "front": front, "windows": windows }).to_string())
    }

    fn displays(&mut self) -> Result<Vec<DisplayInfo>, String> {
        unsafe extern "system" fn collect(
            monitor: HMONITOR,
            _hdc: HDC,
            _rect: *mut RECT,
            lparam: LPARAM,
        ) -> BOOL {
            unsafe {
                let out = &mut *(lparam.0 as *mut Vec<DisplayInfo>);
                let mut info = MONITORINFO {
                    cbSize: size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                if GetMonitorInfoW(monitor, &mut info).as_bool() {
                    let r = info.rcMonitor;
                    out.push(DisplayInfo {
                        left: r.left,
                        top: r.top,
                        width: r.right - r.left,
                        height: r.bottom - r.top,
                    });
                }
            }
            BOOL(1)
        }
        let mut result: Vec<DisplayInfo> = Vec::new();
        unsafe {
            let _ = EnumDisplayMonitors(None, None, Some(collect), LPARAM(&mut result as *mut _ as isize));
        }
        if result.is_empty() {
            return Err("No displays found on the interactive desktop.".to_string());
        }
        Ok(result)
    }

    fn front(&mut self) -> Result<String, String> {
        let hwnd = unsafe { GetForegroundWindow() };
        if hwnd.0.is_null() {
            return Ok(String::new());
        }
        Ok(window_title(hwnd))
    }

    fn capture(&mut self, display: &DisplayInfo) -> Result<RgbImage, String> {
        let d = display.clone();
        grab(d.width, d.height, |mem, screen| unsafe {
            BitBlt(mem, 0, 0, d.width, d.height, Some(screen), d.left, d.top, SRCCOPY | CAPTUREBLT).is_ok()
        })
        .map_err(|e| format!("Screen capture failed: {e}"))
    }

    fn focus(&mut self, title: &str) -> Result<(), String> {
        let matches: Vec<HWND> = visible_windows()
            .into_iter()
            .filter(|(_, t)| !title.is_empty() && t == title)
            .map(|(h, _)| h)
            .collect();
        if matches.len() != 1 {
            return Err("Expected exactly one matching window title".to_string());
        }
        ensure_user_idle()?;
        activate_window(matches[0], "Windows denied focus. Activate the window manually.")
    }

    fn mouse(&mut self, action: MouseAction, start: (i32, i32)) -> Result<(), String> {
        ensure_user_idle()?;
        let mut original = POINT::default();
        let restore = unsafe { GetCursorPos(&mut original) }.is_ok() && !matches!(action, MouseAction::Move);

        let result = (|| {
            move_to(start.0, start.1)?;
            thread::sleep(Duration::from_millis(10));
            let (right, repeat, end) = match action {
                MouseAction::Move => return Ok(()),
                MouseAction::Scroll { lines } => {
                    return send(&[mouse_input(MOUSEEVENTF_WHEEL, 120 * lines)]);
                }
                MouseAction::Click => (false, 1, None),
                MouseAction::DoubleClick => (false, 2, None),
                MouseAction::RightClick => (true, 1, None),
                MouseAction::Drag { end } => (false, 1, Some(end)),
            };
            for i in 0..repeat {
                button(right, true)?;
                let mut drag_result = Ok(());
                if let Some((ex, ey)) = end {
                    for step in 1..=8 {
                        let x = start.0 + (ex - start.0) * step / 8;
                        let y = start.1 + (ey - start.1) * step / 8;
                        if let Err(e) = move_to(x, y) {
                            drag_result = Err(e);
                            break;
                        }
                        thread::sleep(Duration::from_millis(8));
                    }
                }
                button(right, false)?;
                drag_result?;
                if i + 1 < repeat {
                    thread::sleep(Duration::from_millis(25));
                }
            }
            Ok(())
        })();

        // Put the pointer back where the human left it.
        if restore {
            let _ = move_to(original.x, original.y);
        }
        result
    }

    fn type_text(&mut self, text: &str) -> Result<(), String> {
        ensure_user_idle()?;
        let target = unsafe { GetForegroundWindow() };
        let mut chars = text.chars().peekable();
        let mut batch: Vec<INPUT> = Vec::with_capacity(64);
        while let Some(mut ch) = chars.next() {
            if ch == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
                ch = '\n';
            }
            match ch {
                '\n' | '\r' => {
                    batch.push(keyboard(13, false, false));
                    batch.push(keyboard(13, true, false));
                }
                '\t' => {
                    batch.push(keyboard(9, false, false));
                    batch.push(keyboard(9, true, false));
                }
                _ => {
                    let mut units = [0u16; 2];
                    let encoded = ch.encode_utf16(&mut units);
                    for &u in encoded.iter() {
                        batch.push(keyboard(u, false, true));
                    }
                    for &u in encoded.iter() {
                        batch.push(keyboard(u, true, true));
                    }
                }
            }
            if batch.len() >= 60 {
                if target.0.is_null() || target != unsafe { GetForegroundWindow() } {
                    return Err("Focus changed".to_string());
                }
                if human_input_age_ms().is_some_and(|age| age < USER_ACTIVE_GRACE_MS) {
                    return Err("Stopped typing because the user started using the computer.".to_string());
                }
                send(&batch)?;
                batch.clear();
            }
        }
        if !batch.is_empty() {
            if target.0.is_null() || target != unsafe { GetForegroundWindow() } {
                return Err("Focus changed".to_string());
            }
            if human_input_age_ms().is_some_and(|age| age < USER_ACTIVE_GRACE_MS) {
                return Err("Stopped typing because the user started using the computer.".to_string());
            }
            send(&batch)?;
        }
        Ok(())
    }

    fn key(&mut self, key: &str) -> Result<(), String> {
        let sequence = parse_key(key)?;
        if sequence.len() > 5 {
            return Err("Invalid modifiers".to_string());
        }
        ensure_user_idle()?;
        let mut batch: Vec<INPUT> = sequence.iter().map(|&k| keyboard(k, false, false)).collect();
        batch.extend(sequence.iter().rev().map(|&k| keyboard(k, true, false)));
        send(&batch)
    }

    fn window_list(&mut self) -> Result<Vec<WindowInfo>, String> {
        let listed = visible_windows();
        // Keep IDs stable for windows that are still open.
        let previous: HashMap<isize, String> =
            self.windows.iter().map(|(id, h)| (h.0 as isize, id.clone())).collect();
        self.windows.clear();
        let mut out = Vec::with_capacity(listed.len());
        for (hwnd, title) in listed {
            let id = previous.get(&(hwnd.0 as isize)).cloned().unwrap_or_else(random_id);
            self.windows.insert(id.clone(), hwnd);
            out.push(WindowInfo { id, title });
        }
        Ok(out)
    }

    fn window_rect(&mut self, id: &str) -> Result<DisplayInfo, String> {
        rect_of(self.resolve(id)?)
    }

    fn window_capture(&mut self, id: &str) -> Result<(RgbImage, DisplayInfo), String> {
        let hwnd = self.resolve(id)?;
        if unsafe { IsIconic(hwnd) }.as_bool() {
            return Err(
                "The window is minimized, so it has nothing to capture. Ask the user to restore it, \
                 or use accessibility tools."
                    .to_string(),
            );
        }
        let rect = rect_of(hwnd)?;
        let image = grab(rect.width, rect.height, |mem, _| unsafe {
            PrintWindow(hwnd, mem, PRINT_WINDOW_FLAGS(PW_RENDERFULLCONTENT)).as_bool()
        })
        .map_err(|e| format!("Window capture failed: {e}"))?;
        Ok((image, rect))
    }

    fn window_mouse(&mut self, id: &str, action: MouseAction, start: (i32, i32)) -> Result<(), String> {
        let top = self.resolve(id)?;
        let (target, pt) = child_at(top, start);
        let at = |screen: (i32, i32)| {
            let p = client_point(target, screen);
            make_lparam(p.x, p.y)
        };
        let lp = make_lparam(pt.x, pt.y);
        post(target, WM_MOUSEMOVE, 0, lp)?;
        match action {
            MouseAction::Move => {}
            MouseAction::Click => {
                post(target, WM_LBUTTONDOWN, MK_LBUTTON, lp)?;
                post(target, WM_LBUTTONUP, 0, lp)?;
            }
            MouseAction::DoubleClick => {
                post(target, WM_LBUTTONDOWN, MK_LBUTTON, lp)?;
                post(target, WM_LBUTTONUP, 0, lp)?;
                post(target, WM_LBUTTONDBLCLK, MK_LBUTTON, lp)?;
                post(target, WM_LBUTTONUP, 0, lp)?;
            }
            MouseAction::RightClick => {
                post(target, WM_RBUTTONDOWN, MK_RBUTTON, lp)?;
                post(target, WM_RBUTTONUP, 0, lp)?;
            }
            MouseAction::Drag { end } => {
                post(target, WM_LBUTTONDOWN, MK_LBUTTON, lp)?;
                for step in 1..=8 {
                    let x = start.0 + (end.0 - start.0) * step / 8;
                    let y = start.1 + (end.1 - start.1) * step / 8;
                    post(target, WM_MOUSEMOVE, MK_LBUTTON, at((x, y)))?;
                    thread::sleep(Duration::from_millis(6));
                }
                post(target, WM_LBUTTONUP, 0, at(end))?;
            }
            MouseAction::Scroll { lines } => {
                let delta = (120 * lines).clamp(i16::MIN as i32, i16::MAX as i32) as i16 as u16 as usize;
                post(target, WM_MOUSEWHEEL, delta << 16, make_lparam(start.0, start.1))?;
            }
        }
        Ok(())
    }

    fn window_type(&mut self, id: &str, text: &str) -> Result<(), String> {
        let target = focus_target(self.resolve(id)?);
        let mut chars = text.chars().peekable();
        while let Some(mut ch) = chars.next() {
            if ch == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
                ch = '\n';
            }
            if ch == '\n' {
                ch = '\r';
            }
            let mut units = [0u16; 2];
            for unit in ch.encode_utf16(&mut units) {
                post(target, WM_CHAR, *unit as usize, LPARAM(1))?;
            }
        }
        Ok(())
    }

    fn window_key(&mut self, id: &str, key: &str) -> Result<(), String> {
        let sequence = parse_key(key)?;
        if sequence.len() != 1 {
            return Err(
                "Background windows cannot receive modifier shortcuts reliably. Use accessibility tools, \
                 or desktop_key when the user is not working."
                    .to_string(),
            );
        }
        let target = focus_target(self.resolve(id)?);
        let vk = sequence[0];
        let scan = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) } as isize;
        let extended: isize = if is_extended(vk) { 1 << 24 } else { 0 };
        let down = 1 | (scan << 16) | extended;
        let up = down | 0xC000_0000u32 as i32 as isize;
        post(target, WM_KEYDOWN, vk as usize, LPARAM(down))?;
        post(target, WM_KEYUP, vk as usize, LPARAM(up))
    }
}

#[cfg(test)]
mod tests {
    use super::{make_lparam, parse_key};

    #[test]
    fn parses_shortcuts() {
        assert_eq!(parse_key("ctrl+s").unwrap(), vec![17, b'S' as u16]);
        assert_eq!(parse_key("Shift+Tab").unwrap(), vec![16, 9]);
        assert_eq!(parse_key("cmd+shift+p").unwrap(), vec![91, 16, b'P' as u16]);
        assert_eq!(parse_key("f5").unwrap(), vec![0x74]);
        assert_eq!(parse_key("enter").unwrap(), vec![13]);
        assert!(parse_key("ctrl+ctrl+a").is_err());
        assert!(parse_key("hyper+a").is_err());
        assert!(parse_key("f13").is_err());
        assert!(parse_key("unknown").is_err());
    }

    #[test]
    fn packs_client_coordinates() {
        assert_eq!(make_lparam(10, 20).0, (20 << 16) | 10);
        // Negative coordinates keep their 16-bit two's complement form.
        assert_eq!(make_lparam(-1, 0).0 & 0xFFFF, 0xFFFF);
    }
}
