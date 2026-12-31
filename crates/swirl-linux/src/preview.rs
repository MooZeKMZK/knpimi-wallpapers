use crate::config::{BackendChoice, LinuxConfig};
use crate::power::{read_power_source, PowerSource};
use crate::signals::SignalWatcher;
use crate::x11::X11EglWindow;
use swirl_core::fps::{FpsController, PointerState};
use swirl_core::gl_renderer::{GlRenderer, RenderParams};
use khronos_egl as egl;
use std::env;
use std::ffi::CString;
use std::os::fd::AsRawFd;
use std::time::{Duration, Instant};
use wayland_client::protocol::{
    wl_callback, wl_compositor, wl_keyboard, wl_pointer, wl_registry, wl_seat, wl_surface,
};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, WEnum};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};
use wayland_sys::egl::{wayland_egl_option, wl_egl_window, WaylandEgl};
use x11_dl::{keysym, xlib};

const EGL_PLATFORM_WAYLAND_KHR: egl::Enum = 0x31D8;
const POWER_POLL_INTERVAL: Duration = Duration::from_secs(2);
const EVDEV_KEY_ESC: u32 = 1;
const EVDEV_KEY_Q: u32 = 16;

type EglInstance = egl::DynamicInstance<egl::EGL1_5>;

struct PreviewEgl {
    egl: EglInstance,
    wl_egl: &'static WaylandEgl,
    display: egl::Display,
    config: egl::Config,
    context: egl::Context,
    egl_window: Option<*mut wl_egl_window>,
    egl_surface: Option<egl::Surface>,
    egl_size: (i32, i32),
    renderer: Option<GlRenderer>,
}

impl PreviewEgl {
    fn new(wl_display_ptr: *mut libc::c_void) -> Result<Self, String> {
        let wl_egl = wayland_egl_option()
            .ok_or_else(|| "failed to load libwayland-egl.so.1".to_string())?;
        let egl = unsafe {
            EglInstance::load_required()
                .or_else(|_| EglInstance::load_required_from_filename("libEGL.so.1"))
                .map_err(|e| format!("failed to load libEGL: {e}"))?
        };
        let display = unsafe {
            egl.get_platform_display(
                EGL_PLATFORM_WAYLAND_KHR,
                wl_display_ptr,
                &[egl::ATTRIB_NONE],
            )
            .ok()
            .or_else(|| egl.get_display(wl_display_ptr))
            .ok_or_else(|| "failed to acquire Wayland EGL display".to_string())?
        };
        egl.initialize(display)
            .map_err(|e| format!("eglInitialize(Wayland preview) failed: {e}"))?;
        if let Err(e) = egl.bind_api(egl::OPENGL_ES_API) {
            let _ = egl.terminate(display);
            return Err(format!("eglBindAPI failed: {e}"));
        }
        let attribs = [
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
            egl::ALPHA_SIZE,
            8,
            egl::NONE,
        ];
        let Some(config) = egl.choose_first_config(display, &attribs).ok().flatten() else {
            let _ = egl.terminate(display);
            return Err("no GLES 3.0 EGLConfig available for Wayland preview".to_string());
        };
        let ctx_attribs = [
            egl::CONTEXT_MAJOR_VERSION,
            3,
            egl::CONTEXT_MINOR_VERSION,
            0,
            egl::NONE,
        ];
        let context = match egl.create_context(display, config, None, &ctx_attribs) {
            Ok(c) => c,
            Err(e) => {
                let _ = egl.terminate(display);
                return Err(format!("eglCreateContext(Wayland preview) failed: {e}"));
            }
        };

        Ok(Self {
            egl,
            wl_egl,
            display,
            config,
            context,
            egl_window: None,
            egl_surface: None,
            egl_size: (0, 0),
            renderer: None,
        })
    }

