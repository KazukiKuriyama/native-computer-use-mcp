//! Native macOS backend using CoreGraphics, CoreFoundation, and ApplicationServices directly.
//! Zero extra Cargo dependencies required.

use std::collections::HashMap;
use std::ffi::c_void;
use std::path::PathBuf;
use std::process::Command;
use std::ptr;
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};

use crate::core::state::random_id;
use crate::core::{
    AccessibilityBackend, AppInfo, DesktopBackend, DisplayInfo, IndicatorBackend, MouseAction,
    RgbaImage, TreeNode, WindowInfo,
};

#[repr(C)]
#[derive(Clone, Copy)]
struct CGPoint {
    x: f64,
    y: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct CGSize {
    width: f64,
    height: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct CGRect {
    origin: CGPoint,
    size: CGSize,
}

type CGDirectDisplayID = u32;
type CGEventRef = *mut c_void;
type CGEventSourceRef = *mut c_void;
type CGImageRef = *mut c_void;
type CGDataProviderRef = *mut c_void;
type CFDataRef = *const c_void;
type CFArrayRef = *const c_void;
type CFStringRef = *const c_void;
type CFTypeRef = *const c_void;

const K_CG_HID_EVENT_TAP: u32 = 0;
const K_CG_EVENT_SOURCE_STATE_COMBINED_SESSION_STATE: i32 = 0;

const K_CG_MOUSE_BUTTON_LEFT: u32 = 0;
const K_CG_MOUSE_BUTTON_RIGHT: u32 = 1;

const K_CG_EVENT_LEFT_MOUSE_DOWN: u32 = 1;
const K_CG_EVENT_LEFT_MOUSE_UP: u32 = 2;
const K_CG_EVENT_RIGHT_MOUSE_DOWN: u32 = 3;
const K_CG_EVENT_RIGHT_MOUSE_UP: u32 = 4;
const K_CG_EVENT_MOUSE_MOVED: u32 = 5;
const K_CG_EVENT_LEFT_MOUSE_DRAGGED: u32 = 6;
const K_CG_EVENT_KEY_DOWN: u32 = 10;
const K_CG_EVENT_KEY_UP: u32 = 11;

const K_CG_EVENT_FLAG_MASK_SHIFT: u64 = 0x0002_0000;
const K_CG_EVENT_FLAG_MASK_CONTROL: u64 = 0x0004_0000;
const K_CG_EVENT_FLAG_MASK_ALTERNATE: u64 = 0x0008_0000;
const K_CG_EVENT_FLAG_MASK_COMMAND: u64 = 0x0010_0000;

const K_CG_SCROLL_EVENT_UNIT_LINE: u32 = 1;
const K_CG_WINDOW_LIST_OPTION_ON_SCREEN_ONLY: u32 = 1;
const K_CG_WINDOW_LIST_OPTION_INCLUDING_WINDOW: u32 = 1 << 3;
const K_CG_WINDOW_IMAGE_BOUNDS_IGNORE_FRAMING: u32 = 1 << 0;
const K_CG_NULL_WINDOW_ID: u32 = 0;

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGGetActiveDisplayList(max_displays: u32, active_displays: *mut CGDirectDisplayID, display_count: *mut u32) -> i32;
    fn CGDisplayBounds(display: CGDirectDisplayID) -> CGRect;
    fn CGDisplayCreateImage(display: CGDirectDisplayID) -> CGImageRef;
    fn CGWindowListCreateImage(screen_bounds: CGRect, list_option: u32, window_id: u32, image_option: u32) -> CGImageRef;
    fn CGImageGetWidth(image: CGImageRef) -> usize;
    fn CGImageGetHeight(image: CGImageRef) -> usize;
    fn CGImageGetBytesPerRow(image: CGImageRef) -> usize;
    fn CGImageGetDataProvider(image: CGImageRef) -> CGDataProviderRef;
    fn CGDataProviderCopyData(provider: CGDataProviderRef) -> CFDataRef;
    fn CGImageRelease(image: CGImageRef);
    fn CGEventCreate(source: CGEventSourceRef) -> CGEventRef;
    fn CGEventGetLocation(event: CGEventRef) -> CGPoint;
    fn CGEventCreateMouseEvent(source: CGEventSourceRef, mouse_type: u32, mouse_cursor_position: CGPoint, mouse_button: u32) -> CGEventRef;
    fn CGEventCreateScrollWheelEvent(source: CGEventSourceRef, units: u32, wheel_count: u32, wheel1: i32) -> CGEventRef;
    fn CGEventCreateKeyboardEvent(source: CGEventSourceRef, virtual_key: u16, key_down: bool) -> CGEventRef;
    fn CGEventKeyboardSetUnicodeString(event: CGEventRef, string_length: usize, unicode_string: *const u16);
    fn CGEventSetFlags(event: CGEventRef, flags: u64);
    fn CGEventPost(tap: u32, event: CGEventRef);
    fn CGEventPostToPid(pid: i32, event: CGEventRef);
    fn CGEventSourceCreate(state_id: i32) -> CGEventSourceRef;
    fn CGPreflightScreenCaptureAccess() -> bool;
    fn CGRequestScreenCaptureAccess() -> bool;
    fn CGWindowListCopyWindowInfo(option: u32, relative_to_window: u32) -> CFArrayRef;
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> bool;
    fn AXIsProcessTrustedWithOptions(options: CFTypeRef) -> bool;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFBooleanTrue: CFTypeRef;
    fn CFRelease(cf: CFTypeRef);
    fn CFDataGetBytePtr(the_data: CFDataRef) -> *const u8;
    fn CFDataGetLength(the_data: CFDataRef) -> isize;
    fn CFArrayGetCount(the_array: CFArrayRef) -> isize;
    fn CFArrayGetValueAtIndex(the_array: CFArrayRef, idx: isize) -> CFTypeRef;
    fn CFDictionaryCreate(
        allocator: CFTypeRef,
        keys: *const CFTypeRef,
        values: *const CFTypeRef,
        num_values: isize,
        key_callbacks: *const c_void,
        value_callbacks: *const c_void,
    ) -> CFTypeRef;
    fn CFDictionaryGetValue(the_dict: CFTypeRef, key: CFTypeRef) -> CFTypeRef;
    fn CFStringCreateWithCString(alloc: CFTypeRef, c_str: *const i8, encoding: u32) -> CFStringRef;
    fn CFStringGetLength(the_string: CFStringRef) -> isize;
    fn CFStringGetCString(the_string: CFStringRef, buffer: *mut i8, buffer_size: isize, encoding: u32) -> bool;
    fn CFNumberGetValue(number: CFTypeRef, the_type: i32, value_ptr: *mut c_void) -> bool;
}

const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;
const K_CF_NUMBER_SINT32_TYPE: i32 = 3;
const K_CF_NUMBER_SINT64_TYPE: i32 = 4;

struct NoopIndicator;

impl IndicatorBackend for NoopIndicator {
    fn show(&mut self, _label: &str) {}
    fn idle(&mut self) {}
}

struct MacWindowRef {
    window_id: u32,
    pid: i32,
    title: String,
}

pub struct MacDesktop {
    windows: HashMap<String, MacWindowRef>,
}

impl MacDesktop {
    pub fn new() -> Result<Self, String> {
        Ok(Self { windows: HashMap::new() })
    }

