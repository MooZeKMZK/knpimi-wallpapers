use crate::monitors::GlViewport;
use glow::{HasContext, NativeFramebuffer, NativeRenderbuffer};
use std::ffi::CString;
use std::mem::{size_of, transmute};
use swirl_core::gl_renderer::{GlRenderer, RenderParams, ShaderProfile};
use windows::core::{s, w, PCSTR, PCWSTR};
use windows::Win32::Foundation::{FreeLibrary, HINSTANCE, HMODULE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{GetDC, ReleaseDC, HDC};
use windows::Win32::Graphics::OpenGL::{
    wglCreateContext, wglDeleteContext, wglGetProcAddress, wglMakeCurrent, ChoosePixelFormat,
    DescribePixelFormat, SetPixelFormat, SwapBuffers, HGLRC, PFD_DOUBLEBUFFER, PFD_DRAW_TO_WINDOW,
    PFD_MAIN_PLANE, PFD_SUPPORT_OPENGL, PFD_TYPE_RGBA, PIXELFORMATDESCRIPTOR,
};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassExW, UnregisterClassW, CS_OWNDC,
    WINDOW_EX_STYLE, WNDCLASSEXW, WS_POPUP,
};

const WGL_DRAW_TO_WINDOW_ARB: i32 = 0x2001;
const WGL_SUPPORT_OPENGL_ARB: i32 = 0x2010;
const WGL_DOUBLE_BUFFER_ARB: i32 = 0x2011;
const WGL_PIXEL_TYPE_ARB: i32 = 0x2013;
const WGL_COLOR_BITS_ARB: i32 = 0x2014;
const WGL_DEPTH_BITS_ARB: i32 = 0x2022;
const WGL_STENCIL_BITS_ARB: i32 = 0x2023;
const WGL_TYPE_RGBA_ARB: i32 = 0x202B;

const WGL_CONTEXT_MAJOR_VERSION_ARB: i32 = 0x2091;
const WGL_CONTEXT_MINOR_VERSION_ARB: i32 = 0x2092;
const WGL_CONTEXT_PROFILE_MASK_ARB: i32 = 0x9126;
const WGL_CONTEXT_CORE_PROFILE_BIT_ARB: i32 = 0x0001;

type WglChoosePixelFormatArbFn =
    unsafe extern "system" fn(HDC, *const i32, *const f32, u32, *mut i32, *mut u32) -> i32;
type WglCreateContextAttribsArbFn =
    unsafe extern "system" fn(HDC, HGLRC, *const i32) -> HGLRC;
type WglSwapIntervalExtFn = unsafe extern "system" fn(i32) -> i32;

struct WglExtensions {
    choose_pixel_format_arb: WglChoosePixelFormatArbFn,
    create_context_attribs_arb: WglCreateContextAttribsArbFn,
    swap_interval_ext: Option<WglSwapIntervalExtFn>,
}

fn is_valid_gl_proc(ptr: *const core::ffi::c_void) -> bool {
    let addr = ptr as usize;
    addr != 0 && addr != 1 && addr != 2 && addr != 3 && addr != usize::MAX
}

fn basic_pfd() -> PIXELFORMATDESCRIPTOR {
    PIXELFORMATDESCRIPTOR {
        nSize: size_of::<PIXELFORMATDESCRIPTOR>() as u16,
        nVersion: 1,
        dwFlags: PFD_DRAW_TO_WINDOW | PFD_SUPPORT_OPENGL | PFD_DOUBLEBUFFER,
        iPixelType: PFD_TYPE_RGBA,
        cColorBits: 32,
        cDepthBits: 0,
        cStencilBits: 0,
        iLayerType: PFD_MAIN_PLANE.0 as u8,
        ..Default::default()
    }
}

fn describe_pixel_format_or_basic(hdc: HDC, pixel_format: i32) -> PIXELFORMATDESCRIPTOR {
    let mut pfd = PIXELFORMATDESCRIPTOR::default();
    let max_idx = unsafe {
        DescribePixelFormat(
            hdc,
            pixel_format,
            size_of::<PIXELFORMATDESCRIPTOR>() as u32,
            Some(&mut pfd),
        )
    };
    if max_idx == 0 {
        basic_pfd()
    } else {
        pfd
    }
}

unsafe extern "system" fn dummy_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

