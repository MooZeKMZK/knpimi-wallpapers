use crate::config::CoreConfig;
use glow::{
    HasContext, NativeProgram, NativeTexture, NativeVertexArray, PixelPackData, PixelUnpackData,
    UniformLocation,
};
use image::ImageFormat;

const GLES300_VERT_SRC: &str = include_str!("../shaders/gles300/swirl.vert");
const GLES300_FRAG_SRC: &str = include_str!("../shaders/gles300/swirl.frag");
const GL330_VERT_SRC: &str = include_str!("../shaders/gl330/swirl.vert");
const GL330_FRAG_SRC: &str = include_str!("../shaders/gl330/swirl.frag");
const ATLAS_PNG: &[u8] = include_bytes!("../../../assets/logo_atlas.png");

const LOOP_PERIOD_SEC: f32 = 360.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShaderProfile {
    Gles300,
    Gl330,
}

impl ShaderProfile {
    pub fn platform_default() -> Self {
        #[cfg(target_os = "windows")]
        {
            Self::Gl330
        }
        #[cfg(not(target_os = "windows"))]
        {
            Self::Gles300
        }
    }

    pub fn sources(self) -> (&'static str, &'static str) {
        match self {
            Self::Gles300 => (GLES300_VERT_SRC, GLES300_FRAG_SRC),
            Self::Gl330 => (GL330_VERT_SRC, GL330_FRAG_SRC),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct RenderParams {
    pub width: u32,
    pub height: u32,
    pub elapsed: f32,
    pub color_from: [f32; 3],
    pub color_to: [f32; 3],
    pub shape: i32,
    pub pixel_size: f32,
    pub max_dim: f32,
    pub pointer: [f32; 2],
    pub orb_alpha: f32,
    pub logo_slot: i32,
    pub logo_position: i32,
    pub logo_scale: f32,
    pub logo_opacity: f32,
    pub logo_pixelated: bool,
}

impl RenderParams {
    pub fn from_config(
        config: &CoreConfig,
        width: u32,
        height: u32,
        elapsed: f32,
        pointer: Option<(f32, f32, f32)>,
    ) -> Self {
        let (color_from, color_to) = config.resolve_colors();
        let wrapped_elapsed = if elapsed.is_finite() {
            elapsed.rem_euclid(LOOP_PERIOD_SEC)
        } else {
            0.0
        };
        let (pointer_xy, orb_alpha) = if config.orb_enabled {
            let (px, py, alpha) = pointer.unwrap_or((0.5, 0.5, 0.0));
            let px = if px.is_finite() {
                px.clamp(0.0, 1.0)
            } else {
                0.5
            };
            let py = if py.is_finite() {
                py.clamp(0.0, 1.0)
            } else {
                0.5
            };
            let alpha = if alpha.is_finite() {
                alpha.clamp(0.0, 1.0)
            } else {
                0.0
            };
            ([px, py], alpha)
        } else {
            ([0.5, 0.5], 0.0)
        };

        Self {
            width,
            height,
            elapsed: wrapped_elapsed,
            color_from,
            color_to,
            shape: config.shape.as_uniform(),
            pixel_size: config.pixel_size as f32,
            max_dim: config.max_dim as f32,
            pointer: pointer_xy,
            orb_alpha,
            logo_slot: config.resolve_logo_slot(width, height),
            logo_position: config.logo_position.as_uniform(),
            logo_scale: config.logo_scale,
            logo_opacity: config.logo_opacity,
            logo_pixelated: config.logo_pixelated,
        }
    }
}

struct Uniforms {
    resolution: Option<UniformLocation>,
    time: Option<UniformLocation>,
    color_from: Option<UniformLocation>,
    color_to: Option<UniformLocation>,
    shape: Option<UniformLocation>,
    pixel_size: Option<UniformLocation>,
    max_dim: Option<UniformLocation>,
    pointer: Option<UniformLocation>,
    orb_alpha: Option<UniformLocation>,
    logo_atlas: Option<UniformLocation>,
    logo_slot: Option<UniformLocation>,
    logo_position: Option<UniformLocation>,
    logo_scale: Option<UniformLocation>,
    logo_opacity: Option<UniformLocation>,
    logo_pixelated: Option<UniformLocation>,
}

pub struct GlRenderer {
    gl: glow::Context,
    program: NativeProgram,
    vao: NativeVertexArray,
    atlas_tex: NativeTexture,
    uniforms: Uniforms,
}

unsafe fn compile_shader(
    gl: &glow::Context,
    shader_type: u32,
    source: &str,
    label: &str,
) -> Result<glow::NativeShader, String> {
    let shader = gl
        .create_shader(shader_type)
        .map_err(|e| format!("failed to create {label} shader: {e}"))?;
    gl.shader_source(shader, source);
    gl.compile_shader(shader);
    if !gl.get_shader_compile_status(shader) {
        let log = gl.get_shader_info_log(shader);
        gl.delete_shader(shader);
        return Err(format!("{label} shader compile failed:\n{log}"));
    }
    Ok(shader)
}

unsafe fn upload_logo_atlas(gl: &glow::Context) -> Result<NativeTexture, String> {
    let img = image::load_from_memory_with_format(ATLAS_PNG, ImageFormat::Png)
        .map_err(|e| format!("failed to decode embedded logo_atlas.png: {e}"))?
        .to_rgba8();
    let (width, height) = img.dimensions();
    let alpha_plane: Vec<u8> = img.pixels().map(|px| px.0[3]).collect();

    let tex = gl
        .create_texture()
        .map_err(|e| format!("failed to create logo atlas texture: {e}"))?;
    gl.active_texture(glow::TEXTURE0);
    gl.bind_texture(glow::TEXTURE_2D, Some(tex));
    gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
    gl.tex_image_2d(
        glow::TEXTURE_2D,
        0,
        glow::R8 as i32,
        width as i32,
        height as i32,
        0,
        glow::RED,
        glow::UNSIGNED_BYTE,
        PixelUnpackData::Slice(Some(&alpha_plane)),
    );
    gl.tex_parameter_i32(
        glow::TEXTURE_2D,
        glow::TEXTURE_WRAP_S,
        glow::CLAMP_TO_EDGE as i32,
    );
    gl.tex_parameter_i32(
        glow::TEXTURE_2D,
        glow::TEXTURE_WRAP_T,
        glow::CLAMP_TO_EDGE as i32,
    );
    gl.tex_parameter_i32(
        glow::TEXTURE_2D,
        glow::TEXTURE_MIN_FILTER,
        glow::LINEAR_MIPMAP_LINEAR as i32,
    );
    gl.tex_parameter_i32(
        glow::TEXTURE_2D,
        glow::TEXTURE_MAG_FILTER,
        glow::LINEAR as i32,
    );
    gl.generate_mipmap(glow::TEXTURE_2D);

    let err = gl.get_error();
    if err != glow::NO_ERROR {
        gl.delete_texture(tex);
        return Err(format!("OpenGL error uploading GL_R8 logo atlas: 0x{err:x}"));
    }
    Ok(tex)
}

impl GlRenderer {
    pub fn new(gl: glow::Context) -> Result<Self, String> {
        Self::new_with_profile(gl, ShaderProfile::platform_default())
    }

    pub fn new_with_profile(gl: glow::Context, profile: ShaderProfile) -> Result<Self, String> {
        let (vert_src, frag_src) = profile.sources();
        unsafe {
            // Drain any stale GL errors before initialization.
            while gl.get_error() != glow::NO_ERROR {}

            let vert = compile_shader(&gl, glow::VERTEX_SHADER, vert_src, "vertex")?;
            let frag = match compile_shader(&gl, glow::FRAGMENT_SHADER, frag_src, "fragment") {
                Ok(s) => s,
                Err(err) => {
                    gl.delete_shader(vert);
                    return Err(err);
                }
            };

            let program = match gl.create_program() {
                Ok(p) => p,
                Err(err) => {
                    gl.delete_shader(vert);
                    gl.delete_shader(frag);
                    return Err(format!("failed to create GL program: {err}"));
                }
            };
            gl.attach_shader(program, vert);
            gl.attach_shader(program, frag);
            gl.link_program(program);
            gl.detach_shader(program, vert);
            gl.detach_shader(program, frag);
            gl.delete_shader(vert);
            gl.delete_shader(frag);

            if !gl.get_program_link_status(program) {
                let log = gl.get_program_info_log(program);
                gl.delete_program(program);
                return Err(format!("shader program link failed:\n{log}"));
            }

            let vao = match gl.create_vertex_array() {
                Ok(v) => v,
                Err(err) => {
                    gl.delete_program(program);
                    return Err(format!("failed to create VAO: {err}"));
                }
            };

            let atlas_tex = match upload_logo_atlas(&gl) {
                Ok(t) => t,
                Err(err) => {
                    gl.delete_vertex_array(vao);
                    gl.delete_program(program);
                    return Err(err);
                }
            };

            let uniforms = Uniforms {
                resolution: gl.get_uniform_location(program, "u_resolution"),
                time: gl.get_uniform_location(program, "u_time"),
                color_from: gl.get_uniform_location(program, "u_color_from"),
                color_to: gl.get_uniform_location(program, "u_color_to"),
                shape: gl.get_uniform_location(program, "u_shape"),
                pixel_size: gl.get_uniform_location(program, "u_pixel_size"),
                max_dim: gl.get_uniform_location(program, "u_max_dim"),
                pointer: gl.get_uniform_location(program, "u_pointer"),
                orb_alpha: gl.get_uniform_location(program, "u_orb_alpha"),
                logo_atlas: gl.get_uniform_location(program, "u_logo_atlas"),
                logo_slot: gl.get_uniform_location(program, "u_logo_slot"),
                logo_position: gl.get_uniform_location(program, "u_logo_position"),
                logo_scale: gl.get_uniform_location(program, "u_logo_scale"),
                logo_opacity: gl.get_uniform_location(program, "u_logo_opacity"),
                logo_pixelated: gl.get_uniform_location(program, "u_logo_pixelated"),
            };

            gl.use_program(Some(program));
            gl.uniform_1_i32(uniforms.logo_atlas.as_ref(), 0);

            Ok(Self {
                gl,
                program,
                vao,
                atlas_tex,
                uniforms,
            })
        }
    }

    pub fn gl(&self) -> &glow::Context {
        &self.gl
    }

    /// Renders a single fullscreen frame. Safely no-ops on zero-sized viewports.
    pub fn render(&self, params: &RenderParams) {
        if params.width == 0 || params.height == 0 {
            return;
        }

        unsafe {
            self.gl
                .viewport(0, 0, params.width as i32, params.height as i32);
            self.gl.disable(glow::DEPTH_TEST);
            self.gl.disable(glow::BLEND);
            self.gl.disable(glow::CULL_FACE);

            self.gl.use_program(Some(self.program));
            self.gl.active_texture(glow::TEXTURE0);
            self.gl
                .bind_texture(glow::TEXTURE_2D, Some(self.atlas_tex));

            self.gl.uniform_2_f32(
                self.uniforms.resolution.as_ref(),
                params.width as f32,
                params.height as f32,
            );
            self.gl
                .uniform_1_f32(self.uniforms.time.as_ref(), params.elapsed);
            self.gl.uniform_3_f32(
                self.uniforms.color_from.as_ref(),
                params.color_from[0],
                params.color_from[1],
                params.color_from[2],
            );
            self.gl.uniform_3_f32(
                self.uniforms.color_to.as_ref(),
                params.color_to[0],
                params.color_to[1],
                params.color_to[2],
            );
            self.gl
                .uniform_1_i32(self.uniforms.shape.as_ref(), params.shape);
            self.gl
                .uniform_1_f32(self.uniforms.pixel_size.as_ref(), params.pixel_size);
            self.gl
                .uniform_1_f32(self.uniforms.max_dim.as_ref(), params.max_dim);
            self.gl.uniform_2_f32(
                self.uniforms.pointer.as_ref(),
                params.pointer[0],
                params.pointer[1],
            );
            self.gl
                .uniform_1_f32(self.uniforms.orb_alpha.as_ref(), params.orb_alpha);
            self.gl
                .uniform_1_i32(self.uniforms.logo_slot.as_ref(), params.logo_slot);
            self.gl
                .uniform_1_i32(self.uniforms.logo_position.as_ref(), params.logo_position);
            self.gl
                .uniform_1_f32(self.uniforms.logo_scale.as_ref(), params.logo_scale);
            self.gl
                .uniform_1_f32(self.uniforms.logo_opacity.as_ref(), params.logo_opacity);
            self.gl.uniform_1_i32(
                self.uniforms.logo_pixelated.as_ref(),
                i32::from(params.logo_pixelated),
            );

            self.gl.bind_vertex_array(Some(self.vao));
            self.gl.draw_arrays(glow::TRIANGLES, 0, 3);
        }
    }

    /// Reads the currently bound framebuffer and flips OpenGL's bottom-up rows into top-down RGBA8.
    pub fn read_rgba_top_down(&self, width: u32, height: u32) -> Vec<u8> {
        if width == 0 || height == 0 {
            return Vec::new();
        }
        let row_bytes = (width as usize) * 4;
        let total_bytes = row_bytes * (height as usize);
        let mut bottom_up = vec![0u8; total_bytes];

        unsafe {
            self.gl.pixel_store_i32(glow::PACK_ALIGNMENT, 1);
            self.gl.read_pixels(
                0,
                0,
                width as i32,
                height as i32,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                PixelPackData::Slice(Some(&mut bottom_up)),
            );
        }

        let mut top_down = vec![0u8; total_bytes];
        let h = height as usize;
        for y in 0..h {
            let src_start = (h - 1 - y) * row_bytes;
            let dst_start = y * row_bytes;
            top_down[dst_start..dst_start + row_bytes]
                .copy_from_slice(&bottom_up[src_start..src_start + row_bytes]);
        }
        top_down
    }
}

impl Drop for GlRenderer {
    fn drop(&mut self) {
        unsafe {
            self.gl.delete_texture(self.atlas_tex);
            self.gl.delete_vertex_array(self.vao);
            self.gl.delete_program(self.program);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_shader_profiles_embed_expected_headers() {
        let (es_vert, es_frag) = ShaderProfile::Gles300.sources();
        assert!(
            es_vert.contains("#version 300 es"),
            "gles300 vertex shader missing #version 300 es"
        );
        assert!(
            es_vert.contains("precision highp"),
            "gles300 vertex shader missing precision highp"
        );
        assert!(
            es_frag.contains("#version 300 es"),
            "gles300 fragment shader missing #version 300 es"
        );
        assert!(
            es_frag.contains("precision highp"),
            "gles300 fragment shader missing precision highp"
        );

        let (gl_vert, gl_frag) = ShaderProfile::Gl330.sources();
        assert!(
            gl_vert.contains("#version 330 core"),
            "gl330 vertex shader missing #version 330 core"
        );
        assert!(
            !gl_vert.contains("precision highp"),
            "gl330 vertex shader must not contain precision highp"
        );
        assert!(
            gl_frag.contains("#version 330 core"),
            "gl330 fragment shader missing #version 330 core"
        );
        assert!(
            !gl_frag.contains("precision highp"),
            "gl330 fragment shader must not contain precision highp"
        );
    }
}
