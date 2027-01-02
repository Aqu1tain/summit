use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Color32, CursorIcon, FontId, Painter, Pos2, Rect, Response, Sense, Stroke, Vec2,
};

use crate::language::{say, t};
use crate::app::camera::Camera;
use crate::app::selection::Selection;
use crate::app::shots::Shot;
use crate::app::{CelesteMapEditor, ViewOptions};
use crate::data::celeste_atlas::{Animated, Image};
use crate::data::tile_xml::EMPTY_TILE;
use crate::map::areas::Cells;
use crate::map::items::{ItemId, Layer, Part};
use crate::map::room::{Objects, Room, TileGrid, TILE_PX};
use crate::map::rooms;
use crate::map::styles::Side;
use crate::map::tentacles::Hair;
use crate::ui::{overlays, picture, plans, trying};
use crate::ui::paint::Batch;
use crate::ui::theme::{self, ACCENT, CANVAS, TEXT};
use crate::ui::tools::{self, edges_at, Gesture, Tool};

const ROOM_FILL: Color32 = Color32::from_rgb(30, 30, 33);
const GRID: Color32 = Color32::from_rgb(38, 38, 41);
const ROOM_OUTLINE: Color32 = Color32::from_rgb(86, 86, 92);
const LABEL_PLATE: Color32 = Color32::from_rgb(27, 27, 30);
const FG_FALLBACK: Color32 = Color32::from_rgb(190, 188, 184);
const BG_FALLBACK: Color32 = Color32::from_rgb(58, 57, 62);

const SELECTION: Color32 = Color32::from_rgb(110, 190, 255);
const SELECTION_FAINT: Color32 = Color32::from_rgb(70, 110, 145);
const ERASING: Color32 = Color32::from_rgb(226, 88, 76);

const MIN_GRID_SPACING: f32 = 12.0;
const LABEL_PADDING: Vec2 = Vec2::new(8.0, 4.0);
const MIN_LABELLED_WIDTH: f32 = 64.0;
const OVERFLOW_MARGIN: f32 = 64.0;
/// Time spent per frame on rooms seen for the first time.
const OBJECTS_BUDGET: Duration = Duration::from_millis(6);
const SCROLL_PER_ZOOM: f32 = 400.0;
/// Room taken by the question about objects dropped over another room.
const QUESTION: Vec2 = Vec2::new(260.0, 84.0);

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

    if editor.pointer.is_some() {
        editor.last_pointer = editor.pointer;
    }

    zoom(editor, &response);
    if !pan(editor, &response) && !editor.canvas_blocked {
        tools::handle(editor, &response);
    }
    show_cursor(editor, &response);
    draw(editor, &painter, response.rect);
    ask_for_room(editor, &response);
    if editor.view.tests {
        overlays::test_summary(editor, &response);
    }
    picture::advance(editor, &painter);
}

/// Under objects dropped over another room: they stay in theirs unless told otherwise.
fn ask_for_room(editor: &mut CelesteMapEditor, response: &Response) {
    if editor.gesture.is_some() || editor.dropped.as_ref() != Some(&editor.selection) {
        if editor.gesture.is_none() {
            editor.dropped = None;
        }
        return;
    }
    let (Some(rect), Some(target)) = (editor.selection_rect(), editor.room_under_selection()) else {
        editor.dropped = None;
        return;
    };
    let Some(rooms) = editor.map.as_ref().map(|map| &map.rooms) else { return };
    let names = [target, editor.selection.room].map(|room| rooms[room].name.clone());
    let below = editor.camera.rect_to_screen(rect).center_bottom() + Vec2::new(0.0, 12.0);
    let inside = response.rect.shrink(8.0);
    let corner = below - Vec2::new(QUESTION.x / 2.0, 0.0);
    let corner = corner.clamp(inside.min, (inside.max - QUESTION).max(inside.min));
    let area = egui::Area::new("room of dropped objects").order(egui::Order::Foreground);
    let (mut moves, mut stays) = (false, false);
    area.current_pos(corner).show(&response.ctx, |ui| {
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            ui.horizontal(|ui| {
                moves = ui.add(theme::primary_button(&say("Move to {}", &[&names[0]]))).clicked();
                stays = ui.button(say("Keep in {}", &[&names[1]])).clicked();
            });
            ui.checkbox(&mut editor.drops_change_room, t("Always move"));
        });
    });
    if moves || editor.drops_change_room {
        editor.move_to_room(target);
    }
    if moves || stays || editor.drops_change_room {
        editor.dropped = None;
    }
}

