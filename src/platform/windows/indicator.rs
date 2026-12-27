//! Click-through, no-activate, capture-excluded status banner at the top of the primary display.

use std::sync::Mutex;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, CreateFontW, CreateSolidBrush,
    DEFAULT_CHARSET, DT_LEFT, DT_SINGLELINE, DT_VCENTER, DeleteObject, DrawTextW, EndPaint,
    FF_SWISS, FW_BOLD, FillRect, GetDC, GetTextExtentPoint32W, HFONT, InvalidateRect,
    OUT_DEFAULT_PRECIS, PAINTSTRUCT, ReleaseDC, SelectObject, SetBkMode, SetTextColor,
    TRANSPARENT, VARIABLE_PITCH,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect, GetMessageW,
    GetSystemMetrics, HWND_TOPMOST, KillTimer, LWA_ALPHA, MSG, PostMessageW, PostQuitMessage,
    RegisterClassW, SM_CXSCREEN, SW_HIDE, SWP_NOACTIVATE, SWP_SHOWWINDOW, SetLayeredWindowAttributes,
    SetTimer, SetWindowDisplayAffinity, SetWindowPos, ShowWindow, TranslateMessage,
    WDA_EXCLUDEFROMCAPTURE, WINDOW_EX_STYLE, WM_APP, WM_CLOSE, WM_DESTROY, WM_PAINT, WM_TIMER,
    WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::w;

use super::{to_wide, wide_to_string};
use crate::core::IndicatorBackend;

const WM_INDICATOR_SHOW: u32 = WM_APP + 1;
const WM_INDICATOR_IDLE: u32 = WM_APP + 2;
const HIDE_TIMER: usize = 1;
const HIDE_DELAY_MS: u32 = 1800;

static LABEL: Mutex<Vec<u16>> = Mutex::new(Vec::new());
static FONT: Mutex<isize> = Mutex::new(0);

struct NoopIndicator;

impl IndicatorBackend for NoopIndicator {
    fn show(&mut self, _label: &str) {}
    fn idle(&mut self) {}
}

struct WindowsIndicator {
    hwnd: isize,
}

impl WindowsIndicator {
    fn post(&self, msg: u32) {
        unsafe {
            let _ = PostMessageW(Some(HWND(self.hwnd as *mut _)), msg, WPARAM(0), LPARAM(0));
        }
    }
}

impl IndicatorBackend for WindowsIndicator {
    fn show(&mut self, label: &str) {
        if let Ok(mut guard) = LABEL.lock() {
            *guard = to_wide(label);
        }
        self.post(WM_INDICATOR_SHOW);
    }

    fn idle(&mut self) {
        self.post(WM_INDICATOR_IDLE);
    }
}

impl Drop for WindowsIndicator {
    fn drop(&mut self) {
        self.post(WM_CLOSE);
    }
}

pub fn create(enabled: bool) -> Box<dyn IndicatorBackend> {
    if !enabled || std::env::var("GITHUB_ACTIONS").as_deref() == Ok("true") {
        return Box::new(NoopIndicator);
    }
    let (tx, rx) = mpsc::channel::<isize>();
    thread::spawn(move || run_window(tx));
    match rx.recv_timeout(Duration::from_secs(3)) {
        Ok(hwnd) if hwnd != 0 => Box::new(WindowsIndicator { hwnd }),
        _ => Box::new(NoopIndicator),
    }
}

fn scaled(hwnd: HWND, value: i32) -> i32 {
    let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96) as i32;
    value * dpi / 96
}

fn current_label() -> Vec<u16> {
    let label = LABEL.lock().map(|g| g.clone()).unwrap_or_default();
    if label.len() <= 1 {
        to_wide("AI Controlling Desktop")
    } else {
        label
    }
}

fn font(hwnd: HWND) -> HFONT {
    let mut cached = FONT.lock().unwrap_or_else(|p| p.into_inner());
    if *cached == 0 {
        let created = unsafe {
            CreateFontW(
                -scaled(hwnd, 15),
                0,
                0,
                0,
                FW_BOLD.0 as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                CLEARTYPE_QUALITY,
                (VARIABLE_PITCH.0 | FF_SWISS.0) as u32,
                w!("Segoe UI"),
            )
        };
        *cached = created.0 as isize;
    }
    HFONT(*cached as *mut _)
}

