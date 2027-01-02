use crate::config::LinuxConfig;
use crate::pid::DaemonLock;
use crate::power::{read_power_source, PowerSource};
use crate::signals::SignalWatcher;
use crate::tray::TrayHandle;
use swirl_core::fps::{FpsController, PointerState};
use swirl_core::gl_renderer::{GlRenderer, RenderParams};
use khronos_egl as egl;
use std::collections::HashMap;
use std::os::fd::AsRawFd;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use wayland_client::backend::ObjectId;
use wayland_client::protocol::{
    wl_callback, wl_compositor, wl_output, wl_pointer, wl_registry, wl_seat, wl_surface,
};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, WEnum};
use wayland_protocols_wlr::layer_shell::v1::client::{zwlr_layer_shell_v1, zwlr_layer_surface_v1};
use wayland_sys::egl::{wayland_egl_option, wl_egl_window, WaylandEgl};

const EGL_PLATFORM_WAYLAND_KHR: egl::Enum = 0x31D8;
const POWER_POLL_INTERVAL: Duration = Duration::from_secs(2);

type EglInstance = egl::DynamicInstance<egl::EGL1_5>;

struct WaylandEglContext {
    egl: EglInstance,
    wl_egl: &'static WaylandEgl,
    display: egl::Display,
    config: egl::Config,
    context: egl::Context,
    renderer: Option<GlRenderer>,
}

impl WaylandEglContext {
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
            .map_err(|e| format!("eglInitialize(Wayland) failed: {e}"))?;

        if let Err(e) = egl.bind_api(egl::OPENGL_ES_API) {
            let _ = egl.terminate(display);
            return Err(format!("eglBindAPI(OPENGL_ES_API) failed: {e}"));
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
        let config = match egl.choose_first_config(display, &attribs).ok().flatten() {
            Some(c) => c,
            None => {
                let _ = egl.terminate(display);
                return Err("no GLES 3.0 window EGLConfig available for Wayland".to_string());
            }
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
                return Err(format!("eglCreateContext(GLES 3.0) failed: {e}"));
            }
        };

        Ok(Self {
            egl,
            wl_egl,
            display,
            config,
            context,
            renderer: None,
        })
    }

    fn ensure_renderer(&mut self, surface: egl::Surface) -> Result<&GlRenderer, String> {
        self.egl
            .make_current(self.display, Some(surface), Some(surface), Some(self.context))
            .map_err(|e| format!("eglMakeCurrent(Wayland) failed: {e}"))?;
        // Disable blocking swap interval so multi-output pacing is owned by wl_surface.frame + poll().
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
        self.renderer
            .as_ref()
            .ok_or_else(|| "renderer unavailable".to_string())
    }

    fn create_surface(
        &self,
        wl_surface: &wl_surface::WlSurface,
        phys_w: i32,
        phys_h: i32,
    ) -> Result<(*mut wl_egl_window, egl::Surface), String> {
        let surface_ptr = wl_surface.id().as_ptr();
        let egl_window = unsafe { (self.wl_egl.wl_egl_window_create)(surface_ptr, phys_w, phys_h) };
        if egl_window.is_null() {
            return Err("wl_egl_window_create returned null".to_string());
        }
        let egl_surface = unsafe {
            self.egl.create_window_surface(
                self.display,
                self.config,
                egl_window.cast(),
                None,
            )
        };
        match egl_surface {
            Ok(s) => Ok((egl_window, s)),
            Err(e) => {
                unsafe { (self.wl_egl.wl_egl_window_destroy)(egl_window) };
                Err(format!("eglCreateWindowSurface(Wayland) failed: {e}"))
            }
        }
    }

    fn shutdown_renderer(&mut self) {
        self.renderer.take();
        let _ = self.egl.make_current(self.display, None, None, None);
    }

    fn destroy_surface(&self, egl_window: *mut wl_egl_window, egl_surface: egl::Surface) {
        let _ = self.egl.make_current(self.display, None, None, None);
        let _ = self.egl.destroy_surface(self.display, egl_surface);
        unsafe { (self.wl_egl.wl_egl_window_destroy)(egl_window) };
    }
}

impl Drop for WaylandEglContext {
    fn drop(&mut self) {
        // Ensure renderer GL resources drop while context is released cleanly.
        self.renderer.take();
        let _ = self.egl.make_current(self.display, None, None, None);
        let _ = self.egl.destroy_context(self.display, self.context);
        let _ = self.egl.terminate(self.display);
    }
}