    fn resolve(&self, id: &str) -> Result<&MacWindowRef, String> {
        self.windows
            .get(id)
            .ok_or_else(|| "Window unavailable. Call window_list again.".to_string())
    }
}

unsafe fn cf_key(name: &str) -> CFStringRef {
    let c = std::ffi::CString::new(name).unwrap();
    unsafe { CFStringCreateWithCString(ptr::null(), c.as_ptr(), K_CF_STRING_ENCODING_UTF8) }
}

unsafe fn cf_string_to_rust(s: CFStringRef) -> Option<String> {
    if s.is_null() {
        return None;
    }
    let len = unsafe { CFStringGetLength(s) };
    let cap = (len * 4 + 2).max(64) as usize;
    let mut buf = vec![0i8; cap];
    let ok = unsafe { CFStringGetCString(s, buf.as_mut_ptr(), cap as isize, K_CF_STRING_ENCODING_UTF8) };
    if !ok {
        return None;
    }
    let cstr = unsafe { std::ffi::CStr::from_ptr(buf.as_ptr()) };
    Some(cstr.to_string_lossy().into_owned())
}

unsafe fn dict_i64(dict: CFTypeRef, key: &str) -> Option<i64> {
    let k = unsafe { cf_key(key) };
    let v = unsafe { CFDictionaryGetValue(dict, k) };
    unsafe { CFRelease(k) };
    if v.is_null() {
        return None;
    }
    let mut out: i64 = 0;
    if unsafe { CFNumberGetValue(v, K_CF_NUMBER_SINT64_TYPE, &mut out as *mut _ as *mut c_void) } {
        return Some(out);
    }
    let mut out32: i32 = 0;
    if unsafe { CFNumberGetValue(v, K_CF_NUMBER_SINT32_TYPE, &mut out32 as *mut _ as *mut c_void) } {
        return Some(out32 as i64);
    }
    None
}

unsafe fn dict_string(dict: CFTypeRef, key: &str) -> Option<String> {
    let k = unsafe { cf_key(key) };
    let v = unsafe { CFDictionaryGetValue(dict, k) };
    unsafe { CFRelease(k) };
    unsafe { cf_string_to_rust(v) }
}

fn list_cg_windows() -> Vec<MacWindowRef> {
    let mut out = Vec::new();
    unsafe {
        let arr = CGWindowListCopyWindowInfo(K_CG_WINDOW_LIST_OPTION_ON_SCREEN_ONLY, K_CG_NULL_WINDOW_ID);
        if arr.is_null() {
            return out;
        }
        let own_pid = std::process::id() as i32;
        let count = CFArrayGetCount(arr);
        for i in 0..count {
            let dict = CFArrayGetValueAtIndex(arr, i);
            if dict.is_null() {
                continue;
            }
            let layer = dict_i64(dict, "kCGWindowLayer").unwrap_or(-1);
            if layer != 0 {
                continue;
            }
            let pid = dict_i64(dict, "kCGWindowOwnerPID").unwrap_or(0) as i32;
            if pid <= 0 || pid == own_pid {
                continue;
            }
            let window_id = dict_i64(dict, "kCGWindowNumber").unwrap_or(0) as u32;
            if window_id == 0 {
                continue;
            }
            let owner = dict_string(dict, "kCGWindowOwnerName").unwrap_or_default();
            let name = dict_string(dict, "kCGWindowName").unwrap_or_default();
            let title = if name.is_empty() { owner } else { format!("{owner} — {name}") };
            if !title.is_empty() {
                out.push(MacWindowRef { window_id, pid, title });
            }
        }
        CFRelease(arr);
    }
    out
}

unsafe fn cg_image_to_rgba(image: CGImageRef) -> Result<RgbaImage, String> {
    if image.is_null() {
        return Err("Screen capture failed. Grant Screen Recording permission in System Settings.".to_string());
    }
    let width = unsafe { CGImageGetWidth(image) };
    let height = unsafe { CGImageGetHeight(image) };
    let bpr = unsafe { CGImageGetBytesPerRow(image) };
    let provider = unsafe { CGImageGetDataProvider(image) };
    if provider.is_null() {
        unsafe { CGImageRelease(image) };
        return Err("Screen capture returned no pixel provider.".to_string());
    }
    let data = unsafe { CGDataProviderCopyData(provider) };
    if data.is_null() {
        unsafe { CGImageRelease(image) };
        return Err("Screen capture returned no pixel data.".to_string());
    }
    let ptr = unsafe { CFDataGetBytePtr(data) };
    let len = unsafe { CFDataGetLength(data) } as usize;
    let slice = unsafe { std::slice::from_raw_parts(ptr, len) };

    let mut pixels = vec![0u8; width * height * 4];
    for y in 0..height {
        let src_row = y * bpr;
        let dst_row = y * width * 4;
        for x in 0..width {
            let s = src_row + x * 4;
            let d = dst_row + x * 4;
            if s + 3 < slice.len() {
                // CoreGraphics returns BGRA bytes on little-endian Apple Silicon / Intel.
                pixels[d] = slice[s + 2];
                pixels[d + 1] = slice[s + 1];
                pixels[d + 2] = slice[s];
                pixels[d + 3] = 255;
            }
        }
    }
    unsafe {
        CFRelease(data);
        CGImageRelease(image);
    }
    Ok(RgbaImage {
        width: width as u32,
        height: height as u32,
        pixels,
    })
}

fn current_mouse_pos() -> Option<CGPoint> {
    unsafe {
        let ev = CGEventCreate(ptr::null_mut());
        if ev.is_null() {
            return None;
        }
        let loc = CGEventGetLocation(ev);
        CFRelease(ev);
        Some(loc)
    }
}

fn post_mouse(source: CGEventSourceRef, event_type: u32, point: CGPoint, button: u32) {
    unsafe {
        let ev = CGEventCreateMouseEvent(source, event_type, point, button);
        if !ev.is_null() {
            CGEventPost(K_CG_HID_EVENT_TAP, ev);
            CFRelease(ev);
        }
    }
}

fn mac_keycode(key: &str) -> Option<u16> {
    Some(match key {
        "a" => 0, "s" => 1, "d" => 2, "f" => 3, "h" => 4, "g" => 5, "z" => 6, "x" => 7,
        "c" => 8, "v" => 9, "b" => 11, "q" => 12, "w" => 13, "e" => 14, "r" => 15,
        "y" => 16, "t" => 17, "1" => 18, "2" => 19, "3" => 20, "4" => 21, "6" => 22,
        "5" => 23, "9" => 25, "7" => 26, "8" => 28, "0" => 29, "o" => 31, "u" => 32,
        "i" => 34, "p" => 35, "enter" | "return" => 36, "l" => 37, "j" => 38, "k" => 40,
        "n" => 45, "m" => 46, "tab" => 48, "space" => 49, "backspace" => 51,
        "escape" | "esc" => 53, "delete" => 117, "home" => 115, "end" => 119,
        "pageup" => 116, "pagedown" => 121, "left" => 123, "right" => 124,
        "down" => 125, "up" => 126,
        _ => return None,
    })
}

fn parse_mac_shortcut(spec: &str) -> Result<(u64, u16), String> {
    let lower = spec.to_lowercase();
    let mut parts: Vec<&str> = lower.split('+').collect();
    let key = parts.pop().unwrap_or_default();
    let mut flags: u64 = 0;
    for m in parts {
        let bit = match m {
            "ctrl" | "control" => K_CG_EVENT_FLAG_MASK_CONTROL,
            "shift" => K_CG_EVENT_FLAG_MASK_SHIFT,
            "alt" | "option" => K_CG_EVENT_FLAG_MASK_ALTERNATE,
            "cmd" | "super" | "command" => K_CG_EVENT_FLAG_MASK_COMMAND,
            _ => return Err("Invalid modifiers".to_string()),
        };
        if flags & bit != 0 {
            return Err("Invalid modifiers".to_string());
        }
        flags |= bit;
    }
    let code = mac_keycode(key).ok_or_else(|| "Unsupported key".to_string())?;
    Ok((flags, code))
}

impl DesktopBackend for MacDesktop {
    fn status(&mut self, request: bool) -> Result<String, String> {
        let screen = unsafe {
            if request {
                CGRequestScreenCaptureAccess()
            } else {
                CGPreflightScreenCaptureAccess()
            }
        };
        let accessibility = unsafe {
            if request {
                let key = cf_key("AXTrustedCheckOptionPrompt");
                let keys = [key];
                let values = [kCFBooleanTrue];
                let dict = CFDictionaryCreate(
                    ptr::null(),
                    keys.as_ptr(),
                    values.as_ptr(),
                    1,
                    ptr::null(),
                    ptr::null(),
                );
                let trusted = AXIsProcessTrustedWithOptions(dict);
                if !dict.is_null() {
                    CFRelease(dict);
                }
                CFRelease(key);
                trusted
            } else {
                AXIsProcessTrusted()
            }
        };
        let windows: Vec<String> = list_cg_windows().into_iter().map(|w| w.title).collect();
        Ok(json!({
            "platform": "darwin",
            "screenRecording": screen,
            "accessibility": accessibility,
            "windows": windows,
        })
        .to_string())
    }

