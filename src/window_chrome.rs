use eframe::egui;
use log::warn;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, AtomicU8, Ordering};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, DefWindowProcW, GWLP_WNDPROC, GetClientRect, HTBOTTOM, HTBOTTOMLEFT,
    HTBOTTOMRIGHT, HTCAPTION, HTCLIENT, HTLEFT, HTRIGHT, HTTOP, HTTOPLEFT, HTTOPRIGHT, IsZoomed,
    SetWindowLongPtrW, WM_NCHITTEST, WNDPROC,
};

static INSTALLED: AtomicBool = AtomicBool::new(false);
static BORDER_PX: AtomicI32 = AtomicI32::new(8);
static TITLE_BAR_PX: AtomicI32 = AtomicI32::new(32);
static TITLE_BUTTONS_PX: AtomicI32 = AtomicI32::new(138);
static PREV_WNDPROC: AtomicIsize = AtomicIsize::new(0);
static MAIN_HWND: AtomicIsize = AtomicIsize::new(0);
/// Last z-order mode applied: 0 = normal, 1 = always-on-top, 2 = over everything.
/// 0xFF forces the first application after startup.
static APPLIED_TOP_MODE: AtomicU8 = AtomicU8::new(0xFF);

pub fn update_topmost(always_on_top: bool, over_everything: bool) {
    let hwnd_raw = MAIN_HWND.load(Ordering::Relaxed);
    if hwnd_raw == 0 {
        return;
    }

    let desired_mode = if over_everything {
        2
    } else if always_on_top {
        1
    } else {
        0
    };
    if APPLIED_TOP_MODE.load(Ordering::Relaxed) == desired_mode {
        return;
    }

    let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);

    unsafe {
        use windows::Win32::UI::WindowsAndMessaging::{
            GWL_EXSTYLE, GetWindowLongPtrW, HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOACTIVATE,
            SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SetWindowLongPtrW, SetWindowPos, WS_EX_TOPMOST,
        };

        if over_everything {
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            if (ex & WS_EX_TOPMOST.0 as isize) == 0 {
                let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | WS_EX_TOPMOST.0 as isize);
            }
            let _ = SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        } else if always_on_top {
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            if (ex & WS_EX_TOPMOST.0 as isize) == 0 {
                let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | WS_EX_TOPMOST.0 as isize);
            }
            let _ = SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        } else {
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            if (ex & WS_EX_TOPMOST.0 as isize) != 0 {
                let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex & !(WS_EX_TOPMOST.0 as isize));
            }
            let _ = SetWindowPos(
                hwnd,
                HWND_NOTOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }

    APPLIED_TOP_MODE.store(desired_mode, Ordering::Relaxed);
}

pub fn update_metrics(ctx: &egui::Context, border: f32, title_bar: f32, title_buttons: f32) {
    let scale = ctx.pixels_per_point();
    BORDER_PX.store((border * scale).round().max(4.0) as i32, Ordering::Relaxed);
    TITLE_BAR_PX.store(
        (title_bar * scale).round().max(1.0) as i32,
        Ordering::Relaxed,
    );
    TITLE_BUTTONS_PX.store(
        (title_buttons * scale).round().max(0.0) as i32,
        Ordering::Relaxed,
    );
}

pub fn install(frame: &eframe::Frame) -> bool {
    let Ok(handle) = frame.window_handle() else {
        warn!("window chrome: missing window handle");
        return false;
    };

    let hwnd = match handle.as_raw() {
        RawWindowHandle::Win32(win32) => HWND(win32.hwnd.get() as *mut core::ffi::c_void),
        _ => {
            warn!("window chrome: unsupported window handle");
            return false;
        }
    };

    MAIN_HWND.store(hwnd.0 as isize, Ordering::Release);

    if INSTALLED.load(Ordering::Acquire) {
        return true;
    }

    unsafe {
        let prev = SetWindowLongPtrW(hwnd, GWLP_WNDPROC, chrome_wnd_proc as *const () as isize);
        if prev == 0 {
            warn!("window chrome: failed to subclass window");
            return false;
        }
        PREV_WNDPROC.store(prev, Ordering::Release);
    }

    INSTALLED.store(true, Ordering::Release);
    true
}

unsafe extern "system" fn chrome_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_NCHITTEST {
        if unsafe { IsZoomed(hwnd).as_bool() } {
            return LRESULT(HTCLIENT as isize);
        }

        let mut pt = POINT {
            x: (lparam.0 as u32 & 0xFFFF) as i16 as i32,
            y: ((lparam.0 as u32 >> 16) & 0xFFFF) as i16 as i32,
        };
        let _ = unsafe { ScreenToClient(hwnd, &mut pt) };

        let mut rect = RECT::default();
        let _ = unsafe { GetClientRect(hwnd, &mut rect) };
        let w = rect.right - rect.left;
        let h = rect.bottom - rect.top;

        let b = BORDER_PX.load(Ordering::Relaxed);
        let title_h = TITLE_BAR_PX.load(Ordering::Relaxed);
        let buttons_w = TITLE_BUTTONS_PX.load(Ordering::Relaxed);

        let on_l = pt.x < b;
        let on_r = pt.x >= w - b;
        let on_t = pt.y < b;
        let on_b = pt.y >= h - b;

        let hit = match (on_l, on_r, on_t, on_b) {
            (true, _, true, _) => HTTOPLEFT,
            (_, true, true, _) => HTTOPRIGHT,
            (true, _, _, true) => HTBOTTOMLEFT,
            (_, true, _, true) => HTBOTTOMRIGHT,
            (true, _, _, _) => HTLEFT,
            (_, true, _, _) => HTRIGHT,
            (_, _, true, _) => HTTOP,
            (_, _, _, true) => HTBOTTOM,
            _ if pt.y < title_h && pt.x < w - buttons_w => HTCAPTION,
            _ => HTCLIENT,
        };

        return LRESULT(hit as isize);
    }

    let prev = PREV_WNDPROC.load(Ordering::Relaxed);
    if prev == 0 {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }

    let prev_proc: WNDPROC = Some(unsafe {
        std::mem::transmute::<isize, unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT>(
            prev,
        )
    });
    unsafe { CallWindowProcW(prev_proc, hwnd, msg, wparam, lparam) }
}