struct OutputSurface {
    wl_output: wl_output::WlOutput,
    wl_surface: Option<wl_surface::WlSurface>,
    layer_surface: Option<zwlr_layer_surface_v1::ZwlrLayerSurfaceV1>,
    scale_factor: i32,
    logical_width: u32,
    logical_height: u32,
    configured: bool,
    pending_frame_callback: bool,
    needs_redraw: bool,
    egl_window: Option<*mut wl_egl_window>,
    egl_surface: Option<egl::Surface>,
    egl_size: (i32, i32),
}

impl OutputSurface {
    fn new(wl_output: wl_output::WlOutput) -> Self {
        Self {
            wl_output,
            wl_surface: None,
            layer_surface: None,
            scale_factor: 1,
            logical_width: 0,
            logical_height: 0,
            configured: false,
            pending_frame_callback: false,
            needs_redraw: true,
            egl_window: None,
            egl_surface: None,
            egl_size: (0, 0),
        }
    }

    fn physical_size(&self) -> (u32, u32) {
        let scale = self.scale_factor.max(1) as u32;
        (
            self.logical_width.saturating_mul(scale),
            self.logical_height.saturating_mul(scale),
        )
    }

    fn destroy_gl(&mut self, egl_ctx: &WaylandEglContext) {
        if let (Some(win), Some(surf)) = (self.egl_window.take(), self.egl_surface.take()) {
            egl_ctx.destroy_surface(win, surf);
        }
        self.egl_size = (0, 0);
    }

    fn destroy_all(&mut self, egl_ctx: &WaylandEglContext) {
        self.destroy_gl(egl_ctx);
        if let Some(ls) = self.layer_surface.take() {
            ls.destroy();
        }
        if let Some(s) = self.wl_surface.take() {
            s.destroy();
        }
        self.wl_output.release();
    }
}

struct WaylandApp {
    compositor: Option<wl_compositor::WlCompositor>,
    layer_shell: Option<zwlr_layer_shell_v1::ZwlrLayerShellV1>,
    seat: Option<wl_seat::WlSeat>,
    pointer: Option<wl_pointer::WlPointer>,
    outputs: HashMap<u32, OutputSurface>,
    focused_surface: Option<ObjectId>,
    start_time: Instant,
    fps_ctrl: FpsController,
    pointer_state: PointerState,
    egl_ctx: WaylandEglContext,
}

impl WaylandApp {
    fn now_sec(&self) -> f64 {
        self.start_time.elapsed().as_secs_f64()
    }

    fn ensure_layer_surfaces(&mut self, qh: &QueueHandle<Self>) {
        let (Some(compositor), Some(layer_shell)) = (&self.compositor, &self.layer_shell) else {
            return;
        };
        for (&output_name, out) in &mut self.outputs {
            if out.layer_surface.is_some() {
                continue;
            }
            let surface = compositor.create_surface(qh, ());
            surface.set_buffer_scale(out.scale_factor.max(1));
            let layer_surface = layer_shell.get_layer_surface(
                &surface,
                Some(&out.wl_output),
                zwlr_layer_shell_v1::Layer::Background,
                "swirl-wallpaper".to_string(),
                qh,
                output_name,
            );
            layer_surface.set_anchor(
                zwlr_layer_surface_v1::Anchor::Top
                    | zwlr_layer_surface_v1::Anchor::Bottom
                    | zwlr_layer_surface_v1::Anchor::Left
                    | zwlr_layer_surface_v1::Anchor::Right,
            );
            layer_surface.set_exclusive_zone(-1);
            layer_surface
                .set_keyboard_interactivity(zwlr_layer_surface_v1::KeyboardInteractivity::None);
            layer_surface.set_size(0, 0);
            surface.commit();

            out.wl_surface = Some(surface);
            out.layer_surface = Some(layer_surface);
        }
    }

    fn update_pointer_from_surface(&mut self, surface_x: f64, surface_y: f64) {
        let Some(focused) = &self.focused_surface else {
            return;
        };
        for out in self.outputs.values() {
            if let Some(surf) = &out.wl_surface {
                if surf.id() == *focused && out.logical_width > 0 && out.logical_height > 0 {
                    let nx = surface_x / f64::from(out.logical_width);
                    let ny = surface_y / f64::from(out.logical_height);
                    let now = self.now_sec();
                    self.pointer_state.set_pointer(nx, ny);
                    self.fps_ctrl.on_pointer_motion(now);
                    return;
                }
            }
        }
    }

    fn any_output_ready(&self) -> bool {
        self.outputs.values().any(|out| {
            let (pw, ph) = out.physical_size();
            out.configured && pw > 0 && ph > 0 && !out.pending_frame_callback
        })
    }

