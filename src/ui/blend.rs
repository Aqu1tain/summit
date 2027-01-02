//! Draws images with the blending of the game. egui mixes colors as light, the game
//! as they are stored, which shows as soon as an image is transparent or adds light.

use std::cell::RefCell;
use std::sync::Arc;

use eframe::egui::{Color32, PaintCallback, PaintCallbackInfo, Painter, Pos2, Rect, TextureId};
use eframe::egui_glow::{self, CallbackFn};
use eframe::glow::{self, HasContext};
use log::warn;

use crate::app::camera::Camera;
use crate::data::celeste_atlas::Image;
use crate::map::weather::Quad;
use crate::ui::paint::Batch;
use crate::ui::picture::Pixels;

const FLOATS: usize = 9;
const ATTRIBUTES: [(&str, i32); 4] = [("a_pos", 2), ("a_uv", 2), ("a_color", 4), ("a_adds", 1)];

const VERTEX: &str = r#"
    uniform vec2 u_screen;
    uniform vec2 u_corner;
    IN vec2 a_pos; IN vec2 a_uv; IN vec4 a_color; IN float a_adds;
    OUT vec2 v_uv; OUT vec4 v_color; OUT float v_adds;
    void main() {
        vec2 at = 2.0 * (a_pos - u_corner) / u_screen - 1.0;
        gl_Position = vec4(at.x, -at.y, 0.0, 1.0);
        v_uv = a_uv;
        v_color = a_color;
        v_adds = a_adds;
    }
"#;

/// Textures are read as light, so they are turned back into what they store.
const FRAGMENT: &str = r#"
    uniform sampler2D u_texture;
    VARYING vec2 v_uv; VARYING vec4 v_color; VARYING float v_adds;
    void main() {
        vec4 texel = TEXTURE(u_texture, v_uv);
        vec3 low = texel.rgb * 12.92;
        vec3 high = 1.055 * pow(texel.rgb, vec3(1.0 / 2.4)) - 0.055;
        vec4 color = v_color * vec4(mix(high, low, vec3(lessThan(texel.rgb, vec3(0.0031308)))), texel.a);
        COLOR = v_adds > 0.5 ? vec4(color.rgb * color.a, 0.0) : color;
    }
"#;

/// Side of the pieces a picture is drawn in.
const PIECE: usize = 2048;

/// Images waiting to be drawn together, from back to front.
#[derive(Default)]
pub struct Blended {
    vertices: Vec<f32>,
    /// Texture of each run of vertices, and where the run ends.
    runs: Vec<(TextureId, usize)>,
}

impl From<Batch> for Blended {
    fn from(batch: Batch) -> Self {
        let mut blended = Self::default();
        for mesh in batch.into_meshes() {
            for &index in &mesh.indices {
                let corner = mesh.vertices[index as usize];
                blended.vertex(corner.pos, corner.uv, corner.color, false);
            }
            blended.runs.push((mesh.texture_id, blended.vertices.len() / FLOATS));
        }
        blended
    }
}

impl Blended {
    /// Colors are multiplied as they are stored. Additive images only bring light.
    pub fn images(&mut self, images: &[Image], adds: bool, camera: &Camera) {
        for image in images {
            let uv = image.uv;
            let uvs = [uv.left_top(), uv.right_top(), uv.right_bottom(), uv.left_bottom()];
            let corners = image.corners.map(|corner| camera.to_screen(corner));
            for i in [0, 1, 2, 0, 2, 3] {
                self.vertex(corners[i], uvs[i], image.tint, adds);
            }
            self.end_run(image.texture_id);
        }
    }

    pub fn quads(&mut self, quads: &[Quad], camera: &Camera) {
        for Quad { image, colors } in quads {
            let uv = image.uv;
            let uvs = [uv.left_top(), uv.right_top(), uv.right_bottom(), uv.left_bottom()];
            let corners = image.corners.map(|corner| camera.to_screen(corner));
            for i in [0, 1, 2, 0, 2, 3] {
                self.vertex(corners[i], uvs[i], colors[i], false);
            }
            self.end_run(image.texture_id);
        }
    }

    /// Takes the vertices added since the last run as part of one with this texture.
    fn end_run(&mut self, texture_id: TextureId) {
        let end = self.vertices.len() / FLOATS;
        match self.runs.last_mut().filter(|(texture, _)| *texture == texture_id) {
            Some(run) => run.1 = end,
            None => self.runs.push((texture_id, end)),
        }
    }

