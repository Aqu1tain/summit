use std::time::{Duration, Instant};

use eframe::egui::{
    self, Color32, FontId, Painter, Pos2, Rect, Response, Sense, Stroke, Vec2,
};

use crate::app::camera::Camera;
use crate::app::{CelesteMapEditor, ViewOptions};
use crate::config::keybindings::InputBinding;
use crate::data::tile_xml::EMPTY_TILE;
use crate::map::items::TileLayer;
use crate::map::room::{Objects, Room, TileGrid, TILE_PX};
use crate::ui::paint::Batch;
use crate::ui::theme::{ACCENT, CANVAS, TEXT};

const ROOM_FILL: Color32 = Color32::from_rgb(30, 30, 33);
const GRID: Color32 = Color32::from_rgb(38, 38, 41);
const ROOM_OUTLINE: Color32 = Color32::from_rgb(86, 86, 92);
const LABEL_PLATE: Color32 = Color32::from_rgb(27, 27, 30);
const FG_FALLBACK: Color32 = Color32::from_rgb(190, 188, 184);
const BG_FALLBACK: Color32 = Color32::from_rgb(58, 57, 62);

const SOLID_TILE: char = '9';
const MIN_GRID_SPACING: f32 = 12.0;
const LABEL_PADDING: Vec2 = Vec2::new(8.0, 4.0);
const MIN_LABELLED_WIDTH: f32 = 64.0;
const OVERFLOW_MARGIN: f32 = 64.0;
/// Time spent per frame on rooms seen for the first time.
const OBJECTS_BUDGET: Duration = Duration::from_millis(6);
const SCROLL_PER_ZOOM: f32 = 400.0;

pub fn show(editor: &mut CelesteMapEditor, ui: &mut egui::Ui) {
    let (response, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());

    if std::mem::take(&mut editor.focus_requested) {
        if let Some(room) = editor.current_room() {
            let bounds = room.bounds;
            editor.camera.frame(bounds, response.rect);
        }
    }
    editor.canvas_rect = response.rect;
    editor.pointer = response.hover_pos().map(|p| editor.camera.to_map(p));

    zoom(editor, &response);
    if !pan(editor, &response) && !editor.canvas_blocked {
        paint(editor, &response);
    }
    draw(editor, &painter, response.rect);
}

fn zoom(editor: &mut CelesteMapEditor, response: &Response) {
    let Some(cursor) = response.hover_pos() else { return };
    let (scroll, pinch) = {
        let input = response.ctx.input();
        (input.scroll_delta.y, input.zoom_delta())
    };
    let factor = pinch * (scroll / SCROLL_PER_ZOOM).exp();
    if factor != 1.0 {
        editor.camera.zoom_by(factor, cursor);
    }
}

fn pan(editor: &mut CelesteMapEditor, response: &Response) -> bool {
    let panning = is_held(&editor.key_bindings.pan, response);
    if panning {
        editor.camera.pan(response.ctx.input().pointer.delta());
    }
    panning
}

fn paint(editor: &mut CelesteMapEditor, response: &Response) {
    let tile = if is_held(&editor.key_bindings.place_block, response) {
        SOLID_TILE
    } else if is_held(&editor.key_bindings.remove_block, response) {
        EMPTY_TILE
    } else {
        return;
    };
    let Some(p) = editor.pointer else { return };
    let Some(map) = &mut editor.map else { return };

    if editor.view.all_rooms {
        let Some(room) = map.room_at(p) else { return };
        editor.reveal_requested |= editor.current_room != room;
        editor.current_room = room;
    }
    let Some(cell) = map.rooms.get(editor.current_room).and_then(|room| room.fg.cell_at(p)) else {
        return;
    };
    let (room, assets) = (editor.current_room, editor.assets.as_ref());
    map.begin("Paint");
    map.paint_tiles(room, TileLayer::Foreground, &[cell], tile, assets);
    map.commit(assets);
}

fn is_held(binding: &InputBinding, response: &Response) -> bool {
    match binding {
        InputBinding::MouseButton(button) => response.dragged_by(*button),
        InputBinding::Key(key) => {
            response.hovered()
                && !response.ctx.wants_keyboard_input()
                && response.ctx.input().key_down(*key)
        }
    }
}

fn draw(editor: &CelesteMapEditor, painter: &Painter, viewport: Rect) {
    let camera = &editor.camera;
    let visible = camera.rect_to_map(viewport);
    let rooms: Vec<(usize, &Room)> = editor
        .map
        .iter()
        .flat_map(|map| map.rooms.iter().enumerate())
        .filter(|(i, _)| editor.view.all_rooms || *i == editor.current_room)
        .filter(|(_, room)| room.bounds.expand(OVERFLOW_MARGIN).intersects(visible))
        .collect();

    painter.rect_filled(viewport, 0.0, CANVAS);
    for (_, room) in &rooms {
        painter.rect_filled(camera.rect_to_screen(room.bounds), 0.0, ROOM_FILL);
    }
    if editor.view.grid {
        draw_grid(painter, camera, viewport);
    }

    let started = Instant::now();
    let mut batch = Batch::new(*camera, visible);
    for (_, room) in &rooms {
        let ready = room.known_objects().is_some() || started.elapsed() < OBJECTS_BUDGET;
        if !ready {
            painter.ctx().request_repaint();
        }
        let objects = ready.then(|| room.objects(editor.assets.as_ref()));
        draw_room(&mut batch, room, objects, &editor.view);
    }
    batch.paint(painter);

    for (i, room) in &rooms {
        draw_overlay(editor, painter, room, *i == editor.current_room);
    }
    draw_hovered_cell(editor, painter);
}