/// The cursor tells what a press would do.
fn show_cursor(editor: &CelesteMapEditor, response: &Response) {
    let Some(p) = response.hover_pos() else { return };
    let target = match editor.tool {
        Tool::Select => {
            let [part] = editor.selection.parts[..] else { return };
            editor.selected_item_rect(part).map(|(item, rect)| {
                (rect, editor.resizable_sides(part.item, item))
            })
        }
        Tool::Rooms => editor.current_room().map(|room| (room.bounds, [true; 2])),
        _ => None,
    };
    let Some((rect, sides)) = target else { return };
    let Some(edges) = edges_at(editor.camera.rect_to_screen(rect), p, sides) else { return };
    response.ctx.output().cursor_icon = match edges {
        [0, _] => CursorIcon::ResizeVertical,
        [_, 0] => CursorIcon::ResizeHorizontal,
        [x, y] if x == y => CursorIcon::ResizeNwSe,
        _ => CursorIcon::ResizeNeSw,
    };
}

fn zoom(editor: &mut CelesteMapEditor, response: &Response) {
    let Some(cursor) = response.hover_pos() else { return };
    let (scroll, pinch, held) = {
        let input = response.ctx.input();
        (input.scroll_delta, input.zoom_delta(), input.modifiers)
    };
    // Held keys do the other thing, so both are always at hand.
    if scroll != Vec2::ZERO && editor.scroll_moves != (held.command || held.shift) {
        editor.camera.pan(scroll);
        return;
    }
    let scroll = scroll.y;
    let factor = pinch * (scroll / SCROLL_PER_ZOOM).exp();
    if factor != 1.0 {
        editor.camera.zoom_by(factor, cursor);
    }
}

fn pan(editor: &mut CelesteMapEditor, response: &Response) -> bool {
    let space = response.hovered()
        && !response.ctx.wants_keyboard_input()
        && response.ctx.input().key_down(egui::Key::Space);
    let panning = space || tools::is_held(&editor.key_bindings.pan, response);
    if space {
        response.ctx.output().cursor_icon = CursorIcon::Grabbing;
    }
    if panning {
        editor.camera.pan(response.ctx.input().pointer.delta());
    }
    panning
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
    let player_view = editor.view.player || editor.tool == Tool::Decor;
    let time = painter.ctx().input().time as f32;
    if player_view {
        overlays::decor(editor, painter, Side::Background, time);
        painter.ctx().request_repaint();
    } else if editor.view.grid {
        draw_grid(painter, camera, viewport);
    }

    let started = Instant::now();
    let mut batch = Batch::new(*camera, visible);
    let moving = tools::pending_move(editor);
    for (i, room) in &rooms {
        let ready = room.known_objects().is_some() || started.elapsed() < OBJECTS_BUDGET;
        if !ready {
            painter.ctx().request_repaint();
        }
        let objects = ready.then(|| room.objects(editor.assets.as_ref()));
        let sliding = moving.filter(|_| *i == editor.selection.room);
        let hair = if player_view { overlays::hair(editor, room, time) } else { Hair::default() };
        let time = player_view.then_some(time);
        let hidden = &editor.groups.hidden;
        let slide = Slide { selection: &editor.selection, offset: sliding, time, hidden, hair };
        draw_room(&mut batch, room, objects, &editor.view, &slide);
    }
    batch.paint(painter);

    if player_view {
        overlays::decor(editor, painter, Side::Foreground, time);
        overlays::outside_frame(editor, painter);
    }
    let chosen = editor.selected_rooms();
    for (i, room) in &rooms {
        draw_overlay(editor, painter, room, chosen.contains(i));
        if editor.view.hitboxes {
            overlays::hitboxes(editor, painter, room);
        }
        if editor.view.tests {
            overlays::tests(editor, painter, room);
        }
    }
    if editor.view.links && !player_view {
        overlays::links(editor, painter);
    }
    if !player_view {
        overlays::start(editor, painter);
    }
    if editor.view.plans && !player_view {
        plans::draw(editor, painter);
    }
    if editor.view.flights {
        overlays::flights(editor, painter);
    }
    overlays::live_player(editor, painter);
    draw_selection(editor, painter);
    draw_chosen_area(editor, painter);
    draw_gesture(editor, painter);
    trying::draw(editor, painter);
    if editor.read_only() {
        let text = t("Reference, nothing changes here. Copy what you need, Tab goes back to your map");
        overlays::banner(painter, text);
    }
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

    if let Some(objects) = room.known_objects().filter(|_| editor.view.triggers && !editor.view.player) {
        draw_triggers(editor, painter, &editor.camera, room, objects);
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

/// Objects being dragged, drawn away from where the map has them.
struct Slide<'a> {
    selection: &'a Selection,
    offset: Option<Vec2>,
    /// Seconds passed, when what the game animates should move.
    time: Option<f32>,
    hidden: &'a BTreeSet<i64>,
    /// Drawn behind other objects of about the same depth.
    hair: Hair,
}

impl Slide<'_> {
    fn apply(&self, image: &Image, layer: Layer, index: usize) -> Image {
        let part = Part { item: ItemId { layer, index }, node: None };
        match self.offset.filter(|_| self.selection.parts.contains(&part)) {
            Some(offset) => image.translated(offset),
            None => *image,
        }
    }

    /// Whether every object shows its usual image where the map has it.
    fn is_plain(&self) -> bool {
        self.offset.is_none() && self.time.is_none() && self.hidden.is_empty()
    }

    /// The image an object shows now, or its usual one when nothing moves.
    fn now(&self, image: &Image, animated: Option<&Animated>) -> Image {
        match self.time.zip(animated) {
            Some((time, animated)) => *animated.at(time),
            None => *image,
        }
    }

    fn decals(
        &self,
        batch: &mut Batch,
        room: &Room,
        images: &[Image],
        moving: Option<&[Option<Animated>]>,
        layer: Layer,
    ) {
        if self.is_plain() {
            batch.images(images);
            return;
        }
        for (index, image) in images.iter().enumerate() {
            if !room.shows(ItemId { layer, index }, self.hidden) {
                continue;
            }
            let animated = moving.and_then(|moving| moving.get(index)?.as_ref());
            batch.images([&self.apply(&self.now(image, animated), layer, index)]);
        }
    }
}

