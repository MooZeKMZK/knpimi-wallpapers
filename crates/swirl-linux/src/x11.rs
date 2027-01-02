use crate::config::LinuxConfig;
use crate::pid::DaemonLock;
use crate::power::{read_power_source, PowerSource};
use crate::signals::SignalWatcher;
use crate::tray::TrayHandle;
use swirl_core::fps::{FpsController, PointerState};
use swirl_core::gl_renderer::{GlRenderer, RenderParams};
use khronos_egl as egl;
use std::ffi::CString;
use std::mem::MaybeUninit;
use std::path::PathBuf;
use std::ptr;
use std::time::{Duration, Instant};
use x11_dl::xlib::{self, Xlib};

const EGL_PLATFORM_X11_KHR: egl::Enum = 0x31D5;
const POWER_POLL_INTERVAL: Duration = Duration::from_secs(2);

type EglInstance = egl::DynamicInstance<egl::EGL1_5>;

pub(crate) struct X11EglWindow {
    pub(crate) xlib: Xlib,
    pub(crate) dpy: *mut xlib::Display,
    pub(crate) window: xlib::Window,
    pub(crate) colormap: xlib::Colormap,
    pub(crate) egl: EglInstance,
    pub(crate) egl_display: egl::Display,
    pub(crate) egl_context: egl::Context,
    pub(crate) egl_surface: egl::Surface,
    pub(crate) renderer: Option<GlRenderer>,
    pub(crate) width: u32,
    pub(crate) height: u32,
}

