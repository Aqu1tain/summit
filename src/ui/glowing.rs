//! Adds the light that spreads around what glows. As the game does, what is on screen
//! is blurred and added to itself, where a mask says so.

use std::cell::RefCell;
use std::sync::Arc;

use eframe::egui::{PaintCallback, PaintCallbackInfo, Painter, Rect};
use eframe::egui_glow::{self, CallbackFn};
use eframe::glow::{self, HasContext};
use log::warn;

use crate::app::camera::Camera;
use crate::map::weather::Quad;
use crate::ui::blend::{self, Blended};

/// The screen of the game.
const WIDTH: i32 = 320;
const HEIGHT: i32 = 180;

const VERTEX: &str = r#"
    uniform vec4 u_from;
    IN vec2 a_at;
    OUT vec2 v_from; OUT vec2 v_at;
    void main() {
        gl_Position = vec4(2.0 * a_at - 1.0, 0.0, 1.0);
        v_from = u_from.xy + a_at * u_from.zw;
        v_at = a_at;
    }
"#;

const BLUR: &str = r#"
    uniform sampler2D u_image;
    uniform vec2 u_step;
    VARYING vec2 v_from; VARYING vec2 v_at;
    void main() {
        vec3 sum = TEXTURE(u_image, v_from).rgb * 0.16;
        sum += (TEXTURE(u_image, v_from + u_step).rgb + TEXTURE(u_image, v_from - u_step).rgb) * 0.15;
        sum += (TEXTURE(u_image, v_from + 2.0 * u_step).rgb + TEXTURE(u_image, v_from - 2.0 * u_step).rgb) * 0.12;
        sum += (TEXTURE(u_image, v_from + 3.0 * u_step).rgb + TEXTURE(u_image, v_from - 3.0 * u_step).rgb) * 0.09;
        sum += (TEXTURE(u_image, v_from + 4.0 * u_step).rgb + TEXTURE(u_image, v_from - 4.0 * u_step).rgb) * 0.05;
        COLOR = vec4(sum, 1.0);
    }
"#;

const MERGE: &str = r#"
    uniform sampler2D u_image;
    uniform sampler2D u_mask;
    uniform float u_strength;
    VARYING vec2 v_from; VARYING vec2 v_at;
    void main() {
        COLOR = vec4(TEXTURE(u_image, v_from).rgb * TEXTURE(u_mask, v_at).a * u_strength, 0.0);
    }
"#;

pub struct Glowing {
    mask: Blended,
    view: Rect,
    strength: f32,
}

impl Glowing {
    /// Only the transparency of the mask counts.
    pub fn new(mask: &[Quad], view: Rect, strength: f32) -> Self {
        let mut drawn = Blended::default();
        drawn.quads(mask, &Camera::still(view.min, 1.0));
        Self { mask: drawn, view, strength }
    }

    pub fn paint(self, painter: &Painter, camera: &Camera) {
        let area = camera.rect_to_screen(self.view);
        let rect = area.intersect(painter.clip_rect());
        if !rect.is_positive() {
            return;
        }
        let draw = move |info: PaintCallbackInfo, gl: &egui_glow::Painter| {
            LAYERS.with(|layers| {
                let mut layers = layers.borrow_mut();
                let layers = layers.get_or_insert_with(|| unsafe {
                    Layers::new(gl.gl()).map_err(|e| warn!("Nothing glows: {e}")).ok()
                });
                if let Some(layers) = layers {
                    layers.draw(&self, area, &info, gl);
                }
            });
        };
        painter.add(PaintCallback { rect, callback: Arc::new(CallbackFn::new(draw)) });
    }
}

thread_local! {
    /// Made on the first drawing, or `None` inside when the graphics card cannot.
    static LAYERS: RefCell<Option<Option<Layers>>> = const { RefCell::new(None) };
}

struct Layers {
    blur: glow::Program,
    merge: glow::Program,
    corners: glow::Buffer,
    array: Option<glow::VertexArray>,
    screen: glow::Texture,
    /// Mask, then both steps of the blur, each with what draws in it.
    small: [(glow::Framebuffer, glow::Texture); 3],
}