    fn displays(&mut self) -> Result<Vec<DisplayInfo>, String> {
        let mut ids = [0u32; 16];
        let mut count = 0u32;
        let rc = unsafe { CGGetActiveDisplayList(ids.len() as u32, ids.as_mut_ptr(), &mut count) };
        if rc != 0 || count == 0 {
            return Err("No active macOS displays found.".to_string());
        }
        Ok(ids[..count as usize]
            .iter()
            .map(|&id| {
                let r = unsafe { CGDisplayBounds(id) };
                DisplayInfo {
                    left: r.origin.x as i32,
                    top: r.origin.y as i32,
                    width: r.size.width as i32,
                    height: r.size.height as i32,
                }
            })
            .collect())
    }

    fn front(&mut self) -> Result<String, String> {
        Ok(list_cg_windows().into_iter().next().map(|w| w.title).unwrap_or_default())
    }

    fn capture(&mut self, display: &DisplayInfo) -> Result<RgbaImage, String> {
        let mut ids = [0u32; 16];
        let mut count = 0u32;
        unsafe { CGGetActiveDisplayList(ids.len() as u32, ids.as_mut_ptr(), &mut count) };
        let target_id = ids[..count as usize]
            .iter()
            .copied()
            .find(|&id| {
                let r = unsafe { CGDisplayBounds(id) };
                r.origin.x as i32 == display.left && r.origin.y as i32 == display.top
            })
            .unwrap_or_else(|| ids[0]);
        let img = unsafe { CGDisplayCreateImage(target_id) };
        unsafe { cg_image_to_rgba(img) }
    }