impl X11EglWindow {
    pub(crate) fn create(
        width: u32,
        height: u32,
        desktop_background: bool,
        title: &str,
    ) -> Result<Self, String> {
        let xlib = Xlib::open().map_err(|e| format!("failed to load libX11: {e}"))?;
        let dpy = unsafe { (xlib.XOpenDisplay)(ptr::null()) };
        if dpy.is_null() {
            return Err("XOpenDisplay failed (is DISPLAY set?)".to_string());
        }

        let screen = unsafe { (xlib.XDefaultScreen)(dpy) };
        let root = unsafe { (xlib.XRootWindow)(dpy, screen) };

        let (win_w, win_h) = if desktop_background {
            let mut attrs = MaybeUninit::<xlib::XWindowAttributes>::uninit();
            let ok = unsafe { (xlib.XGetWindowAttributes)(dpy, root, attrs.as_mut_ptr()) };
            if ok == 0 {
                unsafe { (xlib.XCloseDisplay)(dpy) };
                return Err("XGetWindowAttributes on root window failed".to_string());
            }
            let attrs = unsafe { attrs.assume_init() };
            (attrs.width.max(1) as u32, attrs.height.max(1) as u32)
        } else {
            (width.max(1), height.max(1))
        };

        let egl = unsafe {
            EglInstance::load_required()
                .or_else(|_| EglInstance::load_required_from_filename("libEGL.so.1"))
                .map_err(|e| {
                    (xlib.XCloseDisplay)(dpy);
                    format!("failed to load libEGL: {e}")
                })?
        };

        let egl_display = unsafe {
            egl.get_platform_display(EGL_PLATFORM_X11_KHR, dpy.cast(), &[egl::ATTRIB_NONE])
                .ok()
                .or_else(|| egl.get_display(dpy.cast()))
        };
        let Some(egl_display) = egl_display else {
            unsafe { (xlib.XCloseDisplay)(dpy) };
            return Err("failed to acquire X11 EGL display".to_string());
        };

        if let Err(e) = egl.initialize(egl_display) {
            unsafe { (xlib.XCloseDisplay)(dpy) };
            return Err(format!("eglInitialize(X11) failed: {e}"));
        }
        if let Err(e) = egl.bind_api(egl::OPENGL_ES_API) {
            let _ = egl.terminate(egl_display);
            unsafe { (xlib.XCloseDisplay)(dpy) };
            return Err(format!("eglBindAPI(OPENGL_ES_API) failed: {e}"));
        }

        let cfg_attribs = [
            egl::SURFACE_TYPE,
            egl::WINDOW_BIT,
            egl::RENDERABLE_TYPE,
            egl::OPENGL_ES3_BIT,
            egl::RED_SIZE,
            8,
            egl::GREEN_SIZE,
            8,
            egl::BLUE_SIZE,
            8,
            egl::NONE,
        ];
        let Some(egl_cfg) = egl
            .choose_first_config(egl_display, &cfg_attribs)
            .ok()
            .flatten()
        else {
            let _ = egl.terminate(egl_display);
            unsafe { (xlib.XCloseDisplay)(dpy) };
            return Err("no GLES 3.0 window EGLConfig available for X11".to_string());
        };

        let visual_id = egl
            .get_config_attrib(egl_display, egl_cfg, egl::NATIVE_VISUAL_ID)
            .map_err(|e| {
                let _ = egl.terminate(egl_display);
                unsafe { (xlib.XCloseDisplay)(dpy) };
                format!("eglGetConfigAttrib(NATIVE_VISUAL_ID) failed: {e}")
            })?;

        let mut vi_template: xlib::XVisualInfo = unsafe { std::mem::zeroed() };
        vi_template.visualid = visual_id as xlib::VisualID;
        let mut n_items = 0;
        let vi_ptr = unsafe {
            (xlib.XGetVisualInfo)(dpy, xlib::VisualIDMask, &mut vi_template, &mut n_items)
        };
        if vi_ptr.is_null() || n_items == 0 {
            let _ = egl.terminate(egl_display);
            unsafe { (xlib.XCloseDisplay)(dpy) };
            return Err("XGetVisualInfo returned no matching X11 visual for EGL".to_string());
        }
        let vi = unsafe { *vi_ptr };
        unsafe { (xlib.XFree)(vi_ptr.cast()) };

        let colormap = unsafe { (xlib.XCreateColormap)(dpy, root, vi.visual, xlib::AllocNone) };
        let event_mask = if desktop_background {
            xlib::VisibilityChangeMask
                | xlib::StructureNotifyMask
                | xlib::ExposureMask
                | xlib::PointerMotionMask
                | xlib::EnterWindowMask
                | xlib::LeaveWindowMask
        } else {
            xlib::VisibilityChangeMask
                | xlib::StructureNotifyMask
                | xlib::ExposureMask
                | xlib::PointerMotionMask
                | xlib::EnterWindowMask
                | xlib::LeaveWindowMask
                | xlib::KeyPressMask
        };

        let mut swa: xlib::XSetWindowAttributes = unsafe { std::mem::zeroed() };
        swa.colormap = colormap;
        swa.event_mask = event_mask;
        swa.border_pixel = 0;

        let window = unsafe {
            (xlib.XCreateWindow)(
                dpy,
                root,
                0,
                0,
                win_w,
                win_h,
                0,
                vi.depth,
                xlib::InputOutput as u32,
                vi.visual,
                xlib::CWColormap | xlib::CWEventMask | xlib::CWBorderPixel,
                &mut swa,
            )
        };

        if let Ok(c_title) = CString::new(title) {
            unsafe { (xlib.XStoreName)(dpy, window, c_title.as_ptr()) };
        }

        if desktop_background {
            unsafe {
                // Tag window as an EWMH desktop background so WMs keep it behind all windows.
                let intern = |name: &str| -> xlib::Atom {
                    let c = CString::new(name).unwrap_or_default();
                    (xlib.XInternAtom)(dpy, c.as_ptr(), xlib::False)
                };
                let wm_type = intern("_NET_WM_WINDOW_TYPE");
                let wm_type_desktop = intern("_NET_WM_WINDOW_TYPE_DESKTOP");
                (xlib.XChangeProperty)(
                    dpy,
                    window,
                    wm_type,
                    xlib::XA_ATOM,
                    32,
                    xlib::PropModeReplace,
                    (&raw const wm_type_desktop).cast(),
                    1,
                );

                let wm_state = intern("_NET_WM_STATE");
                let states = [
                    intern("_NET_WM_STATE_BELOW"),
                    intern("_NET_WM_STATE_STICKY"),
                    intern("_NET_WM_STATE_SKIP_TASKBAR"),
                    intern("_NET_WM_STATE_SKIP_PAGER"),
                ];
                (xlib.XChangeProperty)(
                    dpy,
                    window,
                    wm_state,
                    xlib::XA_ATOM,
                    32,
                    xlib::PropModeReplace,
                    states.as_ptr().cast(),
                    states.len() as i32,
                );

                // Subscribe to root ConfigureNotify so RandR desktop resolution changes resize us.
                (xlib.XSelectInput)(dpy, root, xlib::StructureNotifyMask);
                (xlib.XMapWindow)(dpy, window);
                (xlib.XLowerWindow)(dpy, window);
            }
        } else {
            unsafe { (xlib.XMapWindow)(dpy, window) };
        }
        unsafe { (xlib.XFlush)(dpy) };

        let ctx_attribs = [
            egl::CONTEXT_MAJOR_VERSION,
            3,
            egl::CONTEXT_MINOR_VERSION,
            0,
            egl::NONE,
        ];
        let egl_context = match egl.create_context(egl_display, egl_cfg, None, &ctx_attribs) {
            Ok(c) => c,
            Err(e) => {
                let _ = egl.terminate(egl_display);
                unsafe {
                    (xlib.XDestroyWindow)(dpy, window);
                    (xlib.XFreeColormap)(dpy, colormap);
                    (xlib.XCloseDisplay)(dpy);
                }
                return Err(format!("eglCreateContext(X11) failed: {e}"));
            }
        };

        let egl_surface = match unsafe {
            egl.create_window_surface(
                egl_display,
                egl_cfg,
                window as egl::NativeWindowType,
                None,
            )
        } {
            Ok(s) => s,
            Err(e) => {
                let _ = egl.destroy_context(egl_display, egl_context);
                let _ = egl.terminate(egl_display);
                unsafe {
                    (xlib.XDestroyWindow)(dpy, window);
                    (xlib.XFreeColormap)(dpy, colormap);
                    (xlib.XCloseDisplay)(dpy);
                }
                return Err(format!("eglCreateWindowSurface(X11) failed: {e}"));
            }
        };

        if let Err(e) = egl.make_current(
            egl_display,
            Some(egl_surface),
            Some(egl_surface),
            Some(egl_context),
        ) {
            let _ = egl.destroy_surface(egl_display, egl_surface);
            let _ = egl.destroy_context(egl_display, egl_context);
            let _ = egl.terminate(egl_display);
            unsafe {
                (xlib.XDestroyWindow)(dpy, window);
                (xlib.XFreeColormap)(dpy, colormap);
                (xlib.XCloseDisplay)(dpy);
            }
            return Err(format!("eglMakeCurrent(X11) failed: {e}"));
        }
        let _ = egl.swap_interval(egl_display, 0);

        let gl = unsafe {
            glow::Context::from_loader_function(|name| {
                egl.get_proc_address(name)
                    .map_or(ptr::null(), |p| p as *const _)
            })
        };
        let renderer = match GlRenderer::new(gl) {
            Ok(r) => r,
            Err(e) => {
                let _ = egl.make_current(egl_display, None, None, None);
                let _ = egl.destroy_surface(egl_display, egl_surface);
                let _ = egl.destroy_context(egl_display, egl_context);
                let _ = egl.terminate(egl_display);
                unsafe {
                    (xlib.XDestroyWindow)(dpy, window);
                    (xlib.XFreeColormap)(dpy, colormap);
                    (xlib.XCloseDisplay)(dpy);
                }
                return Err(e);
            }
        };

        Ok(Self {
            xlib,
            dpy,
            window,
            colormap,
            egl,
            egl_display,
            egl_context,
            egl_surface,
            renderer: Some(renderer),
            width: win_w,
            height: win_h,
        })
    }

