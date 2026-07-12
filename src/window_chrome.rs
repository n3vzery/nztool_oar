use eframe::egui;
use log::warn;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, Ordering};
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
    if INSTALLED.load(Ordering::Acquire) {
        return true;
    }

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
