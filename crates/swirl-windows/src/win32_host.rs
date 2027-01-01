use crate::cli::resolve_default_config_path;
use crate::ipc::{acquire_daemon_mutex, IpcWindow, WM_SWIRL_RELOAD};
use crate::monitors::{query_monitors, VirtualDesktopLayout};
use crate::occlusion::{is_cursor_over_desktop, probe_occlusion, should_pause};
use crate::startup;
use crate::tray::{TrayAction, TrayIcon, WM_TRAY_ICON};
use crate::wgl::{MonitorBlitTarget, WglContext};
use crate::workerw::spawn_and_resolve_wallpaper_parent;
use glow::HasContext;
use std::ffi::c_void;
use std::mem::size_of;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};
use swirl_core::config::CoreConfig;
use swirl_core::fps::{FpsController, PointerState};
use swirl_core::gl_renderer::RenderParams;
use swirl_core::power::PowerSource;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, RedrawWindow, PAINTSTRUCT, RDW_ALLCHILDREN, RDW_ERASE, RDW_INVALIDATE,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::RemoteDesktop::{
    WTSRegisterSessionNotification, WTSUnRegisterSessionNotification, NOTIFY_FOR_THIS_SESSION,
};
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, FindWindowW, GetCursorPos,
    GetWindowLongPtrW, GetWindowRect, MsgWaitForMultipleObjectsEx, PeekMessageW,
    RegisterClassExW, RegisterWindowMessageW, SetWindowLongPtrW, SetWindowPos,
    SystemParametersInfoW, TranslateMessage, UnregisterClassW, CREATESTRUCTW, CS_OWNDC,
    GWLP_USERDATA, HWND_BOTTOM, MSG, MWMO_INPUTAVAILABLE, PM_REMOVE, QS_ALLINPUT, SPIF_SENDCHANGE,
    SPI_GETDESKWALLPAPER, SPI_SETDESKWALLPAPER, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_SHOWWINDOW,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, WM_CLOSE, WM_DESTROY, WM_DISPLAYCHANGE, WM_ERASEBKGND,
    WM_LBUTTONDBLCLK, WM_NCCREATE, WM_PAINT, WM_QUIT, WM_RBUTTONUP, WM_WTSSESSION_CHANGE,
    WNDCLASSEXW, WS_CHILD, WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_DISABLED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_POPUP, WS_VISIBLE, WTS_SESSION_LOCK, WTS_SESSION_UNLOCK,
};

const OCCLUDED_POLL_MS: u32 = 250;
const POWER_POLL_INTERVAL: Duration = Duration::from_secs(2);
const CONTROL_WINDOW_CLASS: PCWSTR = w!("SwirlWallpaperControlClass");
const HOST_WINDOW_CLASS: PCWSTR = w!("SwirlWallpaperHostClass");

struct HostEvents {
    taskbar_created_msg: u32,
    running: bool,
    session_locked: bool,
    taskbar_created: bool,
    host_destroyed: bool,
    display_changed: bool,
    reload_requested: bool,
    show_tray_menu: bool,
    open_settings: bool,
}

