use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::time::Duration;

pub static OVERLAY_ENABLED: AtomicBool = AtomicBool::new(false);
pub static OVERLAY_POS: AtomicU8 = AtomicU8::new(0); // 0: Top Center, 1: Top Right, 2: Top Left, 3: Bottom Center
static OVERLAY_STARTED: AtomicBool = AtomicBool::new(false);

pub fn set_overlay_enabled(enabled: bool) {
    OVERLAY_ENABLED.store(enabled, Ordering::Relaxed);
}

pub fn is_overlay_enabled() -> bool {
    OVERLAY_ENABLED.load(Ordering::Relaxed)
}

pub fn set_overlay_pos(pos: u8) {
    OVERLAY_POS.store(pos, Ordering::Relaxed);
}

pub fn get_overlay_pos() -> u8 {
    OVERLAY_POS.load(Ordering::Relaxed)
}

pub fn start_overlay_subsystem() {
    #[cfg(windows)]
    {
        if OVERLAY_STARTED.swap(true, Ordering::SeqCst) {
            return;
        }

        std::thread::Builder::new()
            .name("oar-ingame-overlay".into())
            .spawn(move || {
                run_overlay_window();
            })
            .expect("failed to spawn overlay thread");
    }
}

#[cfg(windows)]
fn run_overlay_window() {
    use std::ptr::null_mut;

    #[repr(C)]
    #[allow(non_snake_case)]
    struct WNDCLASSEXW {
        cbSize: u32,
        style: u32,
        lpfnWndProc: unsafe extern "system" fn(isize, u32, usize, isize) -> isize,
        cbClsExtra: i32,
        cbWndExtra: i32,
        hInstance: isize,
        hIcon: isize,
        hCursor: isize,
        hbrBackground: isize,
        lpszMenuName: *const u16,
        lpszClassName: *const u16,
        hIconSm: isize,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct RECT {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    #[allow(non_snake_case)]
    struct PAINTSTRUCT {
        hdc: isize,
        fErase: i32,
        rcPaint: RECT,
        fRestore: i32,
        fIncUpdate: i32,
        rgbReserved: [u8; 32],
    }

    unsafe extern "system" {
        fn GetModuleHandleW(lpModuleName: *const u16) -> isize;
        fn RegisterClassExW(lpwcx: *const WNDCLASSEXW) -> u16;
        fn CreateWindowExW(
            dwExStyle: u32,
            lpClassName: *const u16,
            lpWindowName: *const u16,
            dwStyle: u32,
            X: i32,
            Y: i32,
            nWidth: i32,
            nHeight: i32,
            hWndParent: isize,
            hMenu: isize,
            hInstance: isize,
            lpParam: *mut core::ffi::c_void,
        ) -> isize;
        fn DefWindowProcW(hWnd: isize, Msg: u32, wParam: usize, lParam: isize) -> isize;
        fn ShowWindow(hWnd: isize, nCmdShow: i32) -> i32;
        fn SetWindowPos(
            hWnd: isize,
            hWndInsertAfter: isize,
            X: i32,
            Y: i32,
            cx: i32,
            cy: i32,
            uFlags: u32,
        ) -> i32;
        fn SetLayeredWindowAttributes(hwnd: isize, crKey: u32, bAlpha: u8, dwFlags: u32) -> i32;
        fn InvalidateRect(hWnd: isize, lpRect: *const RECT, bErase: i32) -> i32;
        fn BeginPaint(hWnd: isize, lpPaint: *mut PAINTSTRUCT) -> isize;
        fn EndPaint(hWnd: isize, lpPaint: *const PAINTSTRUCT) -> i32;
        fn CreateCompatibleDC(hdc: isize) -> isize;
        fn CreateCompatibleBitmap(hdc: isize, cx: i32, cy: i32) -> isize;
        fn BitBlt(
            hdc: isize,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            hdcSrc: isize,
            x1: i32,
            y1: i32,
            rop: u32,
        ) -> i32;
        fn DeleteDC(hdc: isize) -> i32;
        fn FillRect(hDC: isize, lprc: *const RECT, hbr: isize) -> i32;
        fn CreateSolidBrush(color: u32) -> isize;
        fn DeleteObject(ho: isize) -> i32;
        fn SetTextColor(hdc: isize, color: u32) -> u32;
        fn SetBkMode(hdc: isize, mode: i32) -> i32;
        fn CreateFontW(
            cHeight: i32,
            cWidth: i32,
            cEscapement: i32,
            cOrientation: i32,
            cWeight: i32,
            bItalic: u32,
            bUnderline: u32,
            bStrikeOut: u32,
            iCharSet: u32,
            iOutPrecision: u32,
            iClipPrecision: u32,
            iQuality: u32,
            iPitchAndFamily: u32,
            pszFaceName: *const u16,
        ) -> isize;
        fn SelectObject(hdc: isize, h: isize) -> isize;
        fn DrawTextW(
            hdc: isize,
            lpchText: *const u16,
            cchText: i32,
            lprc: *mut RECT,
            format: u32,
        ) -> i32;
        fn GetWindowRect(hWnd: isize, lpRect: *mut RECT) -> i32;
        fn IsWindowVisible(hWnd: isize) -> i32;
        fn IsIconic(hWnd: isize) -> i32;
        fn EnumWindows(
            lpEnumFunc: unsafe extern "system" fn(isize, isize) -> i32,
            lParam: isize,
        ) -> i32;
        fn GetWindowThreadProcessId(hWnd: isize, lpdwProcessId: *mut u32) -> u32;
        fn OpenProcess(dwDesiredAccess: u32, bInheritHandle: i32, dwProcessId: u32) -> isize;
        fn CloseHandle(hObject: isize) -> i32;
        fn GetModuleBaseNameW(
            hProcess: isize,
            hModule: isize,
            lpBaseName: *mut u16,
            nSize: u32,
        ) -> u32;
        fn PeekMessageW(
            lpMsg: *mut MSG,
            hWnd: isize,
            wMsgFilterMin: u32,
            wMsgFilterMax: u32,
            wRemoveMsg: u32,
        ) -> i32;
        fn TranslateMessage(lpMsg: *const MSG) -> i32;
        fn DispatchMessageW(lpMsg: *const MSG) -> isize;
        fn GetForegroundWindow() -> isize;
    }

    #[repr(C)]
    #[allow(non_snake_case)]
    struct MSG {
        hwnd: isize,
        message: u32,
        wParam: usize,
        lParam: isize,
        time: u32,
        pt_x: i32,
        pt_y: i32,
    }

    // Helper: find the main visible window belonging to OAR-Win64-Shipping.exe via process name
    unsafe fn find_oar_window() -> isize {
        unsafe extern "system" fn enum_cb(hwnd: isize, lparam: isize) -> i32 {
            unsafe {
                const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
                const PROCESS_VM_READ: u32 = 0x0010;
                if IsWindowVisible(hwnd) == 0 {
                    return 1; // skip invisible windows
                }
                let mut pid: u32 = 0;
                GetWindowThreadProcessId(hwnd, &mut pid);
                if pid == 0 {
                    return 1;
                }
                let hproc =
                    OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ, 0, pid);
                if hproc == 0 {
                    return 1;
                }
                let mut buf = [0u16; 260];
                let len = GetModuleBaseNameW(hproc, 0, buf.as_mut_ptr(), 260);
                CloseHandle(hproc);
                if len == 0 {
                    return 1;
                }
                let name = String::from_utf16_lossy(&buf[..len as usize]);
                if name.eq_ignore_ascii_case("OAR-Win64-Shipping.exe") {
                    let out = lparam as *mut isize;
                    *out = hwnd;
                    return 0; // stop enumeration - found it
                }
                1
            }
        }

        unsafe {
            let mut result: isize = 0;
            EnumWindows(enum_cb, &mut result as *mut isize as isize);
            result
        }
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: isize,
        msg: u32,
        wparam: usize,
        lparam: isize,
    ) -> isize {
        unsafe {
            const WM_PAINT: u32 = 0x000F;
            const WM_ERASEBKGND: u32 = 0x0014;

            if msg == WM_ERASEBKGND {
                return 1;
            }

            if msg == WM_PAINT {
                let mut ps = std::mem::zeroed::<PAINTSTRUCT>();
                let hdc = BeginPaint(hwnd, &mut ps);

                let w = ps.rcPaint.right - ps.rcPaint.left;
                let h = ps.rcPaint.bottom - ps.rcPaint.top;
                if w <= 0 || h <= 0 {
                    EndPaint(hwnd, &ps);
                    return 0;
                }

                // Double-buffering: render to memory bitmap, then BitBlt to avoid flash between FillRect and DrawText
                let hdc_mem = CreateCompatibleDC(hdc);
                let hbm = CreateCompatibleBitmap(hdc, w, h);
                let old_bm = SelectObject(hdc_mem, hbm);

                // Fill with color key for WS_EX_LAYERED transparency
                const COLOR_KEY: u32 = 0x00010101;
                let clip = RECT {
                    left: 0,
                    top: 0,
                    right: w,
                    bottom: h,
                };
                let bg_brush = CreateSolidBrush(COLOR_KEY);
                FillRect(hdc_mem, &clip, bg_brush);
                DeleteObject(bg_brush);

                let snap = crate::timer::get_snapshot(60.0, true, true);
                let time_str = crate::timer::format_time(snap.display_elapsed());
                let wide_str: Vec<u16> = OsStr::new(&time_str).encode_wide().collect();

                let text_color = match snap.phase {
                    crate::timer::TimerPhase::Running => 0x0078F050, // BGR green
                    crate::timer::TimerPhase::Finished => match snap.target_met {
                        Some(true) => 0x0032FF32,
                        Some(false) => 0x004646FF,
                        None => 0x0050D7FF,
                    },
                    _ => 0x0050D7FF, // BGR gold
                };

                SetBkMode(hdc_mem, 1); // TRANSPARENT

                let font_name: Vec<u16> = OsStr::new("Consolas\0").encode_wide().collect();
                let font =
                    CreateFontW(32, 0, 0, 0, 700, 0, 0, 0, 1, 0, 0, 5, 0, font_name.as_ptr());
                let old_font = SelectObject(hdc_mem, font);

                const DT_CENTER: u32 = 0x0001;
                const DT_VCENTER: u32 = 0x0004;
                const DT_SINGLELINE: u32 = 0x0020;

                // +2px drop shadow for readability against bright game scenes
                SetTextColor(hdc_mem, 0x00000000);
                let mut shadow_rect = RECT {
                    left: 2,
                    top: 2,
                    right: w + 2,
                    bottom: h + 2,
                };
                DrawTextW(
                    hdc_mem,
                    wide_str.as_ptr(),
                    wide_str.len() as i32,
                    &mut shadow_rect,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                );

                SetTextColor(hdc_mem, text_color);
                let mut text_rect = clip;
                DrawTextW(
                    hdc_mem,
                    wide_str.as_ptr(),
                    wide_str.len() as i32,
                    &mut text_rect,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                );

                SelectObject(hdc_mem, old_font);
                DeleteObject(font);

                // Atomic blit without flicker
                const SRCCOPY: u32 = 0x00CC0020;
                BitBlt(
                    hdc,
                    ps.rcPaint.left,
                    ps.rcPaint.top,
                    w,
                    h,
                    hdc_mem,
                    0,
                    0,
                    SRCCOPY,
                );

                SelectObject(hdc_mem, old_bm);
                DeleteObject(hbm);
                DeleteDC(hdc_mem);

                EndPaint(hwnd, &ps);
                return 0;
            }

            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
    }

    unsafe {
        let class_name: Vec<u16> = OsStr::new("OARTimerOverlayClass\0").encode_wide().collect();
        let hinstance = GetModuleHandleW(null_mut());

        let wnd_class = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0x0002 | 0x0001, // CS_HREDRAW | CS_VREDRAW
            lpfnWndProc: wnd_proc,
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinstance,
            hIcon: 0,
            hCursor: 0,
            hbrBackground: 0,
            lpszMenuName: null_mut(),
            lpszClassName: class_name.as_ptr(),
            hIconSm: 0,
        };

        RegisterClassExW(&wnd_class);

        const WS_EX_TOPMOST: u32 = 0x00000008;
        const WS_EX_TRANSPARENT: u32 = 0x00000020;
        const WS_EX_LAYERED: u32 = 0x00080000;
        const WS_EX_NOACTIVATE: u32 = 0x08000000;
        const WS_EX_TOOLWINDOW: u32 = 0x00000080;
        const WS_POPUP: u32 = 0x80000000;

        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            class_name.as_ptr(),
            null_mut(),
            WS_POPUP,
            100,
            100,
            220,
            50,
            0,
            0,
            hinstance,
            null_mut(),
        );

        if hwnd == 0 {
            log::error!("Failed to create in-game overlay window");
            return;
        }

        const LWA_COLORKEY: u32 = 0x00000001;
        const COLOR_KEY: u32 = 0x00010101;
        SetLayeredWindowAttributes(hwnd, COLOR_KEY, 0, LWA_COLORKEY);

        log::info!("In-game overlay subsystem initialized successfully");

        const SW_HIDE: i32 = 0;
        const SW_SHOWNOACTIVATE: i32 = 4;
        const HWND_TOPMOST: isize = -1;
        const SWP_NOACTIVATE: u32 = 0x0010;
        const SWP_SHOWWINDOW: u32 = 0x0040;

        let mut oar_hwnd_cache: isize = 0;
        let mut find_ticker: u32 = 0; // re-search for OAR window every ~500ms
        let mut is_shown: bool = false; // track show/hide state to avoid redundant calls
        let mut last_x: i32 = i32::MIN; // track last position to avoid redundant SetWindowPos
        let mut last_y: i32 = i32::MIN;

        loop {
            // Process all pending Win32 messages (required for WM_PAINT to fire)
            let mut msg = std::mem::zeroed::<MSG>();
            const PM_REMOVE: u32 = 0x0001;
            while PeekMessageW(&mut msg, 0, 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            let enabled = OVERLAY_ENABLED.load(Ordering::Relaxed);

            // Re-search for OAR window every ~500ms (5 ticks at the 100 ms
            // disabled cadence, 31 ticks while the overlay is live).
            find_ticker = find_ticker.wrapping_add(1);
            let find_every = if enabled { 31 } else { 5 };
            if find_ticker == 0 || find_ticker >= find_every {
                if oar_hwnd_cache == 0 || IsWindowVisible(oar_hwnd_cache) == 0 {
                    oar_hwnd_cache = find_oar_window();
                }
                find_ticker = 0;
            }

            // Only show when: enabled AND OAR is the active foreground window
            let foreground = GetForegroundWindow();
            let oar_active = enabled
                && oar_hwnd_cache != 0
                && foreground == oar_hwnd_cache
                && IsWindowVisible(oar_hwnd_cache) != 0
                && IsIconic(oar_hwnd_cache) == 0;

            if !oar_active {
                // Hide - only call ShowWindow once on transition, not every frame
                if is_shown {
                    ShowWindow(hwnd, SW_HIDE);
                    is_shown = false;
                }
                // Disabled is fully idle; enabled-but-not-focused only needs a
                // quick wake-up so the overlay appears when OAR takes focus.
                std::thread::sleep(Duration::from_millis(if enabled { 50 } else { 100 }));
                continue;
            }

            // Compute overlay position relative to OAR window
            let mut oar_rect = std::mem::zeroed::<RECT>();
            GetWindowRect(oar_hwnd_cache, &mut oar_rect);

            let oar_width = oar_rect.right - oar_rect.left;
            let overlay_w = 230_i32;
            let overlay_h = 44_i32;

            let pos_mode = OVERLAY_POS.load(Ordering::Relaxed);
            let (target_x, target_y) = match pos_mode {
                0 => (
                    oar_rect.left + (oar_width - overlay_w) / 2,
                    oar_rect.top + 36,
                ),
                1 => (oar_rect.right - overlay_w - 30, oar_rect.top + 36),
                2 => (oar_rect.left + 30, oar_rect.top + 36),
                _ => (
                    oar_rect.left + (oar_width - overlay_w) / 2,
                    oar_rect.bottom - overlay_h - 40,
                ),
            };

            // Only reposition when coordinates actually change to avoid flicker from redundant SetWindowPos
            if target_x != last_x || target_y != last_y || !is_shown {
                const SWP_NOMOVE_NOSIZE: u32 = 0x0003; // SWP_NOMOVE | SWP_NOSIZE
                let flags = if target_x != last_x || target_y != last_y || !is_shown {
                    SWP_NOACTIVATE | SWP_SHOWWINDOW
                } else {
                    SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOMOVE_NOSIZE
                };
                SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    target_x,
                    target_y,
                    overlay_w,
                    overlay_h,
                    flags,
                );
                last_x = target_x;
                last_y = target_y;
            }

            if !is_shown {
                ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                is_shown = true;
            }

            InvalidateRect(hwnd, null_mut(), 0);

            std::thread::sleep(Duration::from_millis(16));
        }
    }
}