    fn focus(&mut self, title: &str) -> Result<(), String> {
        let out = Command::new("/usr/bin/osascript")
            .args([
                "-e",
                &format!(
                    "tell application \"{}\" to activate",
                    title.replace('\\', "\\\\").replace('"', "\\\"")
                ),
            ])
            .status()
            .map_err(|e| format!("Failed to activate app: {e}"))?;
        if !out.success() {
            return Err("macOS denied focus change.".to_string());
        }
        Ok(())
    }

    fn mouse(&mut self, action: MouseAction, start: (i32, i32)) -> Result<(), String> {
        let source = unsafe { CGEventSourceCreate(K_CG_EVENT_SOURCE_STATE_COMBINED_SESSION_STATE) };
        let restore = if !matches!(action, MouseAction::Move) { current_mouse_pos() } else { None };
        let pt = CGPoint { x: start.0 as f64, y: start.1 as f64 };
        post_mouse(source, K_CG_EVENT_MOUSE_MOVED, pt, K_CG_MOUSE_BUTTON_LEFT);
        thread::sleep(Duration::from_millis(30));

        match action {
            MouseAction::Move => {}
            MouseAction::Scroll { lines } => unsafe {
                let ev = CGEventCreateScrollWheelEvent(source, K_CG_SCROLL_EVENT_UNIT_LINE, 1, lines);
                if !ev.is_null() {
                    CGEventPost(K_CG_HID_EVENT_TAP, ev);
                    CFRelease(ev);
                }
            },
            MouseAction::Click => {
                post_mouse(source, K_CG_EVENT_LEFT_MOUSE_DOWN, pt, K_CG_MOUSE_BUTTON_LEFT);
                post_mouse(source, K_CG_EVENT_LEFT_MOUSE_UP, pt, K_CG_MOUSE_BUTTON_LEFT);
            }
            MouseAction::DoubleClick => {
                for _ in 0..2 {
                    post_mouse(source, K_CG_EVENT_LEFT_MOUSE_DOWN, pt, K_CG_MOUSE_BUTTON_LEFT);
                    post_mouse(source, K_CG_EVENT_LEFT_MOUSE_UP, pt, K_CG_MOUSE_BUTTON_LEFT);
                    thread::sleep(Duration::from_millis(50));
                }
            }
            MouseAction::RightClick => {
                post_mouse(source, K_CG_EVENT_RIGHT_MOUSE_DOWN, pt, K_CG_MOUSE_BUTTON_RIGHT);
                post_mouse(source, K_CG_EVENT_RIGHT_MOUSE_UP, pt, K_CG_MOUSE_BUTTON_RIGHT);
            }
            MouseAction::Drag { end } => {
                post_mouse(source, K_CG_EVENT_LEFT_MOUSE_DOWN, pt, K_CG_MOUSE_BUTTON_LEFT);
                for step in 1..=12 {
                    let p = CGPoint {
                        x: (start.0 + (end.0 - start.0) * step / 12) as f64,
                        y: (start.1 + (end.1 - start.1) * step / 12) as f64,
                    };
                    post_mouse(source, K_CG_EVENT_LEFT_MOUSE_DRAGGED, p, K_CG_MOUSE_BUTTON_LEFT);
                    thread::sleep(Duration::from_millis(15));
                }
                let ep = CGPoint { x: end.0 as f64, y: end.1 as f64 };
                post_mouse(source, K_CG_EVENT_LEFT_MOUSE_UP, ep, K_CG_MOUSE_BUTTON_LEFT);
            }
        }
        if let Some(orig) = restore {
            post_mouse(source, K_CG_EVENT_MOUSE_MOVED, orig, K_CG_MOUSE_BUTTON_LEFT);
        }
        if !source.is_null() {
            unsafe { CFRelease(source) };
        }
        Ok(())
    }

