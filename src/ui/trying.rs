//! Shows on the map what the setting under the mouse would change, before it is clicked.

use eframe::egui::{vec2, Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, Vec2};
use serde_json::Value;

use crate::app::CelesteMapEditor;
use crate::data::celeste_atlas::Image;
use crate::map::document::{child, children};
use crate::map::items::{position, shift_with_nodes, ItemId, Layer};
use crate::map::physics::arc;
use crate::map::room::Room;
use crate::map::weather::{chance, wind_of};
use crate::ui::form::{self, Tried};
use crate::ui::paint::Batch;
use crate::ui::theme::{CANVAS, RAISED, TEXT};

const OUTLINE: Color32 = Color32::from_rgb(250, 220, 110);
const WATER: Color32 = Color32::from_rgb(40, 110, 160);
const USUAL: Color32 = Color32::from_rgb(150, 150, 158);
/// More objects changed at once than that would only slow things down.
const MOST: usize = 24;
const GUSTS: u32 = 90;
/// How far Madeline sees in the dark, in pixels.
const LIT: f32 = 64.0;

pub fn draw(editor: &CelesteMapEditor, painter: &Painter) {
    let Some(tried) = form::tried(painter.ctx()) else { return };
    match tried.form.as_str() {
        "selection" | "unset" => objects(editor, painter, &tried),
        "room" => {
            if let Some(room) = editor.current_room() {
                whole_room(editor, painter, room, &tried);
            }
        }
        _ => {}
    }
}

fn objects(editor: &CelesteMapEditor, painter: &Painter, tried: &Tried) {
    let Some(room) = editor.map.as_ref().and_then(|map| map.rooms.get(editor.selection.room)) else { return };
    let mut changed = Rect::NOTHING;
    let mut batch = Batch::new(editor.camera, Rect::EVERYTHING);
    for (id, item) in editor.selected_items().into_iter().take(MOST) {
        let mut other = item.clone();
        other[&tried.key] = tried.value.clone();
        let (before, after) = (looks(editor, id, item), looks(editor, id, &other));
        if before == after || after.is_empty() {
            continue;
        }
        let corner = room.bounds.min.to_vec2() + position(item);
        let area = before.iter().chain(&after).map(Image::bounds).fold(Rect::NOTHING, Rect::union).translate(corner);
        batch.rect(area, CANVAS);
        after.iter().for_each(|image| batch.image(&image.translated(corner)));
        changed = changed.union(area);
    }
    if !changed.is_finite() {
        return;
    }
    batch.paint(painter);
    let rect = editor.camera.rect_to_screen(changed).expand(3.0);
    painter.rect_stroke(rect, 2.0, Stroke::new(1.5, OUTLINE));
    says(painter, rect.center_top(), &tried.says);
}

/// What an object looks like, from where it is.
fn looks(editor: &CelesteMapEditor, id: ItemId, item: &Value) -> Vec<Image> {
    let Some(assets) = &editor.assets else { return Vec::new() };
    let mut alone = item.clone();
    shift_with_nodes(&mut alone, -position(item));
    editor.catalog.draw(id.layer, &alone, assets).still().copied().collect()
}

fn whole_room(editor: &CelesteMapEditor, painter: &Painter, room: &Room, tried: &Tried) {
    let area = editor.camera.rect_to_screen(room.bounds);
    let inside = painter.with_clip_rect(area.intersect(painter.clip_rect()));
    let on = tried.value == true;
    match tried.key.as_str() {
        "dark" if on => dark(editor, &inside, room, area),
        "underwater" if on => inside.rect_filled(area, 0.0, WATER.linear_multiply(0.45)),
        "space" if on => jumps(editor, &inside, room),
        "windPattern" => wind(editor, &inside, room, tried.value.as_str().unwrap_or_default()),
        "disableDownTransition" if on => {
            let bottom = area.bottom() - 3.0;
            inside.hline(area.x_range(), bottom, Stroke::new(6.0, OUTLINE));
        }
        _ => return,
    }
    says(painter, area.center_top() + vec2(0.0, 44.0), &tried.says);
}

fn start_of(editor: &CelesteMapEditor, room: &Room) -> Pos2 {
    let entities = children(child(&room.level, Layer::Entities.element()));
    let spawn = entities.iter().find(|entity| entity["__name"] == "player").map(position);
    let spawn = spawn.map_or(room.bounds.center(), |at| room.bounds.min + at);
    editor.pointer.filter(|p| room.contains(*p)).unwrap_or(spawn)
}

/// Night, but for a circle of light around her.
fn dark(editor: &CelesteMapEditor, painter: &Painter, room: &Room, area: Rect) {
    let center = editor.camera.to_screen(start_of(editor, room) - vec2(0.0, 6.0));
    let far = area.size().length() + LIT;
    let rings = 24;
    for ring in 0..rings {
        let inner = LIT * editor.camera.scale() * (0.35 + 0.65 * ring as f32 / rings as f32);
        let width = if ring + 1 == rings { far } else { LIT * editor.camera.scale() * 0.65 / rings as f32 };
        let shade = Color32::from_black_alpha((ring + 1) as u8 * (230 / rings as u8));
        painter.circle_stroke(center, inner + width / 2.0, Stroke::new(width, shade));
    }
}

/// The same jump on the ground and in space.
fn jumps(editor: &CelesteMapEditor, painter: &Painter, room: &Room) {
    let start = start_of(editor, room);
    for (gravity, color) in [(1.0, USUAL), (0.6, OUTLINE)] {
        let points = arc(gravity).into_iter().map(|by| editor.camera.to_screen(start + by)).collect();
        painter.add(Shape::line(points, Stroke::new(2.5, color)));
    }
}

/// Gusts that go as fast as the wind.
fn wind(editor: &CelesteMapEditor, painter: &Painter, room: &Room, pattern: &str) {
    let speed = wind_of(pattern);
    if speed == Vec2::ZERO {
        return;
    }
    let (size, time) = (room.bounds.size(), painter.ctx().input().time as f32);
    for i in 0..GUSTS {
        let start = vec2(chance(i, 1, [0.0, size.x]), chance(i, 2, [0.0, size.y]));
        let at = start + speed * time * chance(i, 3, [0.3, 0.5]);
        let at = room.bounds.min + vec2(at.x.rem_euclid(size.x), at.y.rem_euclid(size.y));
        let ends = [at, at + speed * 0.05].map(|p| editor.camera.to_screen(p));
        painter.line_segment(ends, Stroke::new(1.5, TEXT.linear_multiply(0.7)));
    }
    painter.ctx().request_repaint();
}

fn says(painter: &Painter, above: Pos2, text: &str) {
    let text = painter.layout_no_wrap(text.to_string(), FontId::proportional(13.0), TEXT);
    let size = text.size() + vec2(16.0, 8.0);
    let plate = Align2::CENTER_BOTTOM.anchor_rect(Rect::from_min_size(above - vec2(0.0, 6.0), size));
    painter.rect_filled(plate, 6.0, RAISED);
    painter.galley(plate.min + vec2(8.0, 4.0), text);
}
