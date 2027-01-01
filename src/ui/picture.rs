//! Saves rooms as a picture, one pixel for each pixel of the game unless they are too large.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use eframe::egui::{Color32, Painter, Rect};

use crate::app::camera::Camera;
use crate::app::CelesteMapEditor;
use crate::ui::blend::Blended;
use crate::ui::canvas;
use crate::ui::paint::Batch;

/// Past this many pixels, pictures are made smaller to fit in memory.
const LARGEST: f32 = 120_000_000.0;
const GROUND: Color32 = Color32::from_rgb(20, 20, 22);

pub type Pixels = Arc<Mutex<Option<Result<Vec<u8>, String>>>>;

pub struct Picture {
    path: PathBuf,
    rooms: Vec<usize>,
    size: [usize; 2],
    pixels: Option<Pixels>,
}

impl Picture {
    pub fn new(path: PathBuf, rooms: Vec<usize>) -> Self {
        Self { path, rooms, size: [0, 0], pixels: None }
    }
}

/// Draws the picture asked for, then saves it once the graphics card is done.
pub fn advance(editor: &mut CelesteMapEditor, painter: &Painter) {
    let Some(mut picture) = editor.picture.take() else { return };
    painter.ctx().request_repaint();
    let Some(pixels) = &picture.pixels else {
        match draw(editor, &mut picture, painter) {
            Ok(()) => editor.picture = Some(picture),
            Err(problem) => editor.error = Some(problem),
        }
        return;
    };
    let Some(result) = pixels.lock().ok().and_then(|mut pixels| pixels.take()) else {
        editor.picture = Some(picture);
        return;
    };
    let saved = result.and_then(|pixels| {
        let [width, height] = picture.size.map(|side| side as u32);
        let format = image::ColorType::Rgba8;
        image::save_buffer(&picture.path, &pixels, width, height, format).map_err(|e| e.to_string())
    });
    match saved {
        Ok(()) => editor.tell("Picture saved"),
        Err(problem) => editor.error = Some(format!("Picture not saved: {problem}")),
    }
}

fn draw(editor: &CelesteMapEditor, picture: &mut Picture, painter: &Painter) -> Result<(), String> {
    let rooms = editor.map.iter().flat_map(|map| &map.rooms).enumerate();
    let rooms: Vec<_> =
        rooms.filter(|(i, _)| picture.rooms.contains(i)).map(|(_, room)| room).collect();
    let Some(area) = rooms.iter().map(|room| room.bounds).reduce(Rect::union) else {
        return Err("There is no room to draw".to_string());
    };
    let reduction = (area.area() / LARGEST).sqrt().ceil().max(1.0);
    let mut batch = Batch::new(Camera::still(area.min, 1.0 / reduction), area);
    for room in &rooms {
        batch.rect(room.bounds, GROUND);
    }
    for room in rooms {
        canvas::draw_still(&mut batch, room, editor);
    }
    picture.size = [area.width(), area.height()].map(|side| (side / reduction).ceil() as usize);
    let pixels = Pixels::default();
    picture.pixels = Some(pixels.clone());
    Blended::from(batch).capture(painter, picture.size, pixels);
    Ok(())
}
