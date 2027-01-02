//! Saves rooms as a picture, one pixel for each pixel of the game unless they are too large.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use eframe::egui::{vec2, Color32, Painter, Rect, Vec2};

use crate::app::camera::Camera;
use crate::app::CelesteMapEditor;
use crate::map::document::{child, children};
use crate::map::items::{position, Layer};
use crate::map::room::Room;
use crate::ui::blend::Blended;
use crate::ui::canvas;
use crate::ui::paint::Batch;

/// Past this many pixels, pictures are made smaller to fit in memory.
const LARGEST: f32 = 120_000_000.0;
/// The screen of the game.
const PREVIEW: Vec2 = vec2(320.0, 180.0);
const GROUND: Color32 = Color32::from_rgb(20, 20, 22);

pub type Pixels = Arc<Mutex<Option<Result<Vec<u8>, String>>>>;

pub struct Picture {
    path: PathBuf,
    rooms: Vec<usize>,
    /// What to frame rather than whole rooms, for the picture of a recent map.
    frame: Option<Rect>,
    size: [usize; 2],
    pixels: Option<Pixels>,
}

impl Picture {
    pub fn new(path: PathBuf, rooms: Vec<usize>) -> Self {
        Self { path, rooms, frame: None, size: [0, 0], pixels: None }
    }

    /// What the game would show of a room, kept to recognize the map later.
    fn preview(path: PathBuf, rooms: &[Room], room: usize) -> Option<Self> {
        let frame = framed(rooms.get(room)?);
        let near = rooms.iter().enumerate().filter(|(_, room)| room.bounds.intersects(frame));
        let rooms = near.map(|(i, _)| i).collect();
        Some(Self { path, rooms, frame: Some(frame), size: [0, 0], pixels: None })
    }
}

/// The screen of the game around Madeline, or the middle of a room without her.
fn framed(room: &Room) -> Rect {
    let entities = children(child(&room.level, Layer::Entities.element()));
    let spawn = entities.iter().find(|entity| entity["__name"] == "player");
    let center = spawn.map_or(room.bounds.center(), |spawn| room.bounds.min + position(spawn));
    let half = (PREVIEW / 2.0).min(room.bounds.size() / 2.0);
    let center = center.clamp(room.bounds.min + half, room.bounds.max - half);
    Rect::from_center_size(center.round(), PREVIEW)
}

/// Draws the picture asked for, then saves it once the graphics card is done.
pub fn advance(editor: &mut CelesteMapEditor, painter: &Painter) {
    if editor.picture.is_none() {
        editor.picture = due_preview(editor);
    }
    let Some(mut picture) = editor.picture.take() else { return };
    painter.ctx().request_repaint();
    let Some(pixels) = &picture.pixels else {
        let assets = editor.assets.as_ref();
        while editor.map.as_mut().is_some_and(|map| map.review(assets, Duration::from_secs(1))) {}
        match draw(editor, &mut picture, painter) {
            Ok(()) => editor.picture = Some(picture),
            Err(problem) if picture.frame.is_none() => editor.error = Some(problem),
            Err(_) => {}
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
        Ok(()) if picture.frame.is_some() => editor.recent.forget_picture(&picture.path),
        Err(problem) if picture.frame.is_some() => log::warn!("Preview not saved: {problem}"),
        Ok(()) => editor.tell("Picture saved"),
        Err(problem) => editor.error = Some(format!("Picture not saved: {problem}")),
    }
}

/// Once the room of a map just opened or saved has been drawn.
fn due_preview(editor: &mut CelesteMapEditor) -> Option<Picture> {
    if !editor.preview_due || editor.read_only() {
        return None;
    }
    let map = editor.map.as_ref()?;
    map.rooms.get(editor.current_room)?.known_objects()?;
    editor.preview_due = false;
    Picture::preview(editor.recent.picture(&map.path)?, &map.rooms, editor.current_room)
}

fn draw(editor: &CelesteMapEditor, picture: &mut Picture, painter: &Painter) -> Result<(), String> {
    let rooms = editor.map.iter().flat_map(|map| &map.rooms).enumerate();
    let rooms: Vec<_> =
        rooms.filter(|(i, _)| picture.rooms.contains(i)).map(|(_, room)| room).collect();
    let whole = rooms.iter().map(|room| room.bounds).reduce(Rect::union);
    let Some(area) = picture.frame.or(whole) else {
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