    fn any_output_needs_redraw(&self) -> bool {
        self.outputs.values().any(|out| {
            let (pw, ph) = out.physical_size();
            out.configured && pw > 0 && ph > 0 && !out.pending_frame_callback && out.needs_redraw
        })
    }

    fn render_ready_outputs(&mut self, config: &LinuxConfig, qh: &QueueHandle<Self>) {
        let elapsed = self.pointer_state.elapsed() as f32;
        let (px, py) = self.pointer_state.position();
        let orb_alpha = self.pointer_state.effective_orb_alpha(config.core.orb_enabled);

        let keys: Vec<u32> = self.outputs.keys().copied().collect();
        for key in keys {
            let Some(out) = self.outputs.get_mut(&key) else {
                continue;
            };
            let (pw, ph) = out.physical_size();
            if !out.configured || pw == 0 || ph == 0 || out.pending_frame_callback {
                continue;
            }
            let Some(wl_surface) = out.wl_surface.as_ref() else {
                continue;
            };

            let target_size = (pw as i32, ph as i32);
            if out.egl_surface.is_none() {
                match self
                    .egl_ctx
                    .create_surface(wl_surface, target_size.0, target_size.1)
                {
                    Ok((win, surf)) => {
                        out.egl_window = Some(win);
                        out.egl_surface = Some(surf);
                        out.egl_size = target_size;
                    }
                    Err(err) => {
                        eprintln!("swirl-wallpaper: warning: {err}");
                        continue;
                    }
                }
            } else if out.egl_size != target_size {
                if let Some(win) = out.egl_window {
                    unsafe {
                        (self.egl_ctx.wl_egl.wl_egl_window_resize)(
                            win,
                            target_size.0,
                            target_size.1,
                            0,
                            0,
                        );
                    }
                    out.egl_size = target_size;
                }
            }

            let Some(egl_surface) = out.egl_surface else {
                continue;
            };

            let renderer = match self.egl_ctx.ensure_renderer(egl_surface) {
                Ok(r) => r,
                Err(err) => {
                    eprintln!("swirl-wallpaper: warning: {err}");
                    continue;
                }
            };

            wl_surface.set_buffer_scale(out.scale_factor.max(1));
            let params =
                RenderParams::from_config(&config.core, pw, ph, elapsed, Some((px, py, orb_alpha)));
            renderer.render(&params);

            // Request frame callback before eglSwapBuffers so compositor throttles occluded outputs.
            let _cb = wl_surface.frame(qh, key);
            out.pending_frame_callback = true;
            out.needs_redraw = false;

            if let Err(err) = self
                .egl_ctx
                .egl
                .swap_buffers(self.egl_ctx.display, egl_surface)
            {
                eprintln!("swirl-wallpaper: warning: eglSwapBuffers(Wayland) failed: {err}");
                out.pending_frame_callback = false;
            }
        }
    }

    fn destroy_all_outputs(&mut self) {
        // Drop GL objects while the last EGL surface/context is still valid.
        self.egl_ctx.shutdown_renderer();
        let keys: Vec<u32> = self.outputs.keys().copied().collect();
        for key in keys {
            if let Some(mut out) = self.outputs.remove(&key) {
                out.destroy_all(&self.egl_ctx);
            }
        }
        if let Some(ptr) = self.pointer.take() {
            ptr.release();
        }
        if let Some(seat) = self.seat.take() {
            seat.release();
        }
    }
}