    pub(crate) fn fd(&self) -> i32 {
        unsafe { (self.xlib.XConnectionNumber)(self.dpy) }
    }

    pub(crate) fn render_and_swap(
        &self,
        config: &LinuxConfig,
        pointer_state: &PointerState,
    ) -> Result<(), String> {
        if self.width == 0 || self.height == 0 {
            return Ok(());
        }
        let (px, py) = pointer_state.position();
        let orb_alpha = pointer_state.effective_orb_alpha(config.core.orb_enabled);
        let params = RenderParams::from_config(
            &config.core,
            self.width,
            self.height,
            pointer_state.elapsed() as f32,
            Some((px, py, orb_alpha)),
        );
        if let Some(ref renderer) = self.renderer {
            renderer.render(&params);
        }
        self.egl
            .swap_buffers(self.egl_display, self.egl_surface)
            .map_err(|e| format!("eglSwapBuffers(X11) failed: {e}"))
    }
}

impl Drop for X11EglWindow {
    fn drop(&mut self) {
        // Drop GL objects while the X11 EGL context is still current.
        let _ = self.egl.make_current(
            self.egl_display,
            Some(self.egl_surface),
            Some(self.egl_surface),
            Some(self.egl_context),
        );
        self.renderer.take();
        let _ = self.egl.make_current(self.egl_display, None, None, None);
        let _ = self.egl.destroy_surface(self.egl_display, self.egl_surface);
        let _ = self.egl.destroy_context(self.egl_display, self.egl_context);
        let _ = self.egl.terminate(self.egl_display);
        unsafe {
            (self.xlib.XDestroyWindow)(self.dpy, self.window);
            (self.xlib.XFreeColormap)(self.dpy, self.colormap);
            (self.xlib.XCloseDisplay)(self.dpy);
        }
    }
}