    fn vertex(&mut self, at: Pos2, uv: Pos2, tint: Color32, adds: bool) {
        let color = tint.to_array().map(|channel| f32::from(channel) / 255.0);
        self.vertices.extend([at.x, at.y, uv.x, uv.y]);
        self.vertices.extend(color);
        self.vertices.push(f32::from(u8::from(adds)));
    }

    pub fn paint(self, painter: &Painter, area: Rect) {
        if self.runs.is_empty() || !area.is_positive() {
            return;
        }
        let draw = move |info: PaintCallbackInfo, gl: &egui_glow::Painter| {
            let size = info.screen_size_px.map(|side| side as usize);
            let points = size.map(|side| side as f32 / info.pixels_per_point);
            with_renderer(gl, |renderer| renderer.draw(&self, size, points, [0.0; 2], gl));
        };
        painter.add(PaintCallback { rect: area, callback: Arc::new(CallbackFn::new(draw)) });
    }

    /// Draws in memory instead of on screen, one point per pixel.
    pub fn capture(self, painter: &Painter, size: [usize; 2], pixels: Pixels) {
        let draw = move |_: PaintCallbackInfo, gl: &egui_glow::Painter| {
            let drawn = with_renderer(gl, |renderer| renderer.picture(&self, size, gl));
            if let Ok(mut pixels) = pixels.lock() {
                *pixels = Some(drawn.unwrap_or_else(|| Err("no shader".to_string())));
            }
        };
        let rect = painter.clip_rect();
        painter.add(PaintCallback { rect, callback: Arc::new(CallbackFn::new(draw)) });
    }
}

thread_local! {
    /// Made on the first drawing, or `None` inside when the shaders do not compile.
    static RENDERER: RefCell<Option<Option<Renderer>>> = const { RefCell::new(None) };
}

fn with_renderer<R>(painter: &egui_glow::Painter, draw: impl FnOnce(&Renderer) -> R) -> Option<R> {
    RENDERER.with(|renderer| {
        let mut renderer = renderer.borrow_mut();
        renderer.get_or_insert_with(|| Renderer::new(painter.gl())).as_ref().map(draw)
    })
}

/// Draws now, on whatever is being drawn on.
pub fn draw(layer: &Blended, size: [usize; 2], points: [f32; 2], painter: &egui_glow::Painter) {
    with_renderer(painter, |renderer| renderer.draw(layer, size, points, [0.0; 2], painter));
}

struct Renderer {
    program: glow::Program,
    buffer: glow::Buffer,
    /// Older contexts keep attributes globally instead.
    array: Option<glow::VertexArray>,
}

impl Renderer {
    fn new(gl: &glow::Context) -> Option<Self> {
        unsafe {
            let modern = is_modern(gl);
            let program = link(gl, modern, VERTEX, FRAGMENT).map_err(|e| warn!("Backgrounds are not drawn: {e}")).ok()?;
            let array = if modern { gl.create_vertex_array().ok() } else { None };
            Some(Self { program, buffer: gl.create_buffer().ok()?, array })
        }
    }

