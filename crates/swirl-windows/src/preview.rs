use crate::wgl::WglContext;
use std::ffi::c_void;
use std::mem::size_of;
use std::time::{Duration, Instant};
use swirl_core::config::CoreConfig;
use swirl_core::fps::{FpsController, PointerState};
use swirl_core::gl_renderer::RenderParams;
use swirl_core::power::PowerSource;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, ScreenToClient, PAINTSTRUCT};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::UI::WindowsAndMessaging::{
    AdjustWindowRectEx, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
    GetClientRect, GetCursorPos, GetWindowLongPtrW, LoadCursorW, MsgWaitForMultipleObjectsEx,
    PeekMessageW, RegisterClassExW, SetWindowLongPtrW, ShowWindow, TranslateMessage,
    UnregisterClassW, WindowFromPoint, CREATESTRUCTW, CS_OWNDC, CW_USEDEFAULT, GWLP_USERDATA,
    IDC_ARROW, MSG, MWMO_INPUTAVAILABLE, PM_REMOVE, QS_ALLINPUT, SW_SHOW, WINDOW_EX_STYLE,
    WM_CLOSE, WM_DESTROY, WM_ERASEBKGND, WM_NCCREATE, WM_PAINT, WM_QUIT, WM_SIZE, WNDCLASSEXW,
    WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_OVERLAPPEDWINDOW,
};

struct PreviewState {
    width: u32,
    height: u32,
    running: bool,
    resized: bool,
}