    fn type_text(&mut self, text: &str) -> Result<(), String> {
        let source = unsafe { CGEventSourceCreate(K_CG_EVENT_SOURCE_STATE_COMBINED_SESSION_STATE) };
        let utf16: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            let down = CGEventCreateKeyboardEvent(source, 0, true);
            let up = CGEventCreateKeyboardEvent(source, 0, false);
            if !down.is_null() && !up.is_null() {
                CGEventKeyboardSetUnicodeString(down, utf16.len(), utf16.as_ptr());
                CGEventKeyboardSetUnicodeString(up, utf16.len(), utf16.as_ptr());
                CGEventPost(K_CG_HID_EVENT_TAP, down);
                CGEventPost(K_CG_HID_EVENT_TAP, up);
            }
            if !down.is_null() { CFRelease(down); }
            if !up.is_null() { CFRelease(up); }
            if !source.is_null() { CFRelease(source); }
        }
        Ok(())
    }

    fn key(&mut self, key: &str) -> Result<(), String> {
        let (flags, code) = parse_mac_shortcut(key)?;
        let source = unsafe { CGEventSourceCreate(K_CG_EVENT_SOURCE_STATE_COMBINED_SESSION_STATE) };
        unsafe {
            let down = CGEventCreateKeyboardEvent(source, code, true);
            let up = CGEventCreateKeyboardEvent(source, code, false);
            if !down.is_null() && !up.is_null() {
                CGEventSetFlags(down, flags);
                CGEventSetFlags(up, flags);
                CGEventPost(K_CG_HID_EVENT_TAP, down);
                CGEventPost(K_CG_HID_EVENT_TAP, up);
            }
            if !down.is_null() { CFRelease(down); }
            if !up.is_null() { CFRelease(up); }
            if !source.is_null() { CFRelease(source); }
        }
        Ok(())
    }