    /// Pixels of a picture, drawn piece by piece since it can be larger than any texture.
    fn picture(
        &self,
        layer: &Blended,
        [width, height]: [usize; 2],
        painter: &egui_glow::Painter,
    ) -> Result<Vec<u8>, String> {
        let gl = painter.gl();
        let mut picture = vec![0; width * height * 4];
        let mut piece = vec![0; PIECE * PIECE * 4];
        unsafe {
            let (target, texture) = (gl.create_framebuffer()?, gl.create_texture()?);
            let (kind, side) = (glow::TEXTURE_2D, PIECE as i32);
            gl.bind_texture(kind, Some(texture));
            let (format, bytes) = (glow::RGBA, glow::UNSIGNED_BYTE);
            gl.tex_image_2d(kind, 0, glow::RGBA8 as i32, side, side, 0, format, bytes, None);
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(target));
            let slot = glow::COLOR_ATTACHMENT0;
            gl.framebuffer_texture_2d(glow::FRAMEBUFFER, slot, kind, Some(texture), 0);
            gl.disable(glow::SCISSOR_TEST);
            gl.pixel_store_i32(glow::PACK_ALIGNMENT, 1);

            for top in (0..height).step_by(PIECE) {
                for left in (0..width).step_by(PIECE) {
                    gl.clear_color(0.0, 0.0, 0.0, 0.0);
                    gl.clear(glow::COLOR_BUFFER_BIT);
                    let corner = [left as f32, top as f32];
                    self.draw(layer, [PIECE; 2], [PIECE as f32; 2], corner, painter);
                    let into = glow::PixelPackData::Slice(&mut piece);
                    gl.read_pixels(0, 0, side, side, format, bytes, into);
                    let length = PIECE.min(width - left) * 4;
                    for y in 0..PIECE.min(height - top) {
                        // Rows are read from the bottom.
                        let from = (PIECE - 1 - y) * PIECE * 4;
                        let to = ((top + y) * width + left) * 4;
                        picture[to..to + length].copy_from_slice(&piece[from..from + length]);
                    }
                }
            }
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            gl.delete_framebuffer(target);
            gl.delete_texture(texture);
        }
        Ok(picture)
    }

    /// Draws on `size` pixels showing `points` of the interface from `corner`.
    fn draw(
        &self,
        layer: &Blended,
        [width, height]: [usize; 2],
        points: [f32; 2],
        corner: [f32; 2],
        painter: &egui_glow::Painter,
    ) {
        let gl = painter.gl();
        unsafe {
            let bytes = std::slice::from_raw_parts(
                layer.vertices.as_ptr().cast::<u8>(),
                std::mem::size_of_val(&layer.vertices[..]),
            );
            gl.viewport(0, 0, width as i32, height as i32);
            gl.disable(glow::FRAMEBUFFER_SRGB);
            gl.blend_func(glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
            gl.use_program(Some(self.program));
            let screen = gl.get_uniform_location(self.program, "u_screen");
            gl.uniform_2_f32(screen.as_ref(), points[0], points[1]);
            let from = gl.get_uniform_location(self.program, "u_corner");
            gl.uniform_2_f32(from.as_ref(), corner[0], corner[1]);
            let texture = gl.get_uniform_location(self.program, "u_texture");
            gl.uniform_1_i32(texture.as_ref(), 0);

            if self.array.is_some() {
                gl.bind_vertex_array(self.array);
            }
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.buffer));
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes, glow::STREAM_DRAW);
            let mut offset = 0;
            let mut used = Vec::new();
            for (name, size) in ATTRIBUTES {
                if let Some(location) = gl.get_attrib_location(self.program, name) {
                    let stride = (FLOATS * 4) as i32;
                    gl.enable_vertex_attrib_array(location);
                    gl.vertex_attrib_pointer_f32(location, size, glow::FLOAT, false, stride, offset * 4);
                    used.push(location);
                }
                offset += size;
            }

            let mut start = 0;
            for (texture, end) in &layer.runs {
                if let Some(texture) = painter.texture(*texture) {
                    gl.bind_texture(glow::TEXTURE_2D, Some(texture));
                    gl.draw_arrays(glow::TRIANGLES, start as i32, (end - start) as i32);
                }
                start = *end;
            }
            used.into_iter().for_each(|location| gl.disable_vertex_attrib_array(location));
            if self.array.is_some() {
                gl.bind_vertex_array(None);
            }
        }
    }
}

pub(super) unsafe fn is_modern(gl: &glow::Context) -> bool {
    let version = gl.get_parameter_string(glow::SHADING_LANGUAGE_VERSION);
    !(version.starts_with("1.1") || version.starts_with("1.2"))
}

/// Shaders are written once for old and recent graphics cards.
pub(super) unsafe fn link(
    gl: &glow::Context,
    modern: bool,
    vertex_source: &str,
    fragment_source: &str,
) -> Result<glow::Program, String> {
    let (vertex, fragment) = match modern {
        true => (
            "#version 140\n#define IN in\n#define OUT out\n",
            "#version 140\n#define VARYING in\n#define TEXTURE texture\nout vec4 f_color;\n#define COLOR f_color\n",
        ),
        false => (
            "#version 120\n#define IN attribute\n#define OUT varying\n",
            "#version 120\n#define VARYING varying\n#define TEXTURE texture2D\n#define COLOR gl_FragColor\n",
        ),
    };
    let program = gl.create_program()?;
    let parts = [
        (glow::VERTEX_SHADER, format!("{vertex}{vertex_source}")),
        (glow::FRAGMENT_SHADER, format!("{fragment}{fragment_source}")),
    ];
    for (kind, source) in parts {
        let shader = gl.create_shader(kind)?;
        gl.shader_source(shader, &source);
        gl.compile_shader(shader);
        if !gl.get_shader_compile_status(shader) {
            return Err(gl.get_shader_info_log(shader));
        }
        gl.attach_shader(program, shader);
        gl.delete_shader(shader);
    }
    gl.link_program(program);
    match gl.get_program_link_status(program) {
        true => Ok(program),
        false => Err(gl.get_program_info_log(program)),
    }
}