/// Runs the X11 desktop-window fallback wallpaper with `VisibilityNotify` occlusion pausing.
pub fn run_x11(
    config_path: Option<PathBuf>,
    initial: LinuxConfig,
    no_tray: bool,
) -> Result<(), String> {
    let mut daemon_lock = DaemonLock::acquire_default().map_err(|e| e.to_string())?;
    run_x11_with_lock(config_path, initial, no_tray, &mut daemon_lock)
}

/// Runs the X11 desktop-window fallback wallpaper using a pre-acquired single-instance lock.
pub fn run_x11_with_lock(
    config_path: Option<PathBuf>,
    initial: LinuxConfig,
    no_tray: bool,
    daemon_lock: &mut DaemonLock,
) -> Result<(), String> {
    let config_path = config_path.or_else(LinuxConfig::default_config_path);
    let mut win = X11EglWindow::create(1280, 720, true, "swirl-wallpaper")?;
    let signals = SignalWatcher::install()?;
    // Write daemon PID file only after X11 init and SIGHUP signal handler are ready.
    if let Err(err) = daemon_lock.write_pid() {
        eprintln!("swirl-wallpaper: warning: failed to write PID file: {err}");
    }

    let screen = unsafe { (win.xlib.XDefaultScreen)(win.dpy) };
    let root = unsafe { (win.xlib.XRootWindow)(win.dpy, screen) };

    let mut config = initial;
    let tray = if no_tray {
        None
    } else {
        TrayHandle::spawn(config_path.clone(), config.clone())
    };

    let mut fps_ctrl = FpsController::new(config.core.fps_mode);
    let mut pointer_state = PointerState::new();
    let start_time = Instant::now();
    let mut power_source: PowerSource = read_power_source();
    let mut last_power_check = Instant::now();
    let mut last_frame_time = Instant::now();
    let mut has_rendered = false;
    let mut needs_redraw = true;
    let mut tray_quit = false;
    let mut tray_reload = false;

    while !signals.should_quit() && !tray_quit {
        if let Some(ref tray) = tray {
            let ev = tray.drain_events();
            tray_quit |= ev.quit;
            tray_reload |= ev.reload;
            if tray_quit {
                break;
            }
        }

        let sighup_reload = signals.take_reload();
        if sighup_reload || tray_reload {
            tray_reload = false;
            if let Some(ref path) = config_path {
                let (reloaded, warn) = LinuxConfig::reload_or_keep(&config, path);
                if let Some(msg) = warn {
                    eprintln!("swirl-wallpaper: warning: {msg}");
                }
                config = reloaded;
                fps_ctrl.set_mode(config.core.fps_mode);
                if !config.core.orb_enabled {
                    pointer_state.reset_pointer();
                }
                needs_redraw = true;
                if sighup_reload {
                    if let Some(ref tray) = tray {
                        tray.update_config(&config);
                    }
                }
            }
        }

        // Drain all queued X11 events.
        while unsafe { (win.xlib.XPending)(win.dpy) } > 0 {
            let mut xev: xlib::XEvent = unsafe { std::mem::zeroed() };
            unsafe { (win.xlib.XNextEvent)(win.dpy, &mut xev) };
            match xev.get_type() {
                xlib::VisibilityNotify => {
                    let vis = unsafe { xev.visibility };
                    let occluded = vis.state == xlib::VisibilityFullyObscured;
                    fps_ctrl.set_occluded(occluded);
                    if !occluded {
                        needs_redraw = true;
                    }
                }
                xlib::ConfigureNotify => {
                    let cfg_ev = unsafe { xev.configure };
                    if cfg_ev.window == root {
                        let w = cfg_ev.width.max(1) as u32;
                        let h = cfg_ev.height.max(1) as u32;
                        unsafe { (win.xlib.XResizeWindow)(win.dpy, win.window, w, h) };
                        win.width = w;
                        win.height = h;
                        needs_redraw = true;
                    } else if cfg_ev.window == win.window {
                        win.width = cfg_ev.width.max(0) as u32;
                        win.height = cfg_ev.height.max(0) as u32;
                        needs_redraw = true;
                    }
                }
                xlib::Expose => {
                    needs_redraw = true;
                }
                xlib::MotionNotify => {
                    let motion = unsafe { xev.motion };
                    if win.width > 0 && win.height > 0 {
                        let nx = f64::from(motion.x) / f64::from(win.width);
                        let ny = f64::from(motion.y) / f64::from(win.height);
                        pointer_state.set_pointer(nx, ny);
                        fps_ctrl.on_pointer_motion(start_time.elapsed().as_secs_f64());
                    }
                }
                xlib::EnterNotify => {
                    let crossing = unsafe { xev.crossing };
                    if win.width > 0 && win.height > 0 {
                        let nx = f64::from(crossing.x) / f64::from(win.width);
                        let ny = f64::from(crossing.y) / f64::from(win.height);
                        pointer_state.set_pointer(nx, ny);
                        fps_ctrl.on_pointer_motion(start_time.elapsed().as_secs_f64());
                    }
                }
                xlib::LeaveNotify => {
                    pointer_state.clear_pointer();
                    fps_ctrl.on_pointer_leave();
                }
                _ => {}
            }
        }

        if last_power_check.elapsed() >= POWER_POLL_INTERVAL {
            power_source = read_power_source();
            last_power_check = Instant::now();
        }

        let now_instant = Instant::now();
        let now_sec = start_time.elapsed().as_secs_f64();
        let timeout_ms: i32 = match fps_ctrl.frame_interval(now_sec, power_source) {
            None => -1, // Occluded -> 0 FPS sleep until VisibilityNotify or signal
            Some(interval) => {
                let elapsed = now_instant.saturating_duration_since(last_frame_time);
                if !has_rendered || needs_redraw || elapsed >= interval {
                    let dt = if has_rendered {
                        elapsed.as_secs_f64()
                    } else {
                        0.0
                    };
                    pointer_state.step_with_speed(dt, f64::from(config.core.speed));
                    if let Err(err) = win.render_and_swap(&config, &pointer_state) {
                        eprintln!("swirl-wallpaper: warning: {err}");
                    }
                    last_frame_time = now_instant;
                    has_rendered = true;
                    needs_redraw = false;
                    interval.as_millis().clamp(1, i32::MAX as u128) as i32
                } else {
                    interval
                        .saturating_sub(elapsed)
                        .as_millis()
                        .clamp(1, i32::MAX as u128) as i32
                }
            }
        };

        unsafe { (win.xlib.XFlush)(win.dpy) };
        if let Some(ref tray) = tray {
            let ev = tray.drain_events();
            tray_quit |= ev.quit;
            tray_reload |= ev.reload;
        }
        if signals.should_quit() || tray_quit {
            break;
        }
        if tray_reload {
            continue;
        }
        if unsafe { (win.xlib.XPending)(win.dpy) } > 0 {
            continue;
        }

        let mut pollfds = [
            libc::pollfd {
                fd: win.fd(),
                events: libc::POLLIN,
                revents: 0,
            },
            libc::pollfd {
                fd: signals.read_fd(),
                events: libc::POLLIN,
                revents: 0,
            },
            libc::pollfd {
                fd: tray.as_ref().map_or(-1, TrayHandle::read_fd),
                events: libc::POLLIN,
                revents: 0,
            },
        ];
        let nfds: libc::nfds_t = if tray.is_some() { 3 } else { 2 };
        let ret = unsafe { libc::poll(pollfds.as_mut_ptr(), nfds, timeout_ms) };
        if ret < 0 {
            let err = std::io::Error::last_os_error();
            if err.raw_os_error() == Some(libc::EINTR) {
                signals.drain();
            } else {
                return Err(format!("poll() failed in X11 loop: {err}"));
            }
        } else {
            if ret > 0 && (pollfds[1].revents & libc::POLLIN) != 0 {
                signals.drain();
            }
            if ret > 0 && (pollfds[2].revents & libc::POLLIN) != 0 {
                if let Some(ref tray) = tray {
                    let ev = tray.drain_events();
                    tray_quit |= ev.quit;
                    tray_reload |= ev.reload;
                }
            }
        }
    }

    Ok(())
}