    fn render(
        &mut self,
        wl_surface: &wl_surface::WlSurface,
        width: u32,
        height: u32,
        config: &LinuxConfig,
        pointer_state: &PointerState,
    ) -> Result<(), String> {
        if width == 0 || height == 0 {
            return Ok(());
        }
        let size = (width as i32, height as i32);
        if self.egl_surface.is_none() {
            let win = unsafe {
                (self.wl_egl.wl_egl_window_create)(wl_surface.id().as_ptr(), size.0, size.1)
            };
            if win.is_null() {
                return Err("wl_egl_window_create returned null".to_string());
            }
            let surf = unsafe {
                self.egl
                    .create_window_surface(self.display, self.config, win.cast(), None)
            };
            match surf {
                Ok(s) => {
                    self.egl_window = Some(win);
                    self.egl_surface = Some(s);
                    self.egl_size = size;
                }
                Err(e) => {
                    unsafe { (self.wl_egl.wl_egl_window_destroy)(win) };
                    return Err(format!("eglCreateWindowSurface failed: {e}"));
                }
            }
        } else if self.egl_size != size {
            if let Some(win) = self.egl_window {
                unsafe { (self.wl_egl.wl_egl_window_resize)(win, size.0, size.1, 0, 0) };
                self.egl_size = size;
            }
        }

        let surf = self.egl_surface.expect("egl surface initialized");
        self.egl
            .make_current(self.display, Some(surf), Some(surf), Some(self.context))
            .map_err(|e| format!("eglMakeCurrent failed: {e}"))?;
        let _ = self.egl.swap_interval(self.display, 0);

        if self.renderer.is_none() {
            let gl = unsafe {
                glow::Context::from_loader_function(|name| {
                    self.egl
                        .get_proc_address(name)
                        .map_or(std::ptr::null(), |p| p as *const _)
                })
            };
            self.renderer = Some(GlRenderer::new(gl)?);
        }

        let (px, py) = pointer_state.position();
        let orb_alpha = pointer_state.effective_orb_alpha(config.core.orb_enabled);
        let params = RenderParams::from_config(
            &config.core,
            width,
            height,
            pointer_state.elapsed() as f32,
            Some((px, py, orb_alpha)),
        );
        self.renderer
            .as_ref()
            .expect("renderer initialized")
            .render(&params);
        self.egl
            .swap_buffers(self.display, surf)
            .map_err(|e| format!("eglSwapBuffers failed: {e}"))
    }
}

impl Drop for PreviewEgl {
    fn drop(&mut self) {
        if let Some(surf) = self.egl_surface {
            let _ = self
                .egl
                .make_current(self.display, Some(surf), Some(surf), Some(self.context));
        }
        self.renderer.take();
        let _ = self.egl.make_current(self.display, None, None, None);
        if let Some(surf) = self.egl_surface.take() {
            let _ = self.egl.destroy_surface(self.display, surf);
        }
        if let Some(win) = self.egl_window.take() {
            unsafe { (self.wl_egl.wl_egl_window_destroy)(win) };
        }
        let _ = self.egl.destroy_context(self.display, self.context);
        let _ = self.egl.terminate(self.display);
    }
}

struct WaylandPreviewApp {
    compositor: Option<wl_compositor::WlCompositor>,
    wm_base: Option<xdg_wm_base::XdgWmBase>,
    seat: Option<wl_seat::WlSeat>,
    pointer: Option<wl_pointer::WlPointer>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    width: u32,
    height: u32,
    configured: bool,
    pending_frame: bool,
    needs_redraw: bool,
    should_close: bool,
    start_time: Instant,
    fps_ctrl: FpsController,
    pointer_state: PointerState,
}

impl Dispatch<wl_registry::WlRegistry, ()> for WaylandPreviewApp {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
        {
            match interface.as_str() {
                "wl_compositor" => {
                    state.compositor = Some(registry.bind(name, version.min(6), qh, ()));
                }
                "xdg_wm_base" => {
                    state.wm_base = Some(registry.bind(name, version.min(6), qh, ()));
                }
                "wl_seat" if state.seat.is_none() => {
                    state.seat = Some(registry.bind(name, version.min(7), qh, ()));
                }
                _ => {}
            }
        }
    }
}