fn draw_grid(painter: &Painter, camera: &Camera, viewport: Rect) {
    let mut step = TILE_PX;
    while step * camera.scale() < MIN_GRID_SPACING {
        step *= 2.0;
    }
    let visible = camera.rect_to_map(viewport);
    let stroke = Stroke::new(1.0, GRID);
    let lines = |min: f32, max: f32| {
        ((min / step).ceil() as i32..=(max / step).floor() as i32).map(move |i| i as f32 * step)
    };

    for x in lines(visible.min.x, visible.max.x) {
        let x = camera.to_screen(Pos2::new(x, 0.0)).x;
        painter.line_segment([Pos2::new(x, viewport.min.y), Pos2::new(x, viewport.max.y)], stroke);
    }
    for y in lines(visible.min.y, visible.max.y) {
        let y = camera.to_screen(Pos2::new(0.0, y)).y;
        painter.line_segment([Pos2::new(viewport.min.x, y), Pos2::new(viewport.max.x, y)], stroke);
    }
}

fn draw_overlay(editor: &CelesteMapEditor, painter: &Painter, room: &Room, current: bool) {
    let rect = editor.camera.rect_to_screen(room.bounds);

    if let Some(objects) = room.known_objects().filter(|_| editor.view.triggers) {
        draw_triggers(editor, painter, objects);
    }
    let stroke = match current {
        true => Stroke::new(2.0, ACCENT),
        false => Stroke::new(1.0, ROOM_OUTLINE),
    };
    painter.rect_stroke(rect, 0.0, stroke);

    if editor.view.labels && rect.width() > MIN_LABELLED_WIDTH {
        let label = painter.layout_no_wrap(room.name.clone(), FontId::monospace(13.0), TEXT);
        let plate = Rect::from_min_size(rect.min, label.size() + LABEL_PADDING * 2.0);
        painter.rect_filled(plate, 0.0, LABEL_PLATE);
        painter.galley(plate.min + LABEL_PADDING, label);
    }
}

/// Layers from back to front, with the depths the game gives them.
fn draw_room(batch: &mut Batch, room: &Room, objects: Option<&Objects>, view: &ViewOptions) {
    const BG_TILES: f32 = 10000.0;
    const BG_DECALS: f32 = 9000.0;
    const FG_TILES: f32 = -10000.0;
    const FG_DECALS: f32 = -10500.0;

    let mut sprites = objects.filter(|_| view.entities).map_or(&[][..], |o| &o.sprites);
    let mut draw_behind = |batch: &mut Batch, depth: f32| {
        let count = sprites.partition_point(|(d, _)| *d > depth);
        batch.images(sprites[..count].iter().map(|(_, image)| image));
        sprites = &sprites[count..];
    };

    draw_behind(batch, BG_TILES);
    if view.bg_tiles {
        draw_tiles(batch, &room.bg, BG_FALLBACK);
    }
    draw_behind(batch, BG_DECALS);
    if view.bg_decals {
        batch.images(&room.bg_decals);
    }
    draw_behind(batch, FG_TILES);
    if view.fg_tiles {
        draw_tiles(batch, &room.fg, FG_FALLBACK);
    }
    draw_behind(batch, FG_DECALS);
    if view.fg_decals {
        batch.images(&room.fg_decals);
    }
    draw_behind(batch, f32::NEG_INFINITY);
}

fn draw_tiles(batch: &mut Batch, grid: &TileGrid, fallback: Color32) {
    for (rect, image) in grid.filled_cells(batch.visible()) {
        match image {
            Some(image) => batch.image(image),
            None => batch.rect(rect, fallback),
        }
    }
}

fn draw_triggers(editor: &CelesteMapEditor, painter: &Painter, objects: &Objects) {
    for trigger in &objects.triggers {
        let rect = editor.camera.rect_to_screen(trigger.rect);
        if !rect.intersects(painter.clip_rect()) {
            continue;
        }
        painter.rect_filled(rect, 0.0, trigger.color.linear_multiply(0.18));
        painter.rect_stroke(rect, 0.0, Stroke::new(1.0, trigger.color));
        if rect.width() > MIN_LABELLED_WIDTH {
            let galley = painter.layout(
                trigger.text.clone(),
                FontId::proportional(12.0),
                TEXT,
                rect.width() - LABEL_PADDING.x,
            );
            if galley.size().y < rect.height() {
                painter.galley(rect.center() - galley.size() * 0.5, galley);
            }
        }
    }
}

fn draw_hovered_cell(editor: &CelesteMapEditor, painter: &Painter) {
    let Some((room, cell)) = editor.hovered_cell() else { return };
    let rect = editor.camera.rect_to_screen(room.fg.cell_rect(cell));
    painter.rect_stroke(rect, 0.0, Stroke::new(1.0, Color32::WHITE));
}