unsafe extern "system" fn preview_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_NCCREATE {
        let cs = unsafe { &*(lparam.0 as *const CREATESTRUCTW) };
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
        }
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }

    let state_ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut PreviewState;
    if state_ptr.is_null() {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    let state = unsafe { &mut *state_ptr };

    match msg {
        WM_SIZE => {
            let mut rect = RECT::default();
            if unsafe { GetClientRect(hwnd, &mut rect) }.is_ok() {
                state.width = (rect.right - rect.left).max(0) as u32;
                state.height = (rect.bottom - rect.top).max(0) as u32;
                state.resized = true;
            }
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            unsafe {
                let _ = BeginPaint(hwnd, &mut ps);
                let _ = EndPaint(hwnd, &ps);
            }
            LRESULT(0)
        }
        WM_CLOSE | WM_DESTROY => {
            state.running = false;
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn read_power_source() -> PowerSource {
    let mut status = SYSTEM_POWER_STATUS::default();
    if unsafe { GetSystemPowerStatus(&mut status) }.is_ok() && status.ACLineStatus == 0 {
        PowerSource::Battery
    } else {
        PowerSource::Ac
    }
}

pub fn run_preview(config: CoreConfig, width: u32, height: u32) -> Result<(), String> {
    let hmodule = unsafe { GetModuleHandleW(PCWSTR::null()) }
        .map_err(|e| format!("GetModuleHandleW failed: {e}"))?;
    let hinstance = HINSTANCE::from(hmodule);
    let class_name = w!("SwirlWallpaperPreviewClass");

    let wc = WNDCLASSEXW {
        cbSize: size_of::<WNDCLASSEXW>() as u32,
        style: CS_OWNDC,
        lpfnWndProc: Some(preview_wnd_proc),
        hInstance: hinstance,
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW) }.unwrap_or_default(),
        lpszClassName: class_name,
        ..Default::default()
    };
    if unsafe { RegisterClassExW(&wc) } == 0 {
        return Err("RegisterClassExW failed for preview window".to_string());
    }

    let style = WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN | WS_CLIPSIBLINGS;
    let mut win_rect = RECT {
        left: 0,
        top: 0,
        right: width as i32,
        bottom: height as i32,
    };
    let _ = unsafe { AdjustWindowRectEx(&mut win_rect, style, false, WINDOW_EX_STYLE(0)) };

    let mut state = PreviewState {
        width,
        height,
        running: true,
        resized: true,
    };

    let hwnd = match unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class_name,
            w!("Swirl Wallpaper Preview"),
            style,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            win_rect.right - win_rect.left,
            win_rect.bottom - win_rect.top,
            None,
            None,
            Some(hinstance),
            Some(&mut state as *mut PreviewState as *const c_void),
        )
    } {
        Ok(h) => h,
        Err(err) => {
            unsafe {
                let _ = UnregisterClassW(class_name, Some(hinstance));
            }
            return Err(format!("CreateWindowExW failed for preview window: {err}"));
        }
    };

    let wgl = match WglContext::new(hwnd) {
        Ok(ctx) => ctx,
        Err(err) => {
            unsafe {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                let _ = DestroyWindow(hwnd);
                let _ = UnregisterClassW(class_name, Some(hinstance));
            }
            return Err(err);
        }
    };

    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
    }

    let start = Instant::now();
    let mut last_tick = start;
    let mut next_frame = start;
    let mut last_power_poll: Option<Instant> = None;
    let mut power = PowerSource::Ac;
    let mut last_cursor: Option<(i32, i32)> = None;
    let mut fps_ctrl = FpsController::new(config.fps_mode);
    let mut pointer = PointerState::new();
    let mut msg = MSG::default();

    while state.running {
        let now = Instant::now();
        let now_sec = now.duration_since(start).as_secs_f64();
        if last_power_poll.is_none_or(|t| now.duration_since(t) >= Duration::from_secs(2)) {
            power = read_power_source();
            last_power_poll = Some(now);
        }

        let wait_ms = if state.resized || now >= next_frame {
            0
        } else {
            next_frame
                .saturating_duration_since(now)
                .as_millis()
                .min(250) as u32
        };

        if wait_ms > 0 {
            let _ = unsafe {
                MsgWaitForMultipleObjectsEx(None, wait_ms, QS_ALLINPUT, MWMO_INPUTAVAILABLE)
            };
        }

        while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
            if msg.message == WM_QUIT {
                state.running = false;
                break;
            }
            unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        if !state.running {
            break;
        }

        let mut pt = POINT::default();
        if unsafe { GetCursorPos(&mut pt) }.is_ok() {
            let cur = (pt.x, pt.y);
            if last_cursor != Some(cur) {
                last_cursor = Some(cur);
                let over_preview = unsafe { WindowFromPoint(pt) } == hwnd;
                if over_preview && state.width > 0 && state.height > 0 {
                    let mut client_pt = pt;
                    if unsafe { ScreenToClient(hwnd, &mut client_pt) }.as_bool() {
                        let u = (client_pt.x as f64 / state.width as f64).clamp(0.0, 1.0);
                        let v = (client_pt.y as f64 / state.height as f64).clamp(0.0, 1.0);
                        fps_ctrl.on_pointer_motion(now_sec);
                        pointer.set_pointer(u, v);
                    }
                }
            }
        }

        let frame_now = Instant::now();
        if state.resized || frame_now >= next_frame {
            let dt = frame_now.duration_since(last_tick).as_secs_f64();
            last_tick = frame_now;
            pointer.step_with_speed(dt, f64::from(config.speed));

            let (px, py) = pointer.position();
            let alpha = pointer.effective_orb_alpha(config.orb_enabled);
            let params = RenderParams::from_config(
                &config,
                state.width,
                state.height,
                pointer.elapsed() as f32,
                Some((px, py, alpha)),
            );
            wgl.renderer().render(&params);
            let _ = wgl.swap_buffers();
            state.resized = false;

            let interval = fps_ctrl
                .frame_interval(frame_now.duration_since(start).as_secs_f64(), power)
                .unwrap_or(Duration::from_millis(66));
            next_frame = frame_now + interval;
        }
    }

    drop(wgl);
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        let _ = DestroyWindow(hwnd);
        let _ = UnregisterClassW(class_name, Some(hinstance));
    }
    Ok(())
}