impl Dispatch<wl_registry::WlRegistry, ()> for WaylandApp {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        match event {
            wl_registry::Event::Global {
                name,
                interface,
                version,
            } => match interface.as_str() {
                "wl_compositor" => {
                    let v = version.min(6);
                    state.compositor = Some(registry.bind(name, v, qh, ()));
                    state.ensure_layer_surfaces(qh);
                }
                "zwlr_layer_shell_v1" => {
                    let v = version.min(4);
                    state.layer_shell = Some(registry.bind(name, v, qh, ()));
                    state.ensure_layer_surfaces(qh);
                }
                "wl_seat" if state.seat.is_none() => {
                    let v = version.min(7);
                    state.seat = Some(registry.bind(name, v, qh, ()));
                }
                "wl_output" => {
                    let v = version.min(4);
                    let output: wl_output::WlOutput = registry.bind(name, v, qh, name);
                    state.outputs.insert(name, OutputSurface::new(output));
                    state.ensure_layer_surfaces(qh);
                }
                _ => {}
            },
            wl_registry::Event::GlobalRemove { name } => {
                if let Some(mut out) = state.outputs.remove(&name) {
                    out.destroy_all(&state.egl_ctx);
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_compositor::WlCompositor, ()> for WaylandApp {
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

impl Dispatch<wl_surface::WlSurface, ()> for WaylandApp {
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

impl Dispatch<zwlr_layer_shell_v1::ZwlrLayerShellV1, ()> for WaylandApp {
    fn event(
        _: &mut Self,
        _: &zwlr_layer_shell_v1::ZwlrLayerShellV1,
        _: zwlr_layer_shell_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_output::WlOutput, u32> for WaylandApp {
    fn event(
        state: &mut Self,
        _: &wl_output::WlOutput,
        event: wl_output::Event,
        output_name: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_output::Event::Scale { factor } = event {
            if let Some(out) = state.outputs.get_mut(output_name) {
                let new_scale = factor.max(1);
                if out.scale_factor != new_scale {
                    out.scale_factor = new_scale;
                    out.needs_redraw = true;
                    if let Some(surf) = &out.wl_surface {
                        surf.set_buffer_scale(new_scale);
                    }
                }
            }
        }
    }
}

impl Dispatch<zwlr_layer_surface_v1::ZwlrLayerSurfaceV1, u32> for WaylandApp {
    fn event(
        state: &mut Self,
        layer_surface: &zwlr_layer_surface_v1::ZwlrLayerSurfaceV1,
        event: zwlr_layer_surface_v1::Event,
        output_name: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_layer_surface_v1::Event::Configure {
                serial,
                width,
                height,
            } => {
                layer_surface.ack_configure(serial);
                if let Some(out) = state.outputs.get_mut(output_name) {
                    out.logical_width = width;
                    out.logical_height = height;
                    out.configured = true;
                    out.needs_redraw = true;
                }
            }
            zwlr_layer_surface_v1::Event::Closed => {
                if let Some(mut out) = state.outputs.remove(output_name) {
                    out.destroy_all(&state.egl_ctx);
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_callback::WlCallback, u32> for WaylandApp {
    fn event(
        state: &mut Self,
        _: &wl_callback::WlCallback,
        event: wl_callback::Event,
        output_name: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_callback::Event::Done { .. } = event {
            if let Some(out) = state.outputs.get_mut(output_name) {
                out.pending_frame_callback = false;
            }
        }
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for WaylandApp {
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
            let has_pointer = caps.contains(wl_seat::Capability::Pointer);
            if has_pointer && state.pointer.is_none() {
                state.pointer = Some(seat.get_pointer(qh, ()));
            } else if !has_pointer {
                if let Some(ptr) = state.pointer.take() {
                    ptr.release();
                }
                state.focused_surface = None;
                state.pointer_state.clear_pointer();
                state.fps_ctrl.on_pointer_leave();
            }
        }
    }
}

impl Dispatch<wl_pointer::WlPointer, ()> for WaylandApp {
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
                surface,
                surface_x,
                surface_y,
                ..
            } => {
                state.focused_surface = Some(surface.id());
                state.update_pointer_from_surface(surface_x, surface_y);
            }
            wl_pointer::Event::Motion {
                surface_x,
                surface_y,
                ..
            } => {
                state.update_pointer_from_surface(surface_x, surface_y);
            }
            wl_pointer::Event::Leave { .. } => {
                state.focused_surface = None;
                state.pointer_state.clear_pointer();
                state.fps_ctrl.on_pointer_leave();
            }
            _ => {}
        }
    }
}

/// Runs the native Wayland `wlr-layer-shell` background wallpaper across all connected outputs.
pub fn run_wayland(
    config_path: Option<PathBuf>,
    initial: LinuxConfig,
    no_tray: bool,
) -> Result<(), String> {
    let mut daemon_lock = DaemonLock::acquire_default().map_err(|e| e.to_string())?;
    run_wayland_with_lock(config_path, initial, no_tray, &mut daemon_lock)
}

/// Runs the native Wayland `wlr-layer-shell` background wallpaper using a pre-acquired single-instance lock.
pub fn run_wayland_with_lock(
    config_path: Option<PathBuf>,
    initial: LinuxConfig,
    no_tray: bool,
    daemon_lock: &mut DaemonLock,
) -> Result<(), String> {
    let conn = Connection::connect_to_env()
        .map_err(|e| format!("failed to connect to Wayland display: {e}"))?;
    let display = conn.display();
    let egl_ctx = WaylandEglContext::new(display.id().as_ptr().cast())?;

    let mut event_queue = conn.new_event_queue::<WaylandApp>();
    let qh = event_queue.handle();
    let _registry = display.get_registry(&qh, ());

    let config_path = config_path.or_else(LinuxConfig::default_config_path);
    let signals = SignalWatcher::install()?;
    let mut config = initial;
    let mut app = WaylandApp {
        compositor: None,
        layer_shell: None,
        seat: None,
        pointer: None,
        outputs: HashMap::new(),
        focused_surface: None,
        start_time: Instant::now(),
        fps_ctrl: FpsController::new(config.core.fps_mode),
        pointer_state: PointerState::new(),
        egl_ctx,
    };

    // Initial registry enumeration + layer-surface configure roundtrips.
    event_queue
        .roundtrip(&mut app)
        .map_err(|e| format!("Wayland initial roundtrip failed: {e}"))?;
    if app.compositor.is_none() {
        return Err("Wayland compositor did not advertise wl_compositor".to_string());
    }
    if app.layer_shell.is_none() {
        return Err(
            "Wayland compositor does not support zwlr_layer_shell_v1 (try --backend x11 or --preview)"
                .to_string(),
        );
    }
    app.ensure_layer_surfaces(&qh);
    event_queue
        .roundtrip(&mut app)
        .map_err(|e| format!("Wayland configure roundtrip failed: {e}"))?;

    // Write daemon PID file only after Wayland init and SIGHUP signal handler are ready.
    if let Err(err) = daemon_lock.write_pid() {
        eprintln!("swirl-wallpaper: warning: failed to write PID file: {err}");
    }

    let tray = if no_tray {
        None
    } else {
        TrayHandle::spawn(config_path.clone(), config.clone())
    };

    let mut power_source: PowerSource = read_power_source();
    let mut last_power_check = Instant::now();
    let mut last_frame_time = Instant::now();
    let mut has_rendered = false;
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
                app.fps_ctrl.set_mode(config.core.fps_mode);
                if !config.core.orb_enabled {
                    app.pointer_state.reset_pointer();
                }
                for out in app.outputs.values_mut() {
                    out.needs_redraw = true;
                }
                if sighup_reload {
                    if let Some(ref tray) = tray {
                        tray.update_config(&config);
                    }
                }
            }
        }

        if last_power_check.elapsed() >= POWER_POLL_INTERVAL {
            power_source = read_power_source();
            last_power_check = Instant::now();
        }

        let now_instant = Instant::now();
        let now_sec = app.now_sec();
        let ready = app.any_output_ready();
        app.fps_ctrl.set_occluded(!ready);

        let timeout_ms: i32 = match app.fps_ctrl.frame_interval(now_sec, power_source) {
            None => -1, // 0 FPS (all outputs waiting on compositor frame callback or occluded)
            Some(interval) => {
                let elapsed_since_frame = now_instant.saturating_duration_since(last_frame_time);
                if !has_rendered || app.any_output_needs_redraw() || elapsed_since_frame >= interval
                {
                    let dt = if has_rendered {
                        elapsed_since_frame.as_secs_f64()
                    } else {
                        0.0
                    };
                    app.pointer_state
                        .step_with_speed(dt, f64::from(config.core.speed));
                    app.render_ready_outputs(&config, &qh);
                    last_frame_time = now_instant;
                    has_rendered = true;
                    let _ = conn.flush();

                    // Re-evaluate occlusion after committing frame callbacks.
                    if app.any_output_ready() {
                        interval.as_millis().clamp(1, i32::MAX as u128) as i32
                    } else {
                        -1
                    }
                } else {
                    let remaining = interval.saturating_sub(elapsed_since_frame);
                    remaining.as_millis().clamp(1, i32::MAX as u128) as i32
                }
            }
        };

        event_queue
            .dispatch_pending(&mut app)
            .map_err(|e| format!("Wayland dispatch failed: {e}"))?;
        let _ = conn.flush();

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
                drop(guard);
                if err.raw_os_error() == Some(libc::EINTR) {
                    signals.drain();
                } else {
                    return Err(format!("poll() failed in Wayland loop: {err}"));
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
                if ret > 0 && (pollfds[0].revents & libc::POLLIN) != 0 {
                    if let Err(e) = guard.read() {
                        if !matches!(e, wayland_client::backend::WaylandError::Io(ref io_err) if io_err.kind() == std::io::ErrorKind::WouldBlock)
                        {
                            return Err(format!("Wayland connection closed: {e}"));
                        }
                    }
                } else {
                    drop(guard);
                }
            }
        }

        event_queue
            .dispatch_pending(&mut app)
            .map_err(|e| format!("Wayland dispatch failed: {e}"))?;
    }

    app.destroy_all_outputs();
    let _ = conn.flush();
    Ok(())
}