/// A room as the map has it, for a picture.
pub fn draw_still(batch: &mut Batch, room: &Room, editor: &CelesteMapEditor) {
    let objects = Some(room.objects(editor.assets.as_ref()));
    let (selection, hidden) = (&editor.selection, &editor.groups.hidden);
    let slide = Slide { selection, offset: None, time: None, hidden, hair: Hair::default() };
    draw_room(batch, room, objects, &editor.view, &slide);
}

/// A room as it was, with what changed outlined.
pub fn paint_shot(editor: &CelesteMapEditor, painter: &Painter, shot: &Shot, rect: Rect) {
    let frame = shot.frame();
    let scale = (rect.size() / frame.size()).min_elem();
    let camera = Camera::still(frame.min - rect.min.to_vec2() / scale, scale);
    let painter = painter.with_clip_rect(rect.intersect(painter.clip_rect()));
    painter.rect_filled(rect, 0.0, CANVAS);
    let mut batch = Batch::new(camera, frame);
    batch.rect(shot.room.bounds, ROOM_FILL);
    draw_still(&mut batch, &shot.room, editor);
    batch.paint(&painter);
    if shot.change != shot.room.bounds {
        let change = camera.rect_to_screen(shot.change).expand(1.0);
        painter.rect_stroke(change, 0.0, Stroke::new(1.0, SELECTION));
    }
}

/// Layers from back to front, with the depths the game gives them.
fn draw_room(
    batch: &mut Batch,
    room: &Room,
    objects: Option<&Objects>,
    view: &ViewOptions,
    slide: &Slide,
) {
    const BG_TILES: f32 = 10000.0;
    const BG_DECALS: f32 = 9000.0;
    const FG_TILES: f32 = -10000.0;
    const FG_DECALS: f32 = -10500.0;

    let mut sprites = objects.filter(|_| view.entities).map_or(&[][..], |o| &o.sprites);
    let mut front = f32::INFINITY;
    let mut draw_behind = |batch: &mut Batch, depth: f32| {
        for (_, images) in slide.hair.layers.iter().filter(|(at, _)| (depth..front).contains(at)) {
            batch.images(images);
        }
        front = depth;
        let count = sprites.partition_point(|sprite| sprite.depth > depth);
        match slide.is_plain() {
            true => batch.images(sprites[..count].iter().map(|sprite| &sprite.image)),
            false => {
                for sprite in &sprites[..count] {
                    let id = ItemId { layer: Layer::Entities, index: sprite.entity };
                    if !room.shows(id, slide.hidden) || slide.hair.entities.contains(&sprite.entity) {
                        continue;
                    }
                    let image = slide.now(&sprite.image, sprite.animated.as_ref());
                    batch.images([&slide.apply(&image, Layer::Entities, sprite.entity)]);
                }
            }
        }
        sprites = &sprites[count..];
    };

    draw_behind(batch, BG_TILES);
    if view.bg_tiles {
        draw_tiles(batch, &room.bg, BG_FALLBACK, slide.time);
    }
    draw_behind(batch, BG_DECALS);
    if view.bg_decals {
        let moving = objects.map(|o| &o.moving_bg_decals[..]);
        slide.decals(batch, room, &room.bg_decals, moving, Layer::BgDecals);
    }
    draw_behind(batch, FG_TILES);
    if view.fg_tiles {
        draw_tiles(batch, &room.fg, FG_FALLBACK, slide.time);
    }
    draw_behind(batch, FG_DECALS);
    if view.fg_decals {
        let moving = objects.map(|o| &o.moving_fg_decals[..]);
        slide.decals(batch, room, &room.fg_decals, moving, Layer::FgDecals);
    }
    draw_behind(batch, f32::NEG_INFINITY);
}