impl Dispatch<wl_compositor::WlCompositor, ()> for WaylandPreviewApp {
    fn event(
        _: &mut Self,
        _: &wl_compositor::WlCompositor,
        _: wl_compositor::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_surface::WlSurface, ()> for WaylandPreviewApp {
    fn event(
        _: &mut Self,
        _: &wl_surface::WlSurface,
        _: wl_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<xdg_wm_base::XdgWmBase, ()> for WaylandPreviewApp {
    fn event(
        _: &mut Self,
        wm_base: &xdg_wm_base::XdgWmBase,
        event: xdg_wm_base::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = event {
            wm_base.pong(serial);
        }
    }
}

impl Dispatch<xdg_surface::XdgSurface, ()> for WaylandPreviewApp {
    fn event(
        state: &mut Self,
        xdg_surface: &xdg_surface::XdgSurface,
        event: xdg_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = event {
            xdg_surface.ack_configure(serial);
            state.configured = true;
            state.needs_redraw = true;
        }
    }
}

impl Dispatch<xdg_toplevel::XdgToplevel, ()> for WaylandPreviewApp {
    fn event(
        state: &mut Self,
        _: &xdg_toplevel::XdgToplevel,
        event: xdg_toplevel::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            xdg_toplevel::Event::Configure { width, height, .. } => {
                if width > 0 && height > 0 {
                    state.width = width as u32;
                    state.height = height as u32;
                    state.needs_redraw = true;
                }
            }
            xdg_toplevel::Event::Close => {
                state.should_close = true;
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_callback::WlCallback, ()> for WaylandPreviewApp {
    fn event(
        state: &mut Self,
        _: &wl_callback::WlCallback,
        event: wl_callback::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_callback::Event::Done { .. } = event {
            state.pending_frame = false;
        }
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for WaylandPreviewApp {
    fn event(
        state: &mut Self,
        seat: &wl_seat::WlSeat,
        event: wl_seat::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(caps),
        } = event
        {
            if caps.contains(wl_seat::Capability::Pointer) && state.pointer.is_none() {
                state.pointer = Some(seat.get_pointer(qh, ()));
            }
            if caps.contains(wl_seat::Capability::Keyboard) && state.keyboard.is_none() {
                state.keyboard = Some(seat.get_keyboard(qh, ()));
            }
        }
    }
}

impl Dispatch<wl_pointer::WlPointer, ()> for WaylandPreviewApp {
    fn event(
        state: &mut Self,
        _: &wl_pointer::WlPointer,
        event: wl_pointer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_pointer::Event::Enter {
                surface_x,
                surface_y,
                ..
            }
            | wl_pointer::Event::Motion {
                surface_x,
                surface_y,
                ..
            } => {
                if state.width > 0 && state.height > 0 {
                    let nx = surface_x / f64::from(state.width);
                    let ny = surface_y / f64::from(state.height);
                    state.pointer_state.set_pointer(nx, ny);
                    state
                        .fps_ctrl
                        .on_pointer_motion(state.start_time.elapsed().as_secs_f64());
                }
            }
            wl_pointer::Event::Leave { .. } => {
                state.pointer_state.clear_pointer();
                state.fps_ctrl.on_pointer_leave();
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_keyboard::WlKeyboard, ()> for WaylandPreviewApp {
    fn event(
        state: &mut Self,
        _: &wl_keyboard::WlKeyboard,
        event: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_keyboard::Event::Key {
            key,
            state: WEnum::Value(wl_keyboard::KeyState::Pressed),
            ..
        } = event
        {
            if key == EVDEV_KEY_ESC || key == EVDEV_KEY_Q {
                state.should_close = true;
            }
        }
    }
}

fn run_preview_wayland(config: &LinuxConfig, width: u32, height: u32) -> Result<(), String> {
    let conn = Connection::connect_to_env()
        .map_err(|e| format!("failed to connect to Wayland display for preview: {e}"))?;
    let display = conn.display();
    let mut egl_ctx = PreviewEgl::new(display.id().as_ptr().cast())?;
    let mut event_queue = conn.new_event_queue::<WaylandPreviewApp>();
    let qh = event_queue.handle();
    let _registry = display.get_registry(&qh, ());

    let signals = SignalWatcher::install()?;
    let mut app = WaylandPreviewApp {
        compositor: None,
        wm_base: None,
        seat: None,
        pointer: None,
        keyboard: None,
        width: width.max(1),
        height: height.max(1),
        configured: false,
        pending_frame: false,
        needs_redraw: true,
        should_close: false,
        start_time: Instant::now(),
        fps_ctrl: FpsController::new(config.core.fps_mode),
        pointer_state: PointerState::new(),
    };

    event_queue
        .roundtrip(&mut app)
        .map_err(|e| format!("Wayland preview roundtrip failed: {e}"))?;
    let compositor = app
        .compositor
        .clone()
        .ok_or_else(|| "Wayland compositor missing wl_compositor".to_string())?;
    let wm_base = app
        .wm_base
        .clone()
        .ok_or_else(|| "Wayland compositor missing xdg_wm_base".to_string())?;

    let wl_surface = compositor.create_surface(&qh, ());
    let xdg_surface = wm_base.get_xdg_surface(&wl_surface, &qh, ());
    let toplevel = xdg_surface.get_toplevel(&qh, ());
    toplevel.set_title("Swirl Wallpaper Preview".to_string());
    toplevel.set_app_id("swirl-wallpaper".to_string());
    wl_surface.commit();

    event_queue
        .roundtrip(&mut app)
        .map_err(|e| format!("Wayland preview configure roundtrip failed: {e}"))?;

    let mut power_source: PowerSource = read_power_source();
    let mut last_power_check = Instant::now();
    let mut last_frame = Instant::now();
    let mut has_rendered = false;

    while !signals.should_quit() && !app.should_close {
        if last_power_check.elapsed() >= POWER_POLL_INTERVAL {
            power_source = read_power_source();
            last_power_check = Instant::now();
        }

        let now_instant = Instant::now();
        let now_sec = app.start_time.elapsed().as_secs_f64();
        let ready = app.configured && app.width > 0 && app.height > 0 && !app.pending_frame;
        app.fps_ctrl.set_occluded(!ready);

        let timeout_ms: i32 = match app.fps_ctrl.frame_interval(now_sec, power_source) {
            None => -1,
            Some(interval) => {
                let elapsed = now_instant.saturating_duration_since(last_frame);
                if !has_rendered || app.needs_redraw || elapsed >= interval {
                    let dt = if has_rendered {
                        elapsed.as_secs_f64()
                    } else {
                        0.0
                    };
                    app.pointer_state
                        .step_with_speed(dt, f64::from(config.core.speed));
                    let _cb = wl_surface.frame(&qh, ());
                    app.pending_frame = true;
                    app.needs_redraw = false;
                    if let Err(err) =
                        egl_ctx.render(&wl_surface, app.width, app.height, config, &app.pointer_state)
                    {
                        eprintln!("swirl-wallpaper: warning: {err}");
                        app.pending_frame = false;
                    }
                    last_frame = now_instant;
                    has_rendered = true;
                    let _ = conn.flush();
                    -1
                } else {
                    interval
                        .saturating_sub(elapsed)
                        .as_millis()
                        .clamp(1, i32::MAX as u128) as i32
                }
            }
        };

        event_queue
            .dispatch_pending(&mut app)
            .map_err(|e| format!("Wayland preview dispatch failed: {e}"))?;
        let _ = conn.flush();

        if signals.should_quit() || app.should_close {
            break;
        }

        if let Some(guard) = conn.prepare_read() {
            let mut pollfds = [
                libc::pollfd {
                    fd: guard.connection_fd().as_raw_fd(),
                    events: libc::POLLIN,
                    revents: 0,
                },
                libc::pollfd {
                    fd: signals.read_fd(),
                    events: libc::POLLIN,
                    revents: 0,
                },
            ];
            let ret = unsafe { libc::poll(pollfds.as_mut_ptr(), 2, timeout_ms) };
            if ret < 0 {
                let err = std::io::Error::last_os_error();
                drop(guard);
                if err.raw_os_error() != Some(libc::EINTR) {
                    return Err(format!("poll() failed in Wayland preview: {err}"));
                }
            } else {
                if ret > 0 && (pollfds[1].revents & libc::POLLIN) != 0 {
                    signals.drain();
                }
                if ret > 0 && (pollfds[0].revents & libc::POLLIN) != 0 {
                    let _ = guard.read();
                } else {
                    drop(guard);
                }
            }
        }

        event_queue
            .dispatch_pending(&mut app)
            .map_err(|e| format!("Wayland preview dispatch failed: {e}"))?;
    }

    drop(egl_ctx);
    toplevel.destroy();
    xdg_surface.destroy();
    wl_surface.destroy();
    if let Some(p) = app.pointer.take() {
        p.release();
    }
    if let Some(k) = app.keyboard.take() {
        k.release();
    }
    if let Some(s) = app.seat.take() {
        s.release();
    }
    let _ = conn.flush();
    Ok(())
}

fn run_preview_x11(config: &LinuxConfig, width: u32, height: u32) -> Result<(), String> {
    let mut win = X11EglWindow::create(width, height, false, "Swirl Wallpaper Preview")?;
    let signals = SignalWatcher::install()?;

    let wm_delete = unsafe {
        let name = CString::new("WM_DELETE_WINDOW").unwrap_or_default();
        let mut atom = (win.xlib.XInternAtom)(win.dpy, name.as_ptr(), xlib::False);
        (win.xlib.XSetWMProtocols)(win.dpy, win.window, &mut atom, 1);
        atom
    };

    let mut fps_ctrl = FpsController::new(config.core.fps_mode);
    let mut pointer_state = PointerState::new();
    let start_time = Instant::now();
    let mut power_source: PowerSource = read_power_source();
    let mut last_power_check = Instant::now();
    let mut last_frame = Instant::now();
    let mut has_rendered = false;
    let mut needs_redraw = true;
    let mut should_close = false;

    while !signals.should_quit() && !should_close {
        while unsafe { (win.xlib.XPending)(win.dpy) } > 0 {
            let mut xev: xlib::XEvent = unsafe { std::mem::zeroed() };
            unsafe { (win.xlib.XNextEvent)(win.dpy, &mut xev) };
            match xev.get_type() {
                xlib::ClientMessage => {
                    let msg = unsafe { xev.client_message };
                    if msg.data.get_long(0) as xlib::Atom == wm_delete {
                        should_close = true;
                    }
                }
                xlib::KeyPress => {
                    let sym = unsafe { (win.xlib.XLookupKeysym)(&mut xev.key, 0) } as u32;
                    if sym == keysym::XK_Escape || sym == keysym::XK_q || sym == keysym::XK_Q {
                        should_close = true;
                    }
                }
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
                    win.width = cfg_ev.width.max(0) as u32;
                    win.height = cfg_ev.height.max(0) as u32;
                    needs_redraw = true;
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

        if should_close {
            break;
        }

        if last_power_check.elapsed() >= POWER_POLL_INTERVAL {
            power_source = read_power_source();
            last_power_check = Instant::now();
        }

        let now_instant = Instant::now();
        let now_sec = start_time.elapsed().as_secs_f64();
        let timeout_ms: i32 = match fps_ctrl.frame_interval(now_sec, power_source) {
            None => -1,
            Some(interval) => {
                let elapsed = now_instant.saturating_duration_since(last_frame);
                if !has_rendered || needs_redraw || elapsed >= interval {
                    let dt = if has_rendered {
                        elapsed.as_secs_f64()
                    } else {
                        0.0
                    };
                    pointer_state.step_with_speed(dt, f64::from(config.core.speed));
                    if let Err(err) = win.render_and_swap(config, &pointer_state) {
                        eprintln!("swirl-wallpaper: warning: {err}");
                    }
                    last_frame = now_instant;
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
        if signals.should_quit() || should_close {
            break;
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
        ];
        let ret = unsafe { libc::poll(pollfds.as_mut_ptr(), 2, timeout_ms) };
        if ret < 0 {
            let err = std::io::Error::last_os_error();
            if err.raw_os_error() != Some(libc::EINTR) {
                return Err(format!("poll() failed in X11 preview: {err}"));
            }
        } else if ret > 0 && (pollfds[1].revents & libc::POLLIN) != 0 {
            signals.drain();
        }
    }

    Ok(())
}

/// Runs a resizable windowed preview (`--preview --size WxH`) on Wayland (`xdg_shell`) or X11.
pub fn run_preview(initial: LinuxConfig, width: u32, height: u32) -> Result<(), String> {
    let has_wayland = env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty());
    let has_x11 = env::var_os("DISPLAY").is_some_and(|v| !v.is_empty());

    match initial.backend {
        BackendChoice::Wayland => run_preview_wayland(&initial, width, height),
        BackendChoice::X11 => run_preview_x11(&initial, width, height),
        BackendChoice::Auto => {
            if has_wayland {
                match run_preview_wayland(&initial, width, height) {
                    Ok(()) => Ok(()),
                    Err(wl_err) if has_x11 => {
                        eprintln!(
                            "swirl-wallpaper: warning: Wayland preview failed ({wl_err}); falling back to X11"
                        );
                        run_preview_x11(&initial, width, height)
                    }
                    Err(wl_err) => Err(wl_err),
                }
            } else if has_x11 {
                run_preview_x11(&initial, width, height)
            } else {
                Err(
                    "neither WAYLAND_DISPLAY nor DISPLAY is set; cannot open --preview window (use --render-frame for headless output)"
                        .to_string(),
                )
            }
        }
    }
}