fn load_wgl_extensions() -> Result<WglExtensions, String> {
    let hmodule = unsafe { GetModuleHandleW(PCWSTR::null()) }
        .map_err(|e| format!("GetModuleHandleW failed: {e}"))?;
    let hinstance = HINSTANCE::from(hmodule);
    let class_name = w!("SwirlWglDummyClass");

    let wc = WNDCLASSEXW {
        cbSize: size_of::<WNDCLASSEXW>() as u32,
        style: CS_OWNDC,
        lpfnWndProc: Some(dummy_wnd_proc),
        hInstance: hinstance,
        lpszClassName: class_name,
        ..Default::default()
    };
    if unsafe { RegisterClassExW(&wc) } == 0 {
        return Err("RegisterClassExW failed for WGL dummy window".to_string());
    }

    struct DummyCleanup {
        hwnd: HWND,
        hdc: HDC,
        hglrc: HGLRC,
        hinstance: HINSTANCE,
        class_name: PCWSTR,
    }
    impl Drop for DummyCleanup {
        fn drop(&mut self) {
            unsafe {
                if !self.hglrc.is_invalid() {
                    let _ = wglMakeCurrent(HDC::default(), HGLRC::default());
                    let _ = wglDeleteContext(self.hglrc);
                }
                if !self.hdc.is_invalid() && !self.hwnd.is_invalid() {
                    let _ = ReleaseDC(Some(self.hwnd), self.hdc);
                }
                if !self.hwnd.is_invalid() {
                    let _ = DestroyWindow(self.hwnd);
                }
                let _ = UnregisterClassW(self.class_name, Some(self.hinstance));
            }
        }
    }

    let hwnd = match unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class_name,
            w!("SwirlWglDummy"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(hinstance),
            None,
        )
    } {
        Ok(h) => h,
        Err(err) => {
            unsafe {
                let _ = UnregisterClassW(class_name, Some(hinstance));
            }
            return Err(format!("CreateWindowExW failed for WGL dummy window: {err}"));
        }
    };

    let mut cleanup = DummyCleanup {
        hwnd,
        hdc: HDC::default(),
        hglrc: HGLRC::default(),
        hinstance,
        class_name,
    };

    let hdc = unsafe { GetDC(Some(hwnd)) };
    if hdc.is_invalid() {
        return Err("GetDC failed for WGL dummy window".to_string());
    }
    cleanup.hdc = hdc;

    let pfd = basic_pfd();
    let format = unsafe { ChoosePixelFormat(hdc, &pfd) };
    if format == 0 {
        return Err("ChoosePixelFormat failed for WGL dummy window".to_string());
    }
    let chosen_pfd = describe_pixel_format_or_basic(hdc, format);
    unsafe { SetPixelFormat(hdc, format, &chosen_pfd) }
        .map_err(|e| format!("SetPixelFormat failed for WGL dummy window: {e}"))?;

    let hglrc = unsafe { wglCreateContext(hdc) }
        .map_err(|e| format!("wglCreateContext failed for WGL dummy window: {e}"))?;
    cleanup.hglrc = hglrc;

    unsafe { wglMakeCurrent(hdc, hglrc) }
        .map_err(|e| format!("wglMakeCurrent failed for WGL dummy window: {e}"))?;

    let choose_ptr = unsafe { wglGetProcAddress(s!("wglChoosePixelFormatARB")) }
        .map(|f| f as *const core::ffi::c_void)
        .unwrap_or(std::ptr::null());
    if !is_valid_gl_proc(choose_ptr) {
        return Err("WGL extension wglChoosePixelFormatARB is unavailable".to_string());
    }

    let attribs_ptr = unsafe { wglGetProcAddress(s!("wglCreateContextAttribsARB")) }
        .map(|f| f as *const core::ffi::c_void)
        .unwrap_or(std::ptr::null());
    if !is_valid_gl_proc(attribs_ptr) {
        return Err("WGL extension wglCreateContextAttribsARB is unavailable".to_string());
    }

    let swap_ptr = unsafe { wglGetProcAddress(s!("wglSwapIntervalEXT")) }
        .map(|f| f as *const core::ffi::c_void)
        .unwrap_or(std::ptr::null());
    let swap_interval_ext = if is_valid_gl_proc(swap_ptr) {
        Some(unsafe { transmute::<*const core::ffi::c_void, WglSwapIntervalExtFn>(swap_ptr) })
    } else {
        None
    };

    Ok(WglExtensions {
        choose_pixel_format_arb: unsafe {
            transmute::<*const core::ffi::c_void, WglChoosePixelFormatArbFn>(choose_ptr)
        },
        create_context_attribs_arb: unsafe {
            transmute::<*const core::ffi::c_void, WglCreateContextAttribsArbFn>(attribs_ptr)
        },
        swap_interval_ext,
    })
}

pub struct WglContext {
    hwnd: HWND,
    hdc: HDC,
    hglrc: HGLRC,
    opengl32: HMODULE,
    renderer: Option<GlRenderer>,
}