fn draw_tiles(batch: &mut Batch, grid: &TileGrid, fallback: Color32, time: Option<f32>) {
    batch.in_any_order(|batch| {
        for (rect, image) in grid.filled_cells(batch.visible()) {
            match image {
                Some(image) => batch.image(&image),
                None => batch.rect(rect, fallback),
            }
        }
    });
    batch.images(grid.standing.iter().map(|standing| standing.at(time.unwrap_or_default())));
}

pub fn draw_triggers(
    editor: &CelesteMapEditor,
    painter: &Painter,
    camera: &Camera,
    room: &Room,
    objects: &Objects,
) {
    let hidden = &editor.groups.hidden;
    for (index, trigger) in objects.triggers.iter().enumerate() {
        if !room.shows(ItemId { layer: Layer::Triggers, index }, hidden) {
            continue;
        }
        let rect = camera.rect_to_screen(trigger.rect);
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

fn draw_selection(editor: &CelesteMapEditor, painter: &Painter) {
    let Some(map) = &editor.map else { return };
    let Some(room) = map.rooms.get(editor.selection.room) else { return };
    let assets = editor.assets.as_ref();
    let moving = tools::pending_move(editor);
    for item in &room.objects(assets).items {
        let part = Part { item: item.id, node: None };
        let involved = editor.selection.parts.iter().any(|p| p.item == item.id);
        if !involved {
            continue;
        }
        let slid = |rect: Rect| rect.translate(moving.unwrap_or_default());
        let center = |rect: Rect| editor.camera.to_screen(slid(rect).center());
        let mut previous = center(item.rect);
        for node in &item.nodes {
            painter.line_segment([previous, center(*node)], Stroke::new(1.0, SELECTION_FAINT));
            previous = center(*node);
        }
        for (part_here, rect) in item.parts() {
            let selected = editor.selection.parts.contains(&part_here);
            let color = if selected { SELECTION } else { SELECTION_FAINT };
            let rect = editor.camera.rect_to_screen(slid(rect)).expand(1.0);
            painter.rect_stroke(rect, 0.0, Stroke::new(1.0, color));
            if selected {
                painter.rect_filled(rect, 0.0, SELECTION.linear_multiply(0.08));
            }
        }
        if editor.selection.parts == [part] && moving.is_none() {
            draw_handles(editor, painter, part, item.rect);
        }
    }
}

fn draw_chosen_area(editor: &CelesteMapEditor, painter: &Painter) {
    let Some(area) = editor.area.filter(|_| editor.tool == Tool::Area) else { return };
    let Some(room) = editor.map.as_ref().and_then(|map| map.rooms.get(area.room)) else { return };
    let Cells { x, y, width, height } = area.cells;
    let corner = room.fg.cell_rect((0, 0)).min + Vec2::new(x as f32, y as f32) * TILE_PX;
    let size = Vec2::new(width as f32, height as f32) * TILE_PX;
    let rect = editor.camera.rect_to_screen(Rect::from_min_size(corner, size));
    painter.rect_filled(rect, 0.0, SELECTION.linear_multiply(0.1));
    painter.rect_stroke(rect, 0.0, Stroke::new(1.0, SELECTION));
    let text = format!("{width} × {height}");
    let below = rect.center_bottom() + Vec2::new(0.0, 6.0);
    painter.text(below, egui::Align2::CENTER_TOP, text, FontId::monospace(12.0), TEXT);
}

fn draw_handles(editor: &CelesteMapEditor, painter: &Painter, part: Part, rect: Rect) {
    let Some(item) = editor.item(editor.selection.room, part.item) else { return };
    let [horizontal, vertical] = editor.resizable_sides(part.item, item);
    let rect = editor.camera.rect_to_screen(rect).expand(1.0);
    let mut handles = Vec::new();
    if horizontal {
        handles.extend([rect.left_center(), rect.right_center()]);
    }
    if vertical {
        handles.extend([rect.center_top(), rect.center_bottom()]);
    }
    if horizontal && vertical {
        handles.extend([rect.left_top(), rect.right_top(), rect.left_bottom(), rect.right_bottom()]);
    }
    for handle in handles {
        painter.rect_filled(Rect::from_center_size(handle, Vec2::splat(6.0)), 1.0, SELECTION);
    }
}

/// What the tool is about to do, or is doing.
fn draw_gesture(editor: &CelesteMapEditor, painter: &Painter) {
    match &editor.gesture {
        Some(Gesture::Lasso { from, .. } | Gesture::LassoRooms { from, .. }) => {
            draw_area(editor, painter, *from);
        }
        Some(Gesture::NewRoom { from }) => {
            if let Some(p) = editor.pointer {
                let rect = rooms::snapped(Rect::from_two_pos(*from, p));
                let rect = editor.camera.rect_to_screen(rect);
                painter.rect_stroke(rect, 0.0, Stroke::new(2.0, ACCENT));
            }
        }
        Some(Gesture::Shape { room, from, tile }) => {
            let Some(map) = &editor.map else { return };
            let grid = map.rooms[*room].tiles(editor.tile_layer);
            let color = if *tile == EMPTY_TILE { ERASING } else { Color32::WHITE };
            for cell in tools::shape_cells(editor, *room, *from) {
                let rect = editor.camera.rect_to_screen(grid.cell_rect(cell));
                painter.rect_filled(rect, 0.0, color.linear_multiply(0.35));
            }
        }
        Some(_) => {}
        None => draw_next_action(editor, painter),
    }
}

fn draw_area(editor: &CelesteMapEditor, painter: &Painter, from: Pos2) {
    let Some(p) = editor.pointer else { return };
    let rect = editor.camera.rect_to_screen(Rect::from_two_pos(from, p));
    painter.rect_filled(rect, 0.0, SELECTION.linear_multiply(0.1));
    painter.rect_stroke(rect, 0.0, Stroke::new(1.0, SELECTION));
}

fn draw_next_action(editor: &CelesteMapEditor, painter: &Painter) {
    if editor.tool.paints_tiles() {
        let Some((room, (x, y))) = editor.hovered_cell() else { return };
        let size = match editor.tool {
            Tool::Brush | Tool::Line => editor.brush_size,
            _ => 1,
        };
        let cells = tools::brush_cells((x as i32, y as i32), size);
        let rect = cells
            .map(|(x, y)| {
                let corner = room.fg.cell_rect((0, 0)).min;
                let min = corner + Vec2::new(x as f32, y as f32) * TILE_PX;
                Rect::from_min_size(min, Vec2::splat(TILE_PX))
            })
            .fold(Rect::NOTHING, Rect::union);
        painter.rect_stroke(editor.camera.rect_to_screen(rect), 0.0, Stroke::new(1.0, TEXT));
        return;
    }
    if editor.tool == Tool::Place {
        draw_ghost(editor, painter);
    }
}

/// The object about to be placed, where it would land.
fn draw_ghost(editor: &CelesteMapEditor, painter: &Painter) {
    let Some((placing, p)) = editor.placing.as_ref().zip(editor.pointer) else { return };
    let Some(room) = editor.map.as_ref().and_then(|m| Some(&m.rooms[m.room_at(p)?])) else { return };
    let step = if editor.pixel_precision { 1.0 } else { TILE_PX };
    let at = tools::placement_position(p - room.bounds.min, placing.shape, step);
    let offset = room.bounds.min.to_vec2() + at;

    let images = editor
        .assets
        .as_ref()
        .map(|assets| editor.catalog.draw(placing.layer, &placing.item, assets))
        .unwrap_or_default();
    if images.0.is_empty() {
        let size = |key: &str| placing.item[key].as_f64().unwrap_or(8.0) as f32;
        let rect = Rect::from_min_size(offset.to_pos2(), Vec2::new(size("width"), size("height")));
        painter.rect_stroke(editor.camera.rect_to_screen(rect), 0.0, Stroke::new(1.0, SELECTION));
        return;
    }
    let mut batch = Batch::new(editor.camera, Rect::EVERYTHING);
    for image in images.still() {
        let faded = image.tint.linear_multiply(0.7);
        batch.image(&image.translated(offset).tinted(faded));
    }
    batch.paint(painter);
}
