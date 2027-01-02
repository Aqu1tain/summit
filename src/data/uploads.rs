//! Sends the large images of the game to the graphics card band by band. macOS keeps a
//! second copy of those sent at once.

use std::io;
use std::sync::{Arc, Mutex};

use eframe::egui::layers::ShapeIdx;
use eframe::egui::{
    Color32, ColorImage, Context, LayerId, PaintCallback, PaintCallbackInfo, Painter, Shape, TextureFilter,
    TextureHandle,
};
use eframe::egui_glow::{self, CallbackFn};
use eframe::glow::{self, HasContext};
use log::warn;

const BAND: usize = 256;

/// An image read from top to bottom.
pub trait Rows {
    fn size(&self) -> [usize; 2];
    /// Bytes of the next rows, four for each pixel.
    fn next(&mut self, rows: usize) -> io::Result<Vec<u8>>;
}

/// An image that waits for the next frame, its texture being blank until then.
#[derive(Clone)]
pub struct Upload {
    texture: TextureHandle,
    /// Where the image goes in a texture that is already there.
    corner: Option<[usize; 2]>,
    image: Arc<Mutex<Option<Box<dyn Rows + Send>>>>,
}

impl Upload {
    pub fn new(ctx: &Context, name: &str, image: impl Rows + Send + 'static) -> (TextureHandle, Self) {
        let blank = ColorImage::new([1, 1], Color32::TRANSPARENT);
        let texture = ctx.load_texture(name, blank, TextureFilter::Nearest);
        let image: Box<dyn Rows + Send> = Box::new(image);
        let image = Arc::new(Mutex::new(Some(image)));
        (texture.clone(), Self { texture, corner: None, image })
    }

    pub fn part(texture: &TextureHandle, corner: [usize; 2], image: impl Rows + Send + 'static) -> Self {
        let image: Box<dyn Rows + Send> = Box::new(image);
        Self { texture: texture.clone(), corner: Some(corner), image: Arc::new(Mutex::new(Some(image))) }
    }

    fn is_done(&self) -> bool {
        self.image.lock().map_or(true, |image| image.is_none())
    }
}

fn behind_all(ctx: &Context) -> Painter {
    let screen = ctx.input().screen_rect();
    Painter::new(ctx.clone(), LayerId::background(), screen)
}

/// Takes the first place of the frame, for images that will only be known at its end.
pub fn reserve(ctx: &Context) -> ShapeIdx {
    behind_all(ctx).add(Shape::Noop)
}

/// Sends what waits, in order. Images are kept until they are sent.
pub fn send(ctx: &Context, place: ShapeIdx, waiting: &mut Vec<Upload>) {
    waiting.retain(|upload| !upload.is_done());
    if waiting.is_empty() {
        return;
    }
    let uploads = waiting.clone();
    let draw = move |_: PaintCallbackInfo, painter: &egui_glow::Painter| {
        for upload in &uploads {
            let texture = painter.texture(upload.texture.id());
            let image = upload.image.lock().ok().and_then(|mut image| image.take());
            let Some((texture, mut image)) = texture.zip(image) else { continue };
            // SAFETY: bands stay within the image, which has the size given to the texture
            // or was given room in it.
            let sent = unsafe { fill(painter.gl(), texture, upload.corner, &mut *image) };
            sent.unwrap_or_else(|problem| warn!("An image of the game is cut: {problem}"));
        }
    };
    let painter = behind_all(ctx);
    let rect = painter.clip_rect();
    painter.set(place, PaintCallback { rect, callback: Arc::new(CallbackFn::new(draw)) });
}

unsafe fn fill(
    gl: &glow::Context,
    texture: glow::Texture,
    corner: Option<[usize; 2]>,
    image: &mut dyn Rows,
) -> io::Result<()> {
    let [width, height] = image.size();
    let (kind, format, bytes) = (glow::TEXTURE_2D, glow::RGBA, glow::UNSIGNED_BYTE);
    let stored = glow::SRGB8_ALPHA8 as i32;
    gl.bind_texture(kind, Some(texture));
    gl.tex_parameter_i32(kind, glow::TEXTURE_MAX_LEVEL, 0);
    gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
    if corner.is_none() {
        gl.tex_image_2d(kind, 0, stored, width as i32, height as i32, 0, format, bytes, None);
    }
    let [left, top_of_image] = corner.unwrap_or_default();
    for top in (0..height).step_by(BAND) {
        let rows = BAND.min(height - top);
        let pixels = image.next(rows)?;
        assert_eq!(pixels.len(), width * rows * 4);
        let data = glow::PixelUnpackData::Slice(&pixels);
        let (x, y) = (left as i32, (top_of_image + top) as i32);
        gl.tex_sub_image_2d(kind, 0, x, y, width as i32, rows as i32, format, bytes, data);
    }
    Ok(())
}