impl WglContext {
    pub fn new(hwnd: HWND) -> Result<Self, String> {
        let exts = load_wgl_extensions()?;
        let opengl32 = unsafe { LoadLibraryW(w!("opengl32.dll")) }
            .map_err(|e| format!("LoadLibraryW(opengl32.dll) failed: {e}"))?;

        let hdc = unsafe { GetDC(Some(hwnd)) };
        if hdc.is_invalid() {
            unsafe {
                let _ = FreeLibrary(opengl32);
            }
            return Err("GetDC failed for WGL target window".to_string());
        }

        let pixel_attribs: [i32; 15] = [
            WGL_DRAW_TO_WINDOW_ARB,
            1,
            WGL_SUPPORT_OPENGL_ARB,
            1,
            WGL_DOUBLE_BUFFER_ARB,
            1,
            WGL_PIXEL_TYPE_ARB,
            WGL_TYPE_RGBA_ARB,
            WGL_COLOR_BITS_ARB,
            24,
            WGL_DEPTH_BITS_ARB,
            0,
            WGL_STENCIL_BITS_ARB,
            0,
            0,
        ];
        let mut pixel_format: i32 = 0;
        let mut num_formats: u32 = 0;
        let ok = unsafe {
            (exts.choose_pixel_format_arb)(
                hdc,
                pixel_attribs.as_ptr(),
                std::ptr::null(),
                1,
                &mut pixel_format,
                &mut num_formats,
            )
        };
        if ok == 0 || num_formats == 0 {
            unsafe {
                let _ = ReleaseDC(Some(hwnd), hdc);
                let _ = FreeLibrary(opengl32);
            }
            return Err("wglChoosePixelFormatARB found no compatible RGBA pixel format".to_string());
        }

        let pfd = describe_pixel_format_or_basic(hdc, pixel_format);
        if let Err(err) = unsafe { SetPixelFormat(hdc, pixel_format, &pfd) } {
            unsafe {
                let _ = ReleaseDC(Some(hwnd), hdc);
                let _ = FreeLibrary(opengl32);
            }
            return Err(format!("SetPixelFormat failed for target window: {err}"));
        }

        let ctx_attribs: [i32; 7] = [
            WGL_CONTEXT_MAJOR_VERSION_ARB,
            3,
            WGL_CONTEXT_MINOR_VERSION_ARB,
            3,
            WGL_CONTEXT_PROFILE_MASK_ARB,
            WGL_CONTEXT_CORE_PROFILE_BIT_ARB,
            0,
        ];
        let hglrc =
            unsafe { (exts.create_context_attribs_arb)(hdc, HGLRC::default(), ctx_attribs.as_ptr()) };
        if hglrc.is_invalid() {
            unsafe {
                let _ = ReleaseDC(Some(hwnd), hdc);
                let _ = FreeLibrary(opengl32);
            }
            return Err("wglCreateContextAttribsARB failed to create OpenGL 3.3 Core context".to_string());
        }

        if let Err(err) = unsafe { wglMakeCurrent(hdc, hglrc) } {
            unsafe {
                let _ = wglDeleteContext(hglrc);
                let _ = ReleaseDC(Some(hwnd), hdc);
                let _ = FreeLibrary(opengl32);
            }
            return Err(format!("wglMakeCurrent failed for OpenGL 3.3 Core context: {err}"));
        }

        if let Some(swap_interval) = exts.swap_interval_ext {
            unsafe {
                let _ = swap_interval(0);
            }
        }

        let gl = unsafe {
            glow::Context::from_loader_function(|name| {
                let Ok(cname) = CString::new(name) else {
                    return std::ptr::null();
                };
                let pcstr = PCSTR::from_raw(cname.as_ptr().cast());
                if let Some(proc_fn) = wglGetProcAddress(pcstr) {
                    let ptr = proc_fn as *const core::ffi::c_void;
                    if is_valid_gl_proc(ptr) {
                        return ptr;
                    }
                }
                if let Some(proc_fn) = GetProcAddress(opengl32, pcstr) {
                    return proc_fn as *const core::ffi::c_void;
                }
                std::ptr::null()
            })
        };

        let renderer = match GlRenderer::new_with_profile(gl, ShaderProfile::Gl330) {
            Ok(r) => r,
            Err(err) => {
                unsafe {
                    let _ = wglMakeCurrent(HDC::default(), HGLRC::default());
                    let _ = wglDeleteContext(hglrc);
                    let _ = ReleaseDC(Some(hwnd), hdc);
                    let _ = FreeLibrary(opengl32);
                }
                return Err(err);
            }
        };

        Ok(Self {
            hwnd,
            hdc,
            hglrc,
            opengl32,
            renderer: Some(renderer),
        })
    }

    pub fn renderer(&self) -> &GlRenderer {
        self.renderer.as_ref().expect("renderer active until drop")
    }

    pub fn gl(&self) -> &glow::Context {
        self.renderer().gl()
    }