    fn window_list(&mut self) -> Result<Vec<WindowInfo>, String> {
        let listed = list_cg_windows();
        self.windows.clear();
        let mut out = Vec::with_capacity(listed.len());
        for w in listed {
            let id = random_id();
            let title = w.title.clone();
            self.windows.insert(id.clone(), w);
            out.push(WindowInfo { id, title });
        }
        Ok(out)
    }

    fn window_rect(&mut self, id: &str) -> Result<DisplayInfo, String> {
        let _ = self.resolve(id)?;
        Ok(DisplayInfo { left: 0, top: 0, width: 1, height: 1 })
    }

    fn window_capture(&mut self, id: &str) -> Result<(RgbaImage, DisplayInfo), String> {
        let w = self.resolve(id)?;
        let null_rect = CGRect {
            origin: CGPoint { x: 0.0, y: 0.0 },
            size: CGSize { width: 0.0, height: 0.0 },
        };
        let img = unsafe {
            CGWindowListCreateImage(
                null_rect,
                K_CG_WINDOW_LIST_OPTION_INCLUDING_WINDOW,
                w.window_id,
                K_CG_WINDOW_IMAGE_BOUNDS_IGNORE_FRAMING,
            )
        };
        let rgba = unsafe { cg_image_to_rgba(img)? };
        let rect = DisplayInfo {
            left: 0,
            top: 0,
            width: rgba.width as i32,
            height: rgba.height as i32,
        };
        Ok((rgba, rect))
    }