impl Layers {
    unsafe fn new(gl: &glow::Context) -> Result<Self, String> {
        let modern = blend::is_modern(gl);
        let corners = gl.create_buffer()?;
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(corners));
        let square = [0.0_f32, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 1.0].map(f32::to_ne_bytes).concat();
        gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, &square, glow::STATIC_DRAW);
        Ok(Self {
            blur: blend::link(gl, modern, VERTEX, BLUR)?,
            merge: blend::link(gl, modern, VERTEX, MERGE)?,
            corners,
            array: if modern { Some(gl.create_vertex_array()?) } else { None },
            screen: smooth_texture(gl)?,
            small: [small_layer(gl)?, small_layer(gl)?, small_layer(gl)?],
        })
    }

    fn draw(&self, glowing: &Glowing, area: Rect, info: &PaintCallbackInfo, painter: &egui_glow::Painter) {
        let gl = painter.gl();
        let [wide, tall] = info.screen_size_px.map(|side| side as i32);
        let scale = info.pixels_per_point;
        let [left, top, right, bottom] =
            [area.min.x, area.min.y, area.max.x, area.max.y].map(|side| (side * scale).round() as i32);
        let (x0, x1) = (left.max(0), right.min(wide));
        let (y0, y1) = (top.max(0), bottom.min(tall));
        let (width, height) = ((x1 - x0) as f32, (y1 - y0) as f32);
        // Part of the copy each corner of the view falls on, counted from the bottom.
        let whole = [
            (left - x0) as f32 / width,
            (y1 - bottom) as f32 / height,
            (right - left) as f32 / width,
            (bottom - top) as f32 / height,
        ];
        let [mask, first, second] = self.small;
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, painter.intermediate_fbo());
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(self.screen));
            gl.copy_tex_image_2d(glow::TEXTURE_2D, 0, glow::RGB, x0, tall - y1, x1 - x0, y1 - y0, 0);

            gl.disable(glow::SCISSOR_TEST);
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(mask.0));
            gl.clear_color(0.0, 0.0, 0.0, 0.0);
            gl.clear(glow::COLOR_BUFFER_BIT);
            let (size, points) = ([WIDTH as usize, HEIGHT as usize], [WIDTH as f32, HEIGHT as f32]);
            blend::draw(&glowing.mask, size, points, painter);

            gl.disable(glow::BLEND);
            gl.viewport(0, 0, WIDTH, HEIGHT);
            gl.use_program(Some(self.blur));
            let along = [whole[2] / WIDTH as f32, 0.0];
            self.pass(gl, self.blur, first.0, self.screen, whole, along);
            let down = [0.0, 1.0 / HEIGHT as f32];
            self.pass(gl, self.blur, second.0, first.1, [0.0, 0.0, 1.0, 1.0], down);

            gl.bind_framebuffer(glow::FRAMEBUFFER, painter.intermediate_fbo());
            gl.enable(glow::SCISSOR_TEST);
            gl.enable(glow::BLEND);
            gl.blend_func(glow::ONE, glow::ONE);
            gl.viewport(left, tall - bottom, right - left, bottom - top);
            gl.use_program(Some(self.merge));
            gl.active_texture(glow::TEXTURE1);
            gl.bind_texture(glow::TEXTURE_2D, Some(mask.1));
            gl.active_texture(glow::TEXTURE0);
            gl.uniform_1_i32(gl.get_uniform_location(self.merge, "u_mask").as_ref(), 1);
            let strength = gl.get_uniform_location(self.merge, "u_strength");
            gl.uniform_1_f32(strength.as_ref(), glowing.strength);
            self.square(gl, self.merge, second.1, [0.0, 0.0, 1.0, 1.0]);
        }
    }

    unsafe fn pass(
        &self,
        gl: &glow::Context,
        program: glow::Program,
        into: glow::Framebuffer,
        image: glow::Texture,
        from: [f32; 4],
        step: [f32; 2],
    ) {
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(into));
        let place = gl.get_uniform_location(program, "u_step");
        gl.uniform_2_f32(place.as_ref(), step[0], step[1]);
        self.square(gl, program, image, from);
    }

    /// Fills what is being drawn in with a part of an image.
    unsafe fn square(&self, gl: &glow::Context, program: glow::Program, image: glow::Texture, from: [f32; 4]) {
        gl.bind_texture(glow::TEXTURE_2D, Some(image));
        gl.uniform_1_i32(gl.get_uniform_location(program, "u_image").as_ref(), 0);
        let place = gl.get_uniform_location(program, "u_from");
        gl.uniform_4_f32(place.as_ref(), from[0], from[1], from[2], from[3]);
        if self.array.is_some() {
            gl.bind_vertex_array(self.array);
        }
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.corners));
        if let Some(at) = gl.get_attrib_location(program, "a_at") {
            gl.enable_vertex_attrib_array(at);
            gl.vertex_attrib_pointer_f32(at, 2, glow::FLOAT, false, 8, 0);
            gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
            gl.disable_vertex_attrib_array(at);
        }
        if self.array.is_some() {
            gl.bind_vertex_array(None);
        }
    }
}

unsafe fn smooth_texture(gl: &glow::Context) -> Result<glow::Texture, String> {
    let texture = gl.create_texture()?;
    gl.bind_texture(glow::TEXTURE_2D, Some(texture));
    for (key, value) in [
        (glow::TEXTURE_MIN_FILTER, glow::LINEAR),
        (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
        (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
        (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
    ] {
        gl.tex_parameter_i32(glow::TEXTURE_2D, key, value as i32);
    }
    Ok(texture)
}

unsafe fn small_layer(gl: &glow::Context) -> Result<(glow::Framebuffer, glow::Texture), String> {
    let (target, texture) = (gl.create_framebuffer()?, smooth_texture(gl)?);
    let (format, bytes) = (glow::RGBA, glow::UNSIGNED_BYTE);
    gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, WIDTH, HEIGHT, 0, format, bytes, None);
    gl.bind_framebuffer(glow::FRAMEBUFFER, Some(target));
    let slot = glow::COLOR_ATTACHMENT0;
    gl.framebuffer_texture_2d(glow::FRAMEBUFFER, slot, glow::TEXTURE_2D, Some(texture), 0);
    Ok((target, texture))
}