    pub fn swap_buffers(&self) -> Result<(), String> {
        unsafe { SwapBuffers(self.hdc) }.map_err(|e| format!("SwapBuffers failed: {e}"))
    }
}

impl Drop for WglContext {
    fn drop(&mut self) {
        // Drop `GlRenderer` while `self.hglrc` is still current so GL objects are freed cleanly.
        drop(self.renderer.take());
        unsafe {
            let _ = wglMakeCurrent(HDC::default(), HGLRC::default());
            if !self.hglrc.is_invalid() {
                let _ = wglDeleteContext(self.hglrc);
            }
            if !self.hdc.is_invalid() {
                let _ = ReleaseDC(Some(self.hwnd), self.hdc);
            }
            if !self.opengl32.is_invalid() {
                let _ = FreeLibrary(self.opengl32);
            }
        }
    }
}

/// Reusable offscreen FBO used to render each monitor independently via `GlRenderer::render`
/// (which resets `glViewport(0, 0, w, h)`) and blit into its OpenGL bottom-up virtual-desktop
/// rect with `glScissor` enabled.
pub struct MonitorBlitTarget {
    fbo: Option<NativeFramebuffer>,
    rbo: Option<NativeRenderbuffer>,
    width: u32,
    height: u32,
}

impl Default for MonitorBlitTarget {
    fn default() -> Self {
        Self::new()
    }
}

impl MonitorBlitTarget {
    pub fn new() -> Self {
        Self {
            fbo: None,
            rbo: None,
            width: 0,
            height: 0,
        }
    }

    fn ensure_size(&mut self, gl: &glow::Context, width: u32, height: u32) -> Result<(), String> {
        if self.fbo.is_some() && self.rbo.is_some() && self.width >= width && self.height >= height {
            return Ok(());
        }
        let target_w = self.width.max(width);
        let target_h = self.height.max(height);

        unsafe {
            let fbo = match self.fbo {
                Some(existing) => existing,
                None => gl
                    .create_framebuffer()
                    .map_err(|e| format!("create_framebuffer failed: {e}"))?,
            };
            let rbo = match self.rbo {
                Some(existing) => existing,
                None => gl
                    .create_renderbuffer()
                    .map_err(|e| format!("create_renderbuffer failed: {e}"))?,
            };
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
            gl.bind_renderbuffer(glow::RENDERBUFFER, Some(rbo));
            gl.renderbuffer_storage(glow::RENDERBUFFER, glow::RGBA8, target_w as i32, target_h as i32);
            gl.framebuffer_renderbuffer(
                glow::FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::RENDERBUFFER,
                Some(rbo),
            );
            let status = gl.check_framebuffer_status(glow::FRAMEBUFFER);
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            self.fbo = Some(fbo);
            self.rbo = Some(rbo);
            if status != glow::FRAMEBUFFER_COMPLETE {
                return Err(format!("monitor offscreen FBO incomplete: 0x{status:x}"));
            }
        }
        self.width = target_w;
        self.height = target_h;
        Ok(())
    }

    pub fn render_to_viewport(
        &mut self,
        renderer: &GlRenderer,
        vp: GlViewport,
        params: &RenderParams,
        direct_if_origin: bool,
    ) -> Result<(), String> {
        if vp.width == 0 || vp.height == 0 {
            return Ok(());
        }
        let gl = renderer.gl();
        if direct_if_origin && vp.x == 0 && vp.y == 0 {
            unsafe {
                gl.bind_framebuffer(glow::FRAMEBUFFER, None);
                gl.disable(glow::SCISSOR_TEST);
            }
            renderer.render(params);
            return Ok(());
        }

        self.ensure_size(gl, vp.width, vp.height)?;
        let fbo = self.fbo.expect("ensure_size creates FBO");
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
            gl.disable(glow::SCISSOR_TEST);
            renderer.render(params);

            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(fbo));
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, None);
            gl.enable(glow::SCISSOR_TEST);
            gl.scissor(vp.x, vp.y, vp.width as i32, vp.height as i32);
            gl.blit_framebuffer(
                0,
                0,
                vp.width as i32,
                vp.height as i32,
                vp.x,
                vp.y,
                vp.x + vp.width as i32,
                vp.y + vp.height as i32,
                glow::COLOR_BUFFER_BIT,
                glow::NEAREST,
            );
            gl.disable(glow::SCISSOR_TEST);
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
        }
        Ok(())
    }

    pub fn destroy(&mut self, gl: &glow::Context) {
        unsafe {
            if let Some(rbo) = self.rbo.take() {
                gl.delete_renderbuffer(rbo);
            }
            if let Some(fbo) = self.fbo.take() {
                gl.delete_framebuffer(fbo);
            }
        }
        self.width = 0;
        self.height = 0;
    }
}