fn reposition(hwnd: HWND) {
    unsafe {
        let text = current_label();
        let hdc = GetDC(Some(hwnd));
        let previous = SelectObject(hdc, font(hwnd).into());
        let mut size = SIZE::default();
        let len = text.len().saturating_sub(1);
        let _ = GetTextExtentPoint32W(hdc, &text[..len], &mut size);
        let mut dot = SIZE::default();
        let dot_text = to_wide("\u{25CF}");
        let _ = GetTextExtentPoint32W(hdc, &dot_text[..1], &mut dot);
        SelectObject(hdc, previous);
        ReleaseDC(Some(hwnd), hdc);

        let pad_x = scaled(hwnd, 14);
        let pad_y = scaled(hwnd, 6);
        let gap = scaled(hwnd, 6);
        let width = pad_x * 2 + dot.cx + gap + size.cx + 4;
        let height = pad_y * 2 + size.cy.max(dot.cy) + 4;
        let screen_w = GetSystemMetrics(SM_CXSCREEN);
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            (screen_w - width) / 2,
            scaled(hwnd, 14),
            width,
            height,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        let _ = InvalidateRect(Some(hwnd), None, true);
    }
}

fn paint(hwnd: HWND) {
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let hdc = BeginPaint(hwnd, &mut ps);
        let mut rc = RECT::default();
        let _ = GetClientRect(hwnd, &mut rc);

        // #18a8ff border, #141418 body (COLORREF is 0x00BBGGRR).
        let border = CreateSolidBrush(COLORREF(0x00FF_A818));
        FillRect(hdc, &rc, border);
        let _ = DeleteObject(border.into());
        let inner = RECT { left: rc.left + 2, top: rc.top + 2, right: rc.right - 2, bottom: rc.bottom - 2 };
        let body = CreateSolidBrush(COLORREF(0x0018_1414));
        FillRect(hdc, &inner, body);
        let _ = DeleteObject(body.into());

        SetBkMode(hdc, TRANSPARENT);
        let previous = SelectObject(hdc, font(hwnd).into());
        let pad_x = scaled(hwnd, 14);
        let gap = scaled(hwnd, 6);

        let mut dot = to_wide("\u{25CF}");
        let mut dot_size = SIZE::default();
        let _ = GetTextExtentPoint32W(hdc, &dot[..1], &mut dot_size);
        SetTextColor(hdc, COLORREF(0x00FF_C43E));
        let mut dot_rect = RECT { left: inner.left + pad_x, ..inner };
        DrawTextW(hdc, &mut dot[..1], &mut dot_rect, DT_LEFT | DT_SINGLELINE | DT_VCENTER);

        let mut text = current_label();
        let len = text.len().saturating_sub(1);
        SetTextColor(hdc, COLORREF(0x00FF_FFFF));
        let mut text_rect = RECT { left: inner.left + pad_x + dot_size.cx + gap, ..inner };
        DrawTextW(hdc, &mut text[..len], &mut text_rect, DT_LEFT | DT_SINGLELINE | DT_VCENTER);

        SelectObject(hdc, previous);
        let _ = EndPaint(hwnd, &ps);
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_INDICATOR_SHOW => {
                let _ = KillTimer(Some(hwnd), HIDE_TIMER);
                reposition(hwnd);
                LRESULT(0)
            }
            WM_INDICATOR_IDLE => {
                SetTimer(Some(hwnd), HIDE_TIMER, HIDE_DELAY_MS, None);
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == HIDE_TIMER => {
                let _ = KillTimer(Some(hwnd), HIDE_TIMER);
                let _ = ShowWindow(hwnd, SW_HIDE);
                LRESULT(0)
            }
            WM_PAINT => {
                paint(hwnd);
                LRESULT(0)
            }
            WM_CLOSE => {
                let _ = DestroyWindow(hwnd);
                LRESULT(0)
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

fn run_window(tx: mpsc::Sender<isize>) {
    unsafe {
        let Ok(module) = GetModuleHandleW(None) else {
            let _ = tx.send(0);
            return;
        };
        let class_name = w!("NativeComputerUseIndicator");
        let class = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: module.into(),
            lpszClassName: class_name,
            ..Default::default()
        };
        RegisterClassW(&class);
        let ex_style: WINDOW_EX_STYLE =
            WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let hwnd = match CreateWindowExW(
            ex_style,
            class_name,
            w!("AI Controlling Desktop"),
            WS_POPUP,
            0,
            0,
            10,
            10,
            None,
            None,
            Some(module.into()),
            None,
        ) {
            Ok(h) => h,
            Err(_) => {
                let _ = tx.send(0);
                return;
            }
        };
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 235, LWA_ALPHA);
        // Keep the banner out of screenshots taken by desktop_screen.
        let _ = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
        let _ = tx.send(hwnd.0 as isize);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

#[allow(dead_code)]
fn _label_text() -> String {
    wide_to_string(&current_label())
}