    fn window_type(&mut self, id: &str, text: &str) -> Result<(), String> {
        let w = self.resolve(id)?;
        let source = unsafe { CGEventSourceCreate(K_CG_EVENT_SOURCE_STATE_COMBINED_SESSION_STATE) };
        let utf16: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            let down = CGEventCreateKeyboardEvent(source, 0, true);
            let up = CGEventCreateKeyboardEvent(source, 0, false);
            if !down.is_null() && !up.is_null() {
                CGEventKeyboardSetUnicodeString(down, utf16.len(), utf16.as_ptr());
                CGEventKeyboardSetUnicodeString(up, utf16.len(), utf16.as_ptr());
                CGEventPostToPid(w.pid, down);
                CGEventPostToPid(w.pid, up);
            }
            if !down.is_null() { CFRelease(down); }
            if !up.is_null() { CFRelease(up); }
            if !source.is_null() { CFRelease(source); }
        }
        Ok(())
    }

    fn window_key(&mut self, id: &str, key: &str) -> Result<(), String> {
        let w = self.resolve(id)?;
        let (flags, code) = parse_mac_shortcut(key)?;
        let source = unsafe { CGEventSourceCreate(K_CG_EVENT_SOURCE_STATE_COMBINED_SESSION_STATE) };
        unsafe {
            let down = CGEventCreateKeyboardEvent(source, code, true);
            let up = CGEventCreateKeyboardEvent(source, code, false);
            if !down.is_null() && !up.is_null() {
                CGEventSetFlags(down, flags);
                CGEventSetFlags(up, flags);
                CGEventPostToPid(w.pid, down);
                CGEventPostToPid(w.pid, up);
            }
            if !down.is_null() { CFRelease(down); }
            if !up.is_null() { CFRelease(up); }
            if !source.is_null() { CFRelease(source); }
        }
        Ok(())
    }
}

pub struct MacAccessibility;

impl MacAccessibility {
    pub fn new() -> Result<Self, String> {
        Ok(Self)
    }
}

impl AccessibilityBackend for MacAccessibility {
    fn status(&mut self) -> Result<Value, String> {
        Ok(json!({ "api": "AX", "authorized": unsafe { AXIsProcessTrusted() } }))
    }

    fn windows(&mut self) -> Result<Vec<WindowInfo>, String> {
        if !unsafe { AXIsProcessTrusted() } {
            return Err("Grant Accessibility permission to the MCP host in System Settings.".to_string());
        }
        Ok(list_cg_windows()
            .into_iter()
            .map(|w| WindowInfo { id: w.window_id.to_string(), title: w.title })
            .collect())
    }

    fn activate(&mut self, _window_id: &str) -> Result<(), String> {
        Err("AX window activation is not yet ported in Rust macOS backend.".to_string())
    }

    fn apps(&mut self, query: &str) -> Result<Vec<AppInfo>, String> {
        let needle = query.to_lowercase();
        let mut dirs = vec![
            PathBuf::from("/Applications"),
            PathBuf::from("/Applications/Utilities"),
            PathBuf::from("/System/Applications"),
            PathBuf::from("/System/Applications/Utilities"),
        ];
        if let Some(home) = std::env::var_os("HOME") {
            dirs.push(PathBuf::from(home).join("Applications"));
        }
        let mut found = Vec::new();
        for dir in dirs {
            let Ok(entries) = std::fs::read_dir(dir) else { continue };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) != Some("app") {
                    continue;
                }
                let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else { continue };
                if stem.to_lowercase().contains(&needle) {
                    found.push(AppInfo {
                        id: path.to_string_lossy().into_owned(),
                        name: stem.to_string(),
                    });
                }
            }
        }
        found.truncate(100);
        Ok(found)
    }

    fn launch(&mut self, app_id: &str) -> Result<(), String> {
        let status = Command::new("/usr/bin/open")
            .args(["-a", app_id])
            .status()
            .map_err(|e| format!("Failed to launch app: {e}"))?;
        if !status.success() {
            return Err("macOS could not launch the application.".to_string());
        }
        Ok(())
    }

    fn tree(&mut self, _window_id: &str) -> Result<Vec<TreeNode>, String> {
        Err("AX tree reading is not yet ported in Rust macOS backend.".to_string())
    }

    fn invoke(&mut self, _node_id: usize, _action: &str) -> Result<(), String> {
        Err("AX invoke is not yet ported in Rust macOS backend.".to_string())
    }

    fn set_value(&mut self, _node_id: usize, _value: &Value) -> Result<(), String> {
        Err("AX set_value is not yet ported in Rust macOS backend.".to_string())
    }
}

pub fn create_desktop() -> Result<Box<dyn DesktopBackend>, String> {
    MacDesktop::new().map(|d| Box::new(d) as Box<dyn DesktopBackend>)
}

pub fn create_accessibility() -> Result<Box<dyn AccessibilityBackend>, String> {
    MacAccessibility::new().map(|a| Box::new(a) as Box<dyn AccessibilityBackend>)
}

pub fn create_indicator(_enabled: bool) -> Box<dyn IndicatorBackend> {
    Box::new(NoopIndicator)
}
