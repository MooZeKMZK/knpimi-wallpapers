use glow::{HasContext, PixelUnpackData};
use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ImageFormat, RgbaImage};
use khronos_egl as egl;
use std::fs::{self, File};
use std::io::BufWriter;
use std::path::Path;
use std::sync::Mutex;
use swirl_core::config::CoreConfig;
use swirl_core::gl_renderer::{GlRenderer, RenderParams};

const EGL_PLATFORM_SURFACELESS_MESA: egl::Enum = 0x31DD;

/// Mesa returns the same process-wide `EGLDisplay` handle for `EGL_PLATFORM_SURFACELESS_MESA`,
/// so concurrent `eglTerminate` calls across test threads must be serialized.
static HEADLESS_EGL_LOCK: Mutex<()> = Mutex::new(());

type EglInstance = egl::DynamicInstance<egl::EGL1_5>;

struct HeadlessEglGuard {
    egl: EglInstance,
    display: egl::Display,
    context: egl::Context,
    surface: Option<egl::Surface>,
}

impl HeadlessEglGuard {
    fn create() -> Result<Self, String> {
        let egl = unsafe {
            EglInstance::load_required()
                .or_else(|_| EglInstance::load_required_from_filename("libEGL.so.1"))
                .map_err(|e| format!("failed to load libEGL: {e}"))?
        };

        let display = unsafe {
            egl.get_platform_display(
                EGL_PLATFORM_SURFACELESS_MESA,
                egl::DEFAULT_DISPLAY,
                &[egl::ATTRIB_NONE],
            )
            .ok()
            .or_else(|| egl.get_display(egl::DEFAULT_DISPLAY))
            .ok_or_else(|| "failed to acquire headless EGL display".to_string())?
        };

        egl.initialize(display)
            .map_err(|e| format!("eglInitialize failed: {e}"))?;

        if let Err(e) = egl.bind_api(egl::OPENGL_ES_API) {
            let _ = egl.terminate(display);
            return Err(format!("eglBindAPI(OPENGL_ES_API) failed: {e}"));
        }

        let pbuffer_attribs = [
            egl::RENDERABLE_TYPE,
            egl::OPENGL_ES3_BIT,
            egl::SURFACE_TYPE,
            egl::PBUFFER_BIT,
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
        let minimal_attribs = [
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

        let config = match egl
            .choose_first_config(display, &pbuffer_attribs)
            .ok()
            .flatten()
            .or_else(|| {
                egl.choose_first_config(display, &minimal_attribs)
                    .ok()
                    .flatten()
            }) {
            Some(c) => c,
            None => {
                let _ = egl.terminate(display);
                return Err("no GLES 3.0 EGLConfig available for headless rendering".to_string());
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
            Ok(ctx) => ctx,
            Err(e) => {
                let _ = egl.terminate(display);
                return Err(format!("eglCreateContext(GLES 3.0) failed: {e}"));
            }
        };

        // Prefer surfaceless context (EGL_KHR_surfaceless_context), falling back to a 1x1 pbuffer.
        let surface = if egl.make_current(display, None, None, Some(context)).is_ok() {
            None
        } else {
            let pbuf_dims = [egl::WIDTH, 1, egl::HEIGHT, 1, egl::NONE];
            let surf = match egl.create_pbuffer_surface(display, config, &pbuf_dims) {
                Ok(s) => s,
                Err(e) => {
                    let _ = egl.destroy_context(display, context);
                    let _ = egl.terminate(display);
                    return Err(format!(
                        "surfaceless make_current failed and pbuffer creation failed: {e}"
                    ));
                }
            };
            if let Err(e) = egl.make_current(display, Some(surf), Some(surf), Some(context)) {
                let _ = egl.destroy_surface(display, surf);
                let _ = egl.destroy_context(display, context);
                let _ = egl.terminate(display);
                return Err(format!("eglMakeCurrent(pbuffer) failed: {e}"));
            }
            Some(surf)
        };

        Ok(Self {
            egl,
            display,
            context,
            surface,
        })
    }

    fn load_gl(&self) -> glow::Context {
        unsafe {
            glow::Context::from_loader_function(|name| {
                self.egl
                    .get_proc_address(name)
                    .map_or(std::ptr::null(), |p| p as *const _)
            })
        }
    }
}

impl Drop for HeadlessEglGuard {
    fn drop(&mut self) {
        let _ = self.egl.make_current(self.display, None, None, None);
        if let Some(surface) = self.surface {
            let _ = self.egl.destroy_surface(self.display, surface);
        }
        let _ = self.egl.destroy_context(self.display, self.context);
        let _ = self.egl.terminate(self.display);
    }
}

/// Renders a single frame offscreen using a headless EGL/GLES 3.0 context and returns top-down RGBA8.
/// Returns an empty vector safely when `width == 0 || height == 0`.
pub fn render_offscreen_rgba(
    config: &CoreConfig,
    width: u32,
    height: u32,
    elapsed: f32,
    pointer: Option<(f32, f32, f32)>,
) -> Result<Vec<u8>, String> {
    if width == 0 || height == 0 {
        return Ok(Vec::new());
    }

    let _lock = HEADLESS_EGL_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());

    let egl_guard = HeadlessEglGuard::create()?;
    let gl = egl_guard.load_gl();
    let renderer = GlRenderer::new(gl)?;

    let params = RenderParams::from_config(config, width, height, elapsed, pointer);

    let pixels = unsafe {
        let gl = renderer.gl();
        let fbo = gl
            .create_framebuffer()
            .map_err(|e| format!("failed to create offscreen FBO: {e}"))?;
        let color_tex = match gl.create_texture() {
            Ok(t) => t,
            Err(e) => {
                gl.delete_framebuffer(fbo);
                return Err(format!("failed to create FBO color texture: {e}"));
            }
        };

        gl.bind_texture(glow::TEXTURE_2D, Some(color_tex));
        gl.tex_image_2d(
            glow::TEXTURE_2D,
            0,
            glow::RGBA8 as i32,
            width as i32,
            height as i32,
            0,
            glow::RGBA,
            glow::UNSIGNED_BYTE,
            PixelUnpackData::Slice(None),
        );
        gl.tex_parameter_i32(
            glow::TEXTURE_2D,
            glow::TEXTURE_MIN_FILTER,
            glow::NEAREST as i32,
        );
        gl.tex_parameter_i32(
            glow::TEXTURE_2D,
            glow::TEXTURE_MAG_FILTER,
            glow::NEAREST as i32,
        );

        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
        gl.framebuffer_texture_2d(
            glow::FRAMEBUFFER,
            glow::COLOR_ATTACHMENT0,
            glow::TEXTURE_2D,
            Some(color_tex),
            0,
        );

        let status = gl.check_framebuffer_status(glow::FRAMEBUFFER);
        if status != glow::FRAMEBUFFER_COMPLETE {
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            gl.delete_texture(color_tex);
            gl.delete_framebuffer(fbo);
            return Err(format!("offscreen FBO incomplete: status 0x{status:x}"));
        }

        renderer.render(&params);
        gl.finish();
        let rgba = renderer.read_rgba_top_down(width, height);

        gl.bind_framebuffer(glow::FRAMEBUFFER, None);
        gl.delete_texture(color_tex);
        gl.delete_framebuffer(fbo);
        rgba
    };

    drop(renderer);
    drop(egl_guard);
    Ok(pixels)
}

/// Renders a single frame offscreen and saves it as PNG or JPEG (inferred from extension).
pub fn render_frame_to_file(
    config: &CoreConfig,
    width: u32,
    height: u32,
    elapsed: f32,
    out_path: &Path,
) -> Result<(), String> {
    if width == 0 || height == 0 {
        return Err("cannot render a frame with zero width or height".to_string());
    }

    let rgba = render_offscreen_rgba(config, width, height, elapsed, None)?;
    let img = RgbaImage::from_raw(width, height, rgba)
        .ok_or_else(|| "internal error: RGBA buffer size mismatch".to_string())?;

    if let Some(parent) = out_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| {
                format!(
                    "failed to create parent directory `{}`: {e}",
                    parent.display()
                )
            })?;
        }
    }

    let is_jpeg = out_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|ext| ext.eq_ignore_ascii_case("jpg") || ext.eq_ignore_ascii_case("jpeg"))
        .unwrap_or(false);

    if is_jpeg {
        let rgb = DynamicImage::ImageRgba8(img).to_rgb8();
        let file = File::create(out_path)
            .map_err(|e| format!("failed to create `{}`: {e}", out_path.display()))?;
        let mut writer = BufWriter::new(file);
        let encoder = JpegEncoder::new_with_quality(&mut writer, 92);
        rgb.write_with_encoder(encoder)
            .map_err(|e| format!("failed to encode JPEG `{}`: {e}", out_path.display()))?;
    } else {
        img.save_with_format(out_path, ImageFormat::Png)
            .map_err(|e| format!("failed to save PNG `{}`: {e}", out_path.display()))?;
    }

    Ok(())
}