/// Top-level hidden control window: receives `TaskbarCreated` (which Explorer only broadcasts
/// to top-level windows), `WM_DISPLAYCHANGE`, `WM_WTSSESSION_CHANGE`, tray callbacks, and IPC
/// reload notifications without being destroyed when Explorer restarts.
unsafe extern "system" fn control_wnd_proc(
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

    let state_ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut HostEvents;
    if state_ptr.is_null() {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    let events = unsafe { &mut *state_ptr };

    if events.taskbar_created_msg != 0 && msg == events.taskbar_created_msg {
        events.taskbar_created = true;
        return LRESULT(0);
    }

    match msg {
        WM_DISPLAYCHANGE => {
            events.display_changed = true;
            LRESULT(0)
        }
        WM_WTSSESSION_CHANGE => {
            match wparam.0 as u32 {
                WTS_SESSION_LOCK => events.session_locked = true,
                WTS_SESSION_UNLOCK => events.session_locked = false,
                _ => {}
            }
            LRESULT(0)
        }
        WM_SWIRL_RELOAD => {
            events.reload_requested = true;
            LRESULT(0)
        }
        WM_TRAY_ICON => {
            match lparam.0 as u32 {
                WM_RBUTTONUP => events.show_tray_menu = true,
                WM_LBUTTONDBLCLK => events.open_settings = true,
                _ => {}
            }
            LRESULT(0)
        }
        WM_CLOSE | WM_DESTROY => {
            events.running = false;
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// Child WGL surface parented to `WorkerW`/`Progman`. Destruction during an Explorer restart
/// flags `host_destroyed` so the daemon rebuilds the surface when `TaskbarCreated` arrives.
unsafe extern "system" fn host_wnd_proc(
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

    let state_ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut HostEvents;
    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            unsafe {
                let _ = BeginPaint(hwnd, &mut ps);
                let _ = EndPaint(hwnd, &ps);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            if !state_ptr.is_null() {
                unsafe {
                    (*state_ptr).host_destroyed = true;
                }
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn spawn_settings_process(config_path: Option<&Path>) {
    let Ok(exe) = std::env::current_exe() else {
        eprintln!("swirl-wallpaper: warning: failed to resolve current executable");
        return;
    };
    let mut cmd = Command::new(exe);
    cmd.arg("settings");
    if let Some(path) = config_path {
        cmd.arg("--config").arg(path);
    }
    match cmd.spawn() {
        Ok(mut child) => {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        }
        Err(err) => {
            eprintln!("swirl-wallpaper: warning: failed to launch settings window: {err}");
        }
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

fn position_host_in_parent(hwnd: HWND, parent: HWND, layout: &VirtualDesktopLayout) {
    let mut parent_rect = RECT::default();
    let (x, y) = if unsafe { GetWindowRect(parent, &mut parent_rect) }.is_ok() {
        (layout.origin_x - parent_rect.left, layout.origin_y - parent_rect.top)
    } else {
        (0, 0)
    };
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_BOTTOM),
            x,
            y,
            layout.width as i32,
            layout.height as i32,
            SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_FRAMECHANGED,
        );
    }
}

fn save_config(config_path: Option<&Path>, config: &CoreConfig) {
    let target = config_path
        .map(Path::to_path_buf)
        .or_else(resolve_default_config_path);
    let Some(path) = target else {
        eprintln!("swirl-wallpaper: warning: cannot save config (APPDATA is unset)");
        return;
    };
    if let Err(err) = config.save_atomic(&path) {
        eprintln!(
            "swirl-wallpaper: warning: failed to save config `{}`: {err}",
            path.display()
        );
    }
}

struct WallpaperSurface {
    parent_hwnd: HWND,
    host_hwnd: HWND,
    wgl: WglContext,
    blit_target: MonitorBlitTarget,
}

impl WallpaperSurface {
    fn create(
        hinstance: HINSTANCE,
        events: &mut HostEvents,
        layout: &VirtualDesktopLayout,
    ) -> Result<Self, String> {
        let parent_raw = spawn_and_resolve_wallpaper_parent()
            .ok_or_else(|| "failed to locate Progman/WorkerW desktop parent window".to_string())?;
        let parent_hwnd = HWND(parent_raw as *mut c_void);

        let host_hwnd = unsafe {
            CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                HOST_WINDOW_CLASS,
                w!("SwirlWallpaperHost"),
                WS_CHILD | WS_VISIBLE | WS_DISABLED | WS_CLIPSIBLINGS | WS_CLIPCHILDREN,
                0,
                0,
                layout.width.max(1) as i32,
                layout.height.max(1) as i32,
                Some(parent_hwnd),
                None,
                Some(hinstance),
                Some(events as *mut HostEvents as *const c_void),
            )
        }
        .map_err(|err| format!("CreateWindowExW failed for wallpaper host window: {err}"))?;

        position_host_in_parent(host_hwnd, parent_hwnd, layout);

        let wgl = match WglContext::new(host_hwnd) {
            Ok(ctx) => ctx,
            Err(err) => {
                unsafe {
                    SetWindowLongPtrW(host_hwnd, GWLP_USERDATA, 0);
                    let _ = DestroyWindow(host_hwnd);
                }
                return Err(err);
            }
        };

        Ok(Self {
            parent_hwnd,
            host_hwnd,
            wgl,
            blit_target: MonitorBlitTarget::new(),
        })
    }

    fn reposition(&self, layout: &VirtualDesktopLayout) {
        position_host_in_parent(self.host_hwnd, self.parent_hwnd, layout);
    }

    fn render(
        &mut self,
        layout: &VirtualDesktopLayout,
        config: &CoreConfig,
        monitor_states: &mut [PointerState],
        dt: f64,
    ) {
        let single_direct = layout.monitors.len() == 1;
        if !single_direct {
            let gl = self.wgl.gl();
            unsafe {
                gl.bind_framebuffer(glow::FRAMEBUFFER, None);
                gl.disable(glow::SCISSOR_TEST);
                gl.clear_color(0.0, 0.0, 0.0, 1.0);
                gl.clear(glow::COLOR_BUFFER_BIT);
            }
        }

        for (idx, st) in monitor_states.iter_mut().enumerate() {
            st.step_with_speed(dt, f64::from(config.speed));
            let vp = layout.gl_viewport_for(idx);
            let (px, py) = st.position();
            let alpha = st.effective_orb_alpha(config.orb_enabled);
            let params = RenderParams::from_config(
                config,
                vp.width,
                vp.height,
                st.elapsed() as f32,
                Some((px, py, alpha)),
            );
            if let Err(err) = self
                .blit_target
                .render_to_viewport(self.wgl.renderer(), vp, &params, single_direct)
            {
                eprintln!("swirl-wallpaper: warning: monitor {idx} render failed: {err}");
            }
        }
        if let Err(err) = self.wgl.swap_buffers() {
            eprintln!("swirl-wallpaper: warning: {err}");
        }
    }

    fn teardown(mut self, destroy_hwnd: bool) {
        self.blit_target.destroy(self.wgl.gl());
        drop(self.wgl);
        unsafe {
            SetWindowLongPtrW(self.host_hwnd, GWLP_USERDATA, 0);
            if destroy_hwnd {
                let _ = DestroyWindow(self.host_hwnd);
            }
        }
    }
}

fn capture_current_wallpaper_path() -> Vec<u16> {
    let mut buf = vec![0u16; 1024];
    let res = unsafe {
        SystemParametersInfoW(
            SPI_GETDESKWALLPAPER,
            buf.len() as u32,
            Some(buf.as_mut_ptr().cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    if res.is_err() {
        return Vec::new();
    }
    if let Some(nul_pos) = buf.iter().position(|&c| c == 0) {
        buf.truncate(nul_pos + 1);
    } else {
        buf.push(0);
    }
    if buf[0] == 0 {
        Vec::new()
    } else {
        buf
    }
}

fn restore_wallpaper_on_exit(saved_wallpaper: &[u16]) {
    if !saved_wallpaper.is_empty()
        && saved_wallpaper[0] != 0
        && saved_wallpaper.last() == Some(&0)
    {
        unsafe {
            let _ = SystemParametersInfoW(
                SPI_SETDESKWALLPAPER,
                0,
                Some(saved_wallpaper.as_ptr().cast_mut().cast()),
                SPIF_SENDCHANGE,
            );
        }
        return;
    }

    // Solid-color desktop (or unavailable path): avoid passing NULL to
    // SPI_SETDESKWALLPAPER, which clears the session wallpaper on Windows 10/11.
    if let Ok(progman) = unsafe { FindWindowW(w!("Progman"), PCWSTR::null()) } {
        unsafe {
            let _ = RedrawWindow(
                Some(progman),
                None,
                None,
                RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN,
            );
        }
    }
}

pub fn run_wallpaper(
    config_path: Option<PathBuf>,
    initial_config: CoreConfig,
    no_tray: bool,
) -> Result<(), String> {
    let _daemon_mutex = match acquire_daemon_mutex()? {
        Some(guard) => guard,
        None => {
            spawn_settings_process(config_path.as_deref());
            return Ok(());
        }
    };

    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }

    let hmodule = unsafe { GetModuleHandleW(PCWSTR::null()) }
        .map_err(|e| format!("GetModuleHandleW failed: {e}"))?;
    let hinstance = HINSTANCE::from(hmodule);

    let control_wc = WNDCLASSEXW {
        cbSize: size_of::<WNDCLASSEXW>() as u32,
        lpfnWndProc: Some(control_wnd_proc),
        hInstance: hinstance,
        lpszClassName: CONTROL_WINDOW_CLASS,
        ..Default::default()
    };
    if unsafe { RegisterClassExW(&control_wc) } == 0 {
        return Err("RegisterClassExW failed for control window".to_string());
    }

    let host_wc = WNDCLASSEXW {
        cbSize: size_of::<WNDCLASSEXW>() as u32,
        style: CS_OWNDC,
        lpfnWndProc: Some(host_wnd_proc),
        hInstance: hinstance,
        lpszClassName: HOST_WINDOW_CLASS,
        ..Default::default()
    };
    if unsafe { RegisterClassExW(&host_wc) } == 0 {
        unsafe {
            let _ = UnregisterClassW(CONTROL_WINDOW_CLASS, Some(hinstance));
        }
        return Err("RegisterClassExW failed for wallpaper host window".to_string());
    }

    let taskbar_created_msg = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
    let mut events = HostEvents {
        taskbar_created_msg,
        running: true,
        session_locked: false,
        taskbar_created: false,
        host_destroyed: false,
        display_changed: false,
        reload_requested: false,
        show_tray_menu: false,
        open_settings: false,
    };

    let control_hwnd = match unsafe {
        CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            CONTROL_WINDOW_CLASS,
            w!("SwirlWallpaperControl"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(hinstance),
            Some(&mut events as *mut HostEvents as *const c_void),
        )
    } {
        Ok(h) => h,
        Err(err) => {
            unsafe {
                let _ = UnregisterClassW(HOST_WINDOW_CLASS, Some(hinstance));
                let _ = UnregisterClassW(CONTROL_WINDOW_CLASS, Some(hinstance));
            }
            return Err(format!("CreateWindowExW failed for control window: {err}"));
        }
    };

    let _ = unsafe { WTSRegisterSessionNotification(control_hwnd, NOTIFY_FOR_THIS_SESSION) };

    let ipc_window = match IpcWindow::create(control_hwnd) {
        Ok(w) => Some(w),
        Err(err) => {
            eprintln!("swirl-wallpaper: warning: live-reload IPC unavailable: {err}");
            None
        }
    };

    let tray_icon = if no_tray {
        None
    } else {
        match TrayIcon::new(control_hwnd) {
            Ok(t) => Some(t),
            Err(err) => {
                eprintln!("swirl-wallpaper: warning: system tray icon unavailable: {err}");
                None
            }
        }
    };

    let saved_wallpaper = capture_current_wallpaper_path();
    let mut layout = query_monitors();
    let mut surface = match WallpaperSurface::create(hinstance, &mut events, &layout) {
        Ok(s) => Some(s),
        Err(err) => {
            drop(tray_icon);
            drop(ipc_window);
            unsafe {
                let _ = WTSUnRegisterSessionNotification(control_hwnd);
                SetWindowLongPtrW(control_hwnd, GWLP_USERDATA, 0);
                let _ = DestroyWindow(control_hwnd);
                let _ = UnregisterClassW(HOST_WINDOW_CLASS, Some(hinstance));
                let _ = UnregisterClassW(CONTROL_WINDOW_CLASS, Some(hinstance));
            }
            return Err(err);
        }
    };

    let mut config = initial_config;
    let mut fps_ctrl = FpsController::new(config.fps_mode);
    let mut monitor_states: Vec<PointerState> = layout
        .monitors
        .iter()
        .map(|_| PointerState::new())
        .collect();

    let start = Instant::now();
    let mut last_tick = start;
    let mut next_frame = start;
    let mut last_power_poll: Option<Instant> = None;
    let mut power = PowerSource::Ac;
    let mut last_cursor: Option<(i32, i32)> = None;
    let mut force_redraw = true;
    let mut msg = MSG::default();

    while events.running {
        let now = Instant::now();
        let now_sec = now.duration_since(start).as_secs_f64();

        if last_power_poll.is_none_or(|t| now.duration_since(t) >= POWER_POLL_INTERVAL) {
            power = read_power_source();
            last_power_poll = Some(now);
        }

        let snap = probe_occlusion(&layout, events.session_locked);
        let paused = should_pause(&snap);
        fps_ctrl.set_occluded(paused);

        let wait_ms = if surface.is_none() || paused {
            OCCLUDED_POLL_MS
        } else if force_redraw || now >= next_frame {
            0
        } else {
            next_frame
                .saturating_duration_since(now)
                .as_millis()
                .min(OCCLUDED_POLL_MS as u128) as u32
        };

        if wait_ms > 0 {
            let _ = unsafe {
                MsgWaitForMultipleObjectsEx(None, wait_ms, QS_ALLINPUT, MWMO_INPUTAVAILABLE)
            };
        }

        while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
            if msg.message == WM_QUIT {
                events.running = false;
                break;
            }
            unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        if !events.running {
            break;
        }

        if events.host_destroyed {
            events.host_destroyed = false;
            if let Some(old) = surface.take() {
                old.teardown(false);
            }
        }

        if events.taskbar_created {
            events.taskbar_created = false;
            if let Some(old) = surface.take() {
                old.teardown(true);
            }
            events.host_destroyed = false;
            layout = query_monitors();
            monitor_states.resize_with(layout.monitors.len(), PointerState::new);
            if let Some(ref tray) = tray_icon {
                tray.re_add();
            }
            match WallpaperSurface::create(hinstance, &mut events, &layout) {
                Ok(new_surface) => {
                    surface = Some(new_surface);
                    force_redraw = true;
                }
                Err(err) => {
                    eprintln!("swirl-wallpaper: warning: failed to reattach after Explorer restart: {err}");
                }
            }
        } else if surface.is_none() {
            // Explorer may still be restarting; retry gently on each poll tick.
            layout = query_monitors();
            monitor_states.resize_with(layout.monitors.len(), PointerState::new);
            if let Ok(new_surface) = WallpaperSurface::create(hinstance, &mut events, &layout) {
                events.host_destroyed = false;
                surface = Some(new_surface);
                force_redraw = true;
            }
        }

        if events.display_changed {
            events.display_changed = false;
            layout = query_monitors();
            if let Some(ref surf) = surface {
                surf.reposition(&layout);
            }
            monitor_states.resize_with(layout.monitors.len(), PointerState::new);
            for st in &mut monitor_states {
                st.reset_pointer();
            }
            force_redraw = true;
        }

        if events.reload_requested {
            events.reload_requested = false;
            if let Some(ref path) = config_path {
                let (next_cfg, warn) = CoreConfig::reload_or_keep(&config, path);
                if let Some(msg) = warn {
                    eprintln!("swirl-wallpaper: warning: {msg}");
                }
                config = next_cfg;
                fps_ctrl.set_mode(config.fps_mode);
                force_redraw = true;
            }
        }

        if events.open_settings {
            events.open_settings = false;
            spawn_settings_process(config_path.as_deref());
        }

        if events.show_tray_menu {
            events.show_tray_menu = false;
            if let Some(ref tray) = tray_icon {
                match tray.show_menu(&config) {
                    Ok(Some(TrayAction::OpenSettings)) => {
                        spawn_settings_process(config_path.as_deref());
                    }
                    Ok(Some(TrayAction::SetPreset(preset))) => {
                        config.palette_preset = preset;
                        save_config(config_path.as_deref(), &config);
                        force_redraw = true;
                    }
                    Ok(Some(TrayAction::SetShape(shape))) => {
                        config.shape = shape;
                        save_config(config_path.as_deref(), &config);
                        force_redraw = true;
                    }
                    Ok(Some(TrayAction::SetBrand(brand))) => {
                        config.logo_brand = brand;
                        save_config(config_path.as_deref(), &config);
                        force_redraw = true;
                    }
                    Ok(Some(TrayAction::SetLanguage(lang))) => {
                        config.logo_language = lang;
                        save_config(config_path.as_deref(), &config);
                        force_redraw = true;
                    }
                    Ok(Some(TrayAction::SetFps(fps))) => {
                        config.fps_mode = fps;
                        fps_ctrl.set_mode(fps);
                        save_config(config_path.as_deref(), &config);
                        force_redraw = true;
                    }
                    Ok(Some(TrayAction::ToggleStartup)) => {
                        let next_state = !startup::is_enabled();
                        if let Err(err) = startup::set_enabled(next_state) {
                            eprintln!("swirl-wallpaper: warning: failed to update startup registry: {err}");
                        }
                    }
                    Ok(Some(TrayAction::Quit)) => {
                        events.running = false;
                        break;
                    }
                    Ok(None) => {}
                    Err(err) => {
                        eprintln!("swirl-wallpaper: warning: tray menu error: {err}");
                    }
                }
            }
        }

        if paused {
            continue;
        }

        let mut pt = POINT::default();
        if unsafe { GetCursorPos(&mut pt) }.is_ok() {
            let cur = (pt.x, pt.y);
            if last_cursor != Some(cur) {
                last_cursor = Some(cur);
                if is_cursor_over_desktop(pt) {
                    if let Some((hit_idx, u, v)) = layout.cursor_to_monitor_uv(pt.x, pt.y) {
                        fps_ctrl.on_pointer_motion(now_sec);
                        for (idx, st) in monitor_states.iter_mut().enumerate() {
                            if idx == hit_idx {
                                st.set_pointer(f64::from(u), f64::from(v));
                            } else {
                                st.clear_pointer();
                            }
                        }
                    }
                }
            }
        }

        let frame_now = Instant::now();
        if let Some(ref mut surf) = surface {
            if force_redraw || frame_now >= next_frame {
                let dt = frame_now.duration_since(last_tick).as_secs_f64();
                last_tick = frame_now;

                surf.render(&layout, &config, &mut monitor_states, dt);
                force_redraw = false;

                let frame_sec = frame_now.duration_since(start).as_secs_f64();
                let interval = fps_ctrl
                    .frame_interval(frame_sec, power)
                    .unwrap_or(Duration::from_millis(OCCLUDED_POLL_MS as u64));
                next_frame = frame_now + interval;
            }
        }
    }

    drop(tray_icon);
    drop(ipc_window);
    unsafe {
        let _ = WTSUnRegisterSessionNotification(control_hwnd);
    }
    if let Some(surf) = surface {
        surf.teardown(true);
    }
    unsafe {
        SetWindowLongPtrW(control_hwnd, GWLP_USERDATA, 0);
        let _ = DestroyWindow(control_hwnd);
        let _ = UnregisterClassW(HOST_WINDOW_CLASS, Some(hinstance));
        let _ = UnregisterClassW(CONTROL_WINDOW_CLASS, Some(hinstance));
    }
    restore_wallpaper_on_exit(&saved_wallpaper);
    Ok(())
}
