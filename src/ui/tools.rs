use eframe::egui::{self, vec2, Key, Modifiers, Pos2, Rect, Response, Vec2};
use serde_json::{json, Value};

use crate::language::{self, say, t};
use crate::app::catalog::Shape;
use crate::app::clipboard::{placed_at, Clipping};
use crate::app::groups;
use crate::app::shortcuts::Area;
use crate::app::workspace::{Dialog, PlayFrom};
use crate::app::{Action, CelesteMapEditor};
use crate::ui::context;
use crate::config::keybindings::InputBinding;
use crate::data::tile_xml::EMPTY_TILE;
use crate::map::areas::Cells;
use crate::map::document::children_mut;
use crate::map::items::{self, tidy_number, ItemId, Layer, Part, TileLayer};
use crate::map::plans;
use crate::map::room::{TileGrid, TILE_PX};
use crate::map::rooms;

const HANDLE_REACH: f32 = 8.0;
/// How far the mouse can slip during a click, in points.
const STILL: f32 = 4.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tool {
    #[default]
    Select,
    Area,
    Brush,
    Rectangle,
    Ellipse,
    Line,
    Fill,
    Place,
    Rooms,
    Plan,
    Decor,
}

impl Tool {
    pub const ALL: [Self; 11] = [
        Self::Select,
        Self::Area,
        Self::Brush,
        Self::Rectangle,
        Self::Ellipse,
        Self::Line,
        Self::Fill,
        Self::Place,
        Self::Rooms,
        Self::Plan,
        Self::Decor,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Select => t("Select"),
            Self::Area => t("Area"),
            Self::Brush => t("Brush"),
            Self::Rectangle => t("Rectangle"),
            Self::Ellipse => t("Ellipse"),
            Self::Line => t("Line"),
            Self::Fill => t("Fill"),
            Self::Place => t("Place"),
            Self::Rooms => t("Rooms"),
            Self::Plan => t("Plans"),
            Self::Decor => t("Backgrounds"),
        }
    }

    pub fn key(self) -> Key {
        match self {
            Self::Select => Key::V,
            Self::Area => Key::A,
            Self::Brush => Key::B,
            Self::Rectangle => Key::U,
            Self::Ellipse => Key::O,
            Self::Line => Key::L,
            Self::Fill => Key::G,
            Self::Place => Key::P,
            Self::Rooms => Key::M,
            Self::Plan => Key::D,
            Self::Decor => Key::K,
        }
    }

    pub fn paints_tiles(self) -> bool {
        matches!(
            self,
            Self::Brush | Self::Rectangle | Self::Ellipse | Self::Line | Self::Fill
        )
    }

    pub fn hint(self) -> &'static str {
        match self {
            Self::Select => t("Drag to move, Alt copies, Cmd moves by pixels, double click takes all alike"),
            Self::Area => t("Drag to take tiles and objects, drag inside to move them, Alt copies, Delete empties it"),
            Self::Brush => t("Hold to paint, right drag erases, I picks a tile, - and + change size"),
            Self::Rectangle => t("Drag to fill, right drag erases, Shift draws the outline, Alt makes a square"),
            Self::Ellipse => t("Drag to fill, right drag erases, Shift draws the outline, Alt makes a circle"),
            Self::Line => t("Drag to draw, right drag erases"),
            Self::Fill => t("Click to fill what is connected, Alt replaces the tile in the whole room, right click to empty it"),
            Self::Place => t("Click to place, drag to size, Shift paints a trail"),
            Self::Rooms => t("Drag a room or its edges, drag on empty space for a new one, Shift selects several"),
            Self::Plan => t("Drag to plan, drag a plan to move it, Delete removes it, build it from the panel"),
            Self::Decor => t("Move the mouse to see the decor as the game frames it"),
        }
    }
}

pub type Cell = (i32, i32);

/// What the mouse is busy with, from press to release.
#[derive(Debug, Clone)]
pub enum Gesture {
    Paint { room: usize, tile: char, last: Cell },
    Shape { room: usize, tile: char, from: Cell },
    Lasso { from: Pos2, kept: Vec<Part> },
    Move { from: Pos2, applied: Vec2 },
    DrawArea { room: usize, from: Cell },
    MoveArea { from: Pos2, start: Area, applied: Cell, copies: bool },
    /// Objects placed one after the other, on a grid as large as they are.
    Trail { room: usize, first: Pos2, step: Vec2, done: Vec<Cell> },
    Resize { from: Pos2, edges: [i8; 2], original: Value },
    Place { from: Pos2, room: usize, id: ItemId, shape: Shape },
    MoveRoom { from: Pos2, applied: Vec2 },
    ResizeRoom { from: Pos2, edges: [i8; 2], original: Rect },
    NewRoom { from: Pos2 },
    LassoRooms { from: Pos2, kept: Vec<usize> },
    /// The right button is down: a menu if it is released there, erasing if it moves.
    RightPress { from: Pos2 },
    MovePlan { from: Pos2, start: Cell },
    SketchPlan { room: usize, from: Cell },
    Ignored,
}

pub fn handle(editor: &mut CelesteMapEditor, response: &Response) {
    if editor.read_only() && !matches!(editor.tool, Tool::Select | Tool::Area | Tool::Rooms | Tool::Decor) {
        editor.tool = Tool::Select;
    }
    let action = held_button(editor, response);
    match (editor.gesture.is_some(), action) {
        (false, Some(erase)) => start(editor, response, erase),
        (true, Some(_)) => update(editor, response),
        (true, None) => finish(editor),
        (false, None) => {}
    }
    if response.double_clicked() && editor.tool == Tool::Select {
        editor.select_similar();
    }
    let picking = response.middle_clicked() && !is_middle(&editor.key_bindings.pan);
    if picking {
        pick(editor);
    }
}

fn is_middle(binding: &InputBinding) -> bool {
    *binding == InputBinding::MouseButton(egui::PointerButton::Middle)
}

/// `Some(true)` for the erasing button, `Some(false)` for the main one.
fn held_button(editor: &CelesteMapEditor, response: &Response) -> Option<bool> {
    if is_held(&editor.key_bindings.place_block, response) {
        return Some(false);
    }
    is_held(&editor.key_bindings.remove_block, response).then_some(true)
}

pub fn is_held(binding: &InputBinding, response: &Response) -> bool {
    match binding {
        InputBinding::MouseButton(button) => response.dragged_by(*button),
        InputBinding::Key(key) => {
            response.hovered()
                && !response.ctx.wants_keyboard_input()
                && response.ctx.input().key_down(*key)
        }
    }
}

fn modifiers(response: &Response) -> Modifiers {
    response.ctx.input().modifiers
}

/// Objects follow the tile grid unless pixels are asked for.
fn grid_step(editor: &CelesteMapEditor, modifiers: Modifiers) -> f32 {
    let precise = modifiers.command || modifiers.ctrl;
    if precise != editor.pixel_precision {
        1.0
    } else {
        TILE_PX
    }
}

fn snap(v: Vec2, step: f32) -> Vec2 {
    vec2((v.x / step).round() * step, (v.y / step).round() * step)
}

fn start(editor: &mut CelesteMapEditor, response: &Response, erase: bool) {
    let Some(p) = editor.pointer else { return };
    if erase && matches!(editor.key_bindings.remove_block, InputBinding::MouseButton(_)) {
        editor.gesture = Some(Gesture::RightPress { from: p });
        return;
    }
    editor.gesture = Some(match editor.tool {
        Tool::Select => start_select(editor, response, p, erase),
        Tool::Area => start_area(editor, p, erase, modifiers(response).alt),
        Tool::Place if erase || editor.placing.is_none() => start_select(editor, response, p, true),
        Tool::Place => start_place(editor, response, p),
        Tool::Rooms => start_rooms(editor, p, erase, modifiers(response).shift),
        Tool::Fill => fill(editor, p, erase, modifiers(response).alt),
        Tool::Plan => start_plan(editor, p, erase, modifiers(response).shift),
        Tool::Decor => Gesture::Ignored,
        _ => start_tiles(editor, p, erase),
    });
    update(editor, response);
}

pub fn target_room(editor: &mut CelesteMapEditor, p: Pos2) -> Option<usize> {
    if !editor.view.all_rooms {
        return editor.current_room().map(|_| editor.current_room);
    }
    let room = editor.map.as_ref()?.room_at(p)?;
    editor.go_to_room(room);
    Some(room)
}

fn start_tiles(editor: &mut CelesteMapEditor, p: Pos2, erase: bool) -> Gesture {
    let Some(room) = target_room(editor, p) else { return Gesture::Ignored };
    let tile = if erase { EMPTY_TILE } else { editor.tile() };
    let Some(map) = &mut editor.map else { return Gesture::Ignored };
    let cell = map.rooms[room].tiles(editor.tile_layer).unbounded_cell_at(p);
    map.begin(if erase { "Erase tiles" } else { "Draw tiles" });
    match editor.tool {
        Tool::Brush => Gesture::Paint { room, tile, last: cell },
        _ => Gesture::Shape { room, tile, from: cell },
    }
}

fn start_area(editor: &mut CelesteMapEditor, p: Pos2, drop: bool, copies: bool) -> Gesture {
    if drop {
        editor.area = None;
        return Gesture::Ignored;
    }
    let Some(room) = target_room(editor, p) else {
        editor.area = None;
        return Gesture::Ignored;
    };
    let Some(map) = &mut editor.map else { return Gesture::Ignored };
    let cell = map.rooms[room].fg.unbounded_cell_at(p);
    if let Some(start) = editor.area.filter(|area| area.room == room && area.cells.contains(cell)) {
        if editor.reference.as_ref().is_some_and(|reference| reference.shown) {
            return Gesture::Ignored;
        }
        map.begin(if copies { "Copy area" } else { "Move area" });
        return Gesture::MoveArea { from: p, start, applied: (0, 0), copies };
    }
    editor.area = None;
    Gesture::DrawArea { room, from: cell }
}

fn fill(editor: &mut CelesteMapEditor, p: Pos2, erase: bool, everywhere: bool) -> Gesture {
    let Some(room) = target_room(editor, p) else { return Gesture::Ignored };
    let tile = if erase { EMPTY_TILE } else { editor.tile() };
    let (layer, assets) = (editor.tile_layer, editor.assets.as_ref());
    let Some(map) = &mut editor.map else { return Gesture::Ignored };
    let grid = map.rooms[room].tiles(layer);
    if let Some(cell) = grid.cell_at(p) {
        if everywhere {
            editor.replace_tiles(room, cell, tile);
            return Gesture::Ignored;
        }
        let cells = connected_cells(cell, grid.size(), |cell| grid.get(cell));
        map.begin("Fill tiles");
        map.paint_tiles(room, layer, &cells, tile, assets);
        map.commit(assets);
    }
    Gesture::Ignored
}

fn start_select(
    editor: &mut CelesteMapEditor,
    response: &Response,
    p: Pos2,
    edit_only: bool,
) -> Gesture {
    if !edit_only {
        if let Some((edges, original)) = grabbed_edges(editor, p) {
            if let Some(map) = &mut editor.map {
                map.begin("Resize");
            }
            return Gesture::Resize { from: p, edges, original };
        }
    }
    let held = modifiers(response);
    let layers = editor.selectable_layers();
    let room = target_room(editor, p);
    let assets = editor.assets.as_ref();
    let part = room.zip(editor.map.as_ref()).and_then(|(room, map)| {
        map.rooms[room].part_at(p, &layers, &editor.groups.hidden, assets)
    });
    let Some((room, part)) = room.zip(part) else {
        let kept = if held.shift { editor.selection.parts.clone() } else { Vec::new() };
        if !held.shift {
            editor.selection.clear();
        }
        return Gesture::Lasso { from: p, kept };
    };
    if edit_only {
        editor.selection.set(room, vec![part]);
        editor.tool = Tool::Select;
        return Gesture::Ignored;
    }
    if held.shift {
        editor.selection.toggle(room, part);
        return Gesture::Ignored;
    }
    if !editor.selection.contains(room, part) {
        editor.selection.set(room, vec![part]);
    }
    if let Some(map) = &mut editor.map {
        map.begin(if held.alt { "Copy" } else { "Move" });
    }
    if held.alt {
        let from = editor.selection_corner();
        duplicate_selection(editor);
        editor.remember_copy(from);
    }
    Gesture::Move { from: p, applied: Vec2::ZERO }
}

/// Edges of the only selected object, when it can be resized from under the cursor.
fn grabbed_edges(editor: &CelesteMapEditor, p: Pos2) -> Option<([i8; 2], Value)> {
    let [part] = editor.selection.parts[..] else { return None };
    let (item, rect) = editor.selected_item_rect(part)?;
    let sides = editor.resizable_sides(part.item, item);
    let edges = edges_at(editor.camera.rect_to_screen(rect), editor.camera.to_screen(p), sides)?;
    Some((edges, item.clone()))
}

/// Which sides of the rect are within reach, as directions.
pub fn edges_at(rect: Rect, p: Pos2, sides: [bool; 2]) -> Option<[i8; 2]> {
    if !rect.expand(HANDLE_REACH * 0.5).contains(p) {
        return None;
    }
    let near = |p: f32, min: f32, max: f32| {
        let reach = HANDLE_REACH.min((max - min) / 3.0);
        if p - min < reach {
            -1
        } else if max - p < reach {
            1
        } else {
            0
        }
    };
    let edges = [
        if sides[0] { near(p.x, rect.min.x, rect.max.x) } else { 0 },
        if sides[1] { near(p.y, rect.min.y, rect.max.y) } else { 0 },
    ];
    (edges != [0, 0]).then_some(edges)
}

fn start_place(editor: &mut CelesteMapEditor, response: &Response, p: Pos2) -> Gesture {
    let Some(placing) = editor.placing.clone() else { return Gesture::Ignored };
    let Some(room) = target_room(editor, p) else { return Gesture::Ignored };
    let step = grid_step(editor, modifiers(response));
    let Some(map) = &mut editor.map else { return Gesture::Ignored };
    let origin = map.rooms[room].bounds.min;
    let at = placement_position(p - origin, placing.shape, step);

    let mut item = placing.item;
    item["x"] = tidy_number(at.x);
    item["y"] = tidy_number(at.y);
    if let Some(group) = editor.groups.active {
        groups::put(&mut item, group);
    }
    let nodes = placing.nodes.max((placing.shape == Shape::Line) as usize);
    for i in 0..nodes {
        let x = tidy_number(at.x + (i + 1) as f32 * TILE_PX * 2.0);
        children_mut(&mut item).push(json!({ "__name": "node", "x": x, "y": tidy_number(at.y) }));
    }
    map.begin(&say("Place {}", &[&language::name(&placing.name)]));
    let assets = editor.assets.as_ref();
    let id = map.edit("Place", assets, |document| {
        document.level_mut(room).map(|level| items::add(level, placing.layer, item))
    });
    let Some(id) = id else { return Gesture::Ignored };
    let part = Part { item: id, node: None };
    editor.selection.set(room, vec![part]);
    editor.remember_placed();
    if modifiers(response).shift && placing.shape == Shape::Point {
        let size = editor.selected_item_rect(part).map_or(Vec2::splat(TILE_PX), |(_, rect)| rect.size());
        let step = (size / TILE_PX).round().max(Vec2::splat(1.0)) * TILE_PX;
        return Gesture::Trail { room, first: origin + at, step, done: vec![(0, 0)] };
    }
    Gesture::Place { from: (origin + at), room, id, shape: placing.shape }
}

/// Sized objects start on the cell under the cursor, the others on the closest corner.
pub fn placement_position(p: Vec2, shape: Shape, step: f32) -> Vec2 {
    if shape == Shape::Rectangle {
        return vec2((p.x / step).floor() * step, (p.y / step).floor() * step);
    }
    snap(p, step)
}

fn start_plan(editor: &mut CelesteMapEditor, p: Pos2, drop: bool, again: bool) -> Gesture {
    if drop {
        (editor.plans.held, editor.plans.chosen) = (None, None);
        return Gesture::Ignored;
    }
    if editor.plans.held.is_some() {
        let Some((room, cell)) = editor.spot_of_held() else {
            editor.tell("Plans go in a room");
            return Gesture::Ignored;
        };
        let plan = editor.plans.held.as_ref().map(|held| held.plan.clone());
        plan.into_iter().for_each(|plan| editor.add_plan(room, plan, cell));
        editor.go_to_room(room);
        if !again {
            editor.plans.held = None;
        }
        return Gesture::Ignored;
    }
    editor.plans.chosen = editor.plan_at(p);
    if let Some(chosen) = editor.plans.chosen {
        editor.go_to_room(chosen.0);
        let start = editor.chosen_plan().map(plans::cells).map(|cells| (cells.x, cells.y));
        if let Some(map) = &mut editor.map {
            map.begin("Move plan");
        }
        return Gesture::MovePlan { from: p, start: start.unwrap_or_default() };
    }
    let Some(room) = target_room(editor, p) else { return Gesture::Ignored };
    let from = editor.map.as_ref().map(|map| map.rooms[room].fg.unbounded_cell_at(p));
    Gesture::SketchPlan { room, from: from.unwrap_or_default() }
}

/// Cells of the plan being drawn, once the mouse has moved.
pub fn sketched_cells(editor: &CelesteMapEditor, room: usize, from: Cell) -> Option<Cells> {
    let (p, map) = editor.pointer.or(editor.last_pointer).zip(editor.map.as_ref())?;
    let grid = &map.rooms.get(room)?.fg;
    let to = grid.unbounded_cell_at(p);
    (from != to).then(|| Cells::between(from, to).within(grid.size()))?
}

fn start_rooms(editor: &mut CelesteMapEditor, p: Pos2, edit_only: bool, several: bool) -> Gesture {
    let camera = editor.camera;
    if several {
        let under = editor.map.as_ref().and_then(|map| map.room_at(p));
        let Some(room) = under else {
            return Gesture::LassoRooms { from: p, kept: editor.selected_rooms() };
        };
        editor.toggle_room(room);
        return Gesture::Ignored;
    }
    let Some(map) = &mut editor.map else { return Gesture::Ignored };
    if let Some(room) = map.rooms.get(editor.current_room).filter(|_| !edit_only) {
        let rect = camera.rect_to_screen(room.bounds);
        if let Some(edges) = edges_at(rect, camera.to_screen(p), [true; 2]) {
            let original = room.bounds;
            map.begin("Resize room");
            return Gesture::ResizeRoom { from: p, edges, original };
        }
    }
    let Some(room) = map.room_at(p) else {
        map.begin("New room");
        return Gesture::NewRoom { from: p };
    };
    editor.choose_room(room);
    if edit_only {
        return Gesture::Ignored;
    }
    if let Some(map) = &mut editor.map {
        map.begin("Move room");
    }
    Gesture::MoveRoom { from: p, applied: Vec2::ZERO }
}

fn update(editor: &mut CelesteMapEditor, response: &Response) {
    let Some(p) = editor.pointer else { return };
    let Some(mut gesture) = editor.gesture.take() else { return };
    let held = modifiers(response);
    let step = grid_step(editor, held);
    if let Gesture::RightPress { from } = gesture {
        let moved = (editor.camera.to_screen(p) - editor.camera.to_screen(from)).length() > STILL;
        let erases = editor.tool.paints_tiles() && !editor.read_only();
        gesture = match (moved, erases) {
            (false, _) => gesture,
            (true, true) if editor.tool == Tool::Fill => Gesture::Ignored,
            (true, true) => start_tiles(editor, from, true),
            (true, false) => Gesture::Ignored,
        };
    }

    match &mut gesture {
        Gesture::Paint { room, tile, last } => {
            let layer = editor.tile_layer;
            let size = editor.brush_size;
            let Some(map) = &mut editor.map else { return };
            let grid = map.rooms[*room].tiles(layer);
            let cell = grid.unbounded_cell_at(p);
            let cells = within(
                line_cells(*last, cell).into_iter().flat_map(|c| brush_cells(c, size)),
                grid.size(),
            );
            map.paint_tiles(*room, layer, &cells, *tile, editor.assets.as_ref());
            *last = cell;
        }
        Gesture::Move { from, applied } => {
            let mut wanted = snap(p - *from, step);
            if held.shift {
                let horizontal = wanted.x.abs() >= wanted.y.abs();
                wanted = if horizontal { vec2(wanted.x, 0.0) } else { vec2(0.0, wanted.y) };
            }
            let delta = wanted - *applied;
            if delta != Vec2::ZERO && !moves_whole_objects(editor) {
                editor.edit_selection("Move", |level, parts| items::translate(level, parts, delta));
            }
            *applied = wanted;
        }
        Gesture::DrawArea { room, from } => {
            let Some(map) = &editor.map else { return };
            let grid = &map.rooms[*room].fg;
            let cells = Cells::between(*from, grid.unbounded_cell_at(p)).within(grid.size());
            editor.area = cells.map(|cells| Area { room: *room, cells });
        }
        Gesture::MoveArea { from, start, applied, copies } => {
            let moved = (p - *from) / TILE_PX;
            let wanted = (moved.x.round() as i32, moved.y.round() as i32);
            if wanted != *applied {
                editor.drag_area(*start, wanted, *copies);
                *applied = wanted;
            }
        }
        Gesture::Trail { room, first, step, done } => {
            extend_trail(editor, *room, *first, *step, p, done);
        }
        Gesture::Resize { from, edges, original } => {
            let delta = snap(p - *from, step) * vec2(edges[0].abs() as f32, edges[1].abs() as f32);
            if let [part] = editor.selection.parts[..] {
                let minimum = editor.minimum_size(part.item, original);
                let mut resized = original.clone();
                items::resize(&mut resized, delta, edges[0] < 0, edges[1] < 0, minimum);
                editor.replace_item("Resize", part.item, resized);
            }
        }
        Gesture::Place { from, room, id, shape } => {
            size_placed(editor, *from, *room, *id, *shape, p, step);
        }
        Gesture::MoveRoom { from, applied } => {
            let wanted = snap(p - *from, step.max(TILE_PX));
            let delta = wanted - *applied;
            if delta != Vec2::ZERO {
                let moved = editor.selected_rooms();
                editor.edit("Move room", |doc| rooms::translate(doc, &moved, delta));
                *applied = wanted;
            }
        }
        Gesture::ResizeRoom { from, edges, original } => {
            let new = rooms::snapped(dragged_rect(*original, *edges, p - *from));
            let room = editor.current_room;
            if editor.current_room().is_some_and(|r| r.bounds != new) {
                let level = editor.level_before_gesture(room);
                editor.edit("Resize room", |document| {
                    if let Some((target, level)) = document.level_mut(room).zip(level) {
                        *target = level;
                        rooms::set_bounds(target, new);
                    }
                });
            }
        }
        Gesture::MovePlan { from, start } => {
            let moved = (p - *from) / TILE_PX;
            let cell = (start.0 + moved.x.round() as i32, start.1 + moved.y.round() as i32);
            let plan = editor.plans.chosen.zip(editor.chosen_plan().map(plans::cells));
            if let Some((chosen, _)) = plan.filter(|(_, cells)| (cells.x, cells.y) != cell) {
                editor.change_plan("Move plan", chosen, |plan| plans::put_at(plan, cell));
            }
        }
        Gesture::Shape { .. }
        | Gesture::RightPress { .. }
        | Gesture::SketchPlan { .. }
        | Gesture::Lasso { .. }
        | Gesture::LassoRooms { .. }
        | Gesture::NewRoom { .. }
        | Gesture::Ignored => {}
    }
    editor.gesture = Some(gesture);
}

/// Places objects up to the cursor, once in each cell of their own grid.
fn extend_trail(
    editor: &mut CelesteMapEditor,
    room: usize,
    first: Pos2,
    step: Vec2,
    p: Pos2,
    done: &mut Vec<Cell>,
) {
    let Some(placing) = editor.placing.clone() else { return };
    let Some(bounds) = editor.map.as_ref().map(|map| map.rooms[room].bounds) else { return };
    let at = (p - first) / step;
    let last = done.last().copied().unwrap_or_default();
    for cell in line_cells(last, (at.x.round() as i32, at.y.round() as i32)) {
        let place = first + vec2(cell.0 as f32, cell.1 as f32) * step;
        if done.contains(&cell) || !bounds.expand(0.5).contains(place) {
            continue;
        }
        done.push(cell);
        let mut item = placing.item.clone();
        item["x"] = tidy_number(place.x - bounds.min.x);
        item["y"] = tidy_number(place.y - bounds.min.y);
        if let Some(group) = editor.groups.active {
            groups::put(&mut item, group);
        }
        let added = editor.edit("Place", |document| {
            document.level_mut(room).map(|level| items::add(level, placing.layer, item))
        });
        if let Some(item) = added.flatten() {
            editor.selection.parts.push(Part { item, node: None });
        }
    }
}

fn dragged_rect(rect: Rect, edges: [i8; 2], delta: Vec2) -> Rect {
    let mut rect = rect;
    match edges[0] {
        -1 => rect.min.x = (rect.min.x + delta.x).min(rect.max.x - TILE_PX),
        1 => rect.max.x = (rect.max.x + delta.x).max(rect.min.x + TILE_PX),
        _ => {}
    }
    match edges[1] {
        -1 => rect.min.y = (rect.min.y + delta.y).min(rect.max.y - TILE_PX),
        1 => rect.max.y = (rect.max.y + delta.y).max(rect.min.y + TILE_PX),
        _ => {}
    }
    rect
}

fn size_placed(
    editor: &mut CelesteMapEditor,
    from: Pos2,
    room: usize,
    id: ItemId,
    shape: Shape,
    p: Pos2,
    step: f32,
) {
    let Some(item) = editor.item(room, id).cloned() else { return };
    let mut sized = item.clone();
    match shape {
        Shape::Point => return,
        Shape::Line => {
            if (p - from).length() < TILE_PX {
                return;
            }
            let origin = editor.map.as_ref().map(|m| m.rooms[room].bounds.min).unwrap_or_default();
            let end = snap(p - origin, step);
            if let Some(node) = children_mut(&mut sized).first_mut() {
                node["x"] = tidy_number(end.x);
                node["y"] = tidy_number(end.y);
            }
        }
        Shape::Rectangle => {
            let minimum = editor.minimum_size(id, &item);
            let drag = p - from;
            let corner = |v: f32| (v / step).floor() * step + step;
            let size = vec2(corner(drag.x), corner(drag.y)).max(minimum);
            for (key, value) in [("width", size.x), ("height", size.y)] {
                if item[key].is_number() {
                    sized[key] = tidy_number(value);
                }
            }
        }
    }
    if sized != item {
        editor.replace_item("Place", id, sized);
    }
}

fn finish(editor: &mut CelesteMapEditor) {
    let Some(gesture) = editor.gesture.take() else { return };
    let pointer = editor.pointer;
    match gesture {
        Gesture::Shape { room, tile, from } => {
            let cells = shape_cells(editor, room, from);
            let (layer, assets) = (editor.tile_layer, editor.assets.as_ref());
            if let Some(map) = &mut editor.map {
                map.paint_tiles(room, layer, &cells, tile, assets);
            }
        }
        Gesture::Move { applied, .. } if moves_whole_objects(editor) && applied != Vec2::ZERO => {
            if let Some(map) = &mut editor.map {
                map.begin("Move");
            }
            editor.edit_selection("Move", |level, parts| items::translate(level, parts, applied));
            match editor.room_under_selection() {
                Some(room) if editor.drops_change_room => editor.move_to_room(room),
                Some(_) => editor.dropped = Some(editor.selection.clone()),
                None => {}
            }
        }
        Gesture::RightPress { from } => {
            let at = editor.camera.to_screen(from);
            context::open(editor, at, from);
            return;
        }
        Gesture::MovePlan { .. } => editor.give_plan_to_room_below(),
        Gesture::SketchPlan { room, from } => {
            if let Some(cells) = sketched_cells(editor, room, from) {
                editor.sketch_plan(room, cells);
            }
        }
        Gesture::Lasso { from, kept } => {
            if let Some(p) = pointer {
                select_area(editor, Rect::from_two_pos(from, p), kept);
            }
        }
        Gesture::LassoRooms { from, kept } => {
            if let Some(p) = pointer {
                editor.select_rooms_in(Rect::from_two_pos(from, p), kept);
            }
        }
        Gesture::NewRoom { from } => {
            let drawn = pointer.map(|p| rooms::snapped(Rect::from_two_pos(from, p)));
            let bounds = drawn.filter(|r| r.width() > TILE_PX * 2.0 || r.height() > TILE_PX * 2.0);
            if let Some(bounds) = bounds {
                editor.add_room(bounds);
            }
        }
        _ => {}
    }
    editor.commit();
}

/// Whole objects slide on screen and only change the room once released.
fn moves_whole_objects(editor: &CelesteMapEditor) -> bool {
    editor.selection.parts.iter().all(|part| part.node.is_none())
}

/// How far the selection is from where the map still has it.
pub fn pending_move(editor: &CelesteMapEditor) -> Option<Vec2> {
    match editor.gesture {
        Some(Gesture::Move { applied, .. }) if moves_whole_objects(editor) => Some(applied),
        _ => None,
    }
}

/// Cells the shape being dragged would change.
pub fn shape_cells(editor: &CelesteMapEditor, room: usize, from: Cell) -> Vec<(usize, usize)> {
    let Some((p, map)) = editor.pointer.or(editor.last_pointer).zip(editor.map.as_ref()) else {
        return Vec::new();
    };
    let grid = map.rooms[room].tiles(editor.tile_layer);
    let to = grid.unbounded_cell_at(p);
    let cells = match editor.tool {
        Tool::Line => {
            let brush = |cell| brush_cells(cell, editor.brush_size);
            line_cells(from, to).into_iter().flat_map(brush).collect()
        }
        tool => {
            let to = if editor.regular_shape { regular(from, to) } else { to };
            match tool {
                Tool::Ellipse => ellipse_cells(from, to, editor.outline_only),
                _ => rectangle_cells(from, to, editor.outline_only),
            }
        }
    };
    within(cells, grid.size())
}

fn select_area(editor: &mut CelesteMapEditor, area: Rect, mut kept: Vec<Part>) {
    if area.width() < 2.0 && area.height() < 2.0 {
        return;
    }
    let layers = editor.selectable_layers();
    let center = area.center();
    let assets = editor.assets.as_ref();
    let Some(map) = &editor.map else { return };
    let room = match editor.view.all_rooms {
        true => map.room_at(center).unwrap_or(editor.current_room),
        false => editor.current_room,
    };
    let Some(found) = map.rooms.get(room).map(|r| r.parts_in(area, &layers, &editor.groups.hidden, assets)) else {
        return;
    };
    if editor.selection.room != room {
        kept.clear();
    }
    kept.extend(found.into_iter().filter(|part| !kept.contains(part)).collect::<Vec<_>>());
    editor.selection.set(room, kept);
    editor.go_to_room(room);
}

/// Takes the tile or object under the cursor as the next thing to draw.
pub fn pick(editor: &mut CelesteMapEditor) {
    let Some(p) = editor.pointer else { return };
    let layers = editor.selectable_layers();
    let Some(map) = &editor.map else { return };
    let Some(room) = map.room_at(p).map(|i| &map.rooms[i]) else { return };

    if !editor.tool.paints_tiles() {
        if let Some(part) = room.part_at(p, &layers, &editor.groups.hidden, editor.assets.as_ref()) {
            let Some(item) = items::item(&room.level, part.item).cloned() else { return };
            editor.place_copy_of(part.item.layer, item);
            return;
        }
    }
    for layer in [TileLayer::Foreground, TileLayer::Background] {
        let tile = room.tiles(layer).cell_at(p).map(|cell| room.tiles(layer).get(cell));
        if let Some(tile) = tile.filter(|t| *t != EMPTY_TILE) {
            editor.tile_layer = layer;
            editor.set_tile(tile);
            if !editor.tool.paints_tiles() {
                editor.tool = Tool::Brush;
            }
            return;
        }
    }
}

fn duplicate_selection(editor: &mut CelesteMapEditor) {
    let Some(copies) = editor.selected_objects() else { return };
    let added = editor.edit_selection("Copy", |level, _| {
        copies.into_iter().map(|(layer, item)| items::add(level, layer, item)).collect::<Vec<_>>()
    });
    if let Some(added) = added {
        let parts = added.into_iter().map(|item| Part { item, node: None }).collect();
        editor.selection.parts = parts;
    }
}

pub fn handle_keys(editor: &mut CelesteMapEditor, ctx: &egui::Context) {
    let (events, modifiers) = {
        let input = ctx.input();
        (input.events.clone(), input.modifiers)
    };
    for event in events {
        match event {
            egui::Event::Copy => copy(editor, ctx),
            egui::Event::Cut if editor.read_only() => copy(editor, ctx),
            egui::Event::Cut => {
                copy(editor, ctx);
                delete_selection(editor);
            }
            egui::Event::Paste(text) => paste(editor, &text),
            egui::Event::Text(text) if text == "[" || text == "-" => resize_brush(editor, -1),
            // `=` is `+` without Shift.
            egui::Event::Text(text) if ["]", "+", "="].contains(&text.as_str()) => resize_brush(editor, 1),
            egui::Event::Text(text) if text == "?" => editor.dialog = Some(Dialog::Shortcuts),
            egui::Event::Key { key, pressed: true, modifiers } if !editor.is_bound(key, modifiers) => {
                press(editor, key, modifiers)
            }
            _ => {}
        }
    }
    editor.outline_only = modifiers.shift;
    editor.regular_shape = modifiers.alt;
}

fn resize_brush(editor: &mut CelesteMapEditor, by: i32) {
    editor.brush_size = (editor.brush_size + by).clamp(1, 9);
}

fn press(editor: &mut CelesteMapEditor, key: Key, held: Modifiers) {
    if held.command || held.ctrl {
        match key {
            Key::K => editor.dialog = Some(Dialog::Palette(Default::default())),
            Key::N => editor.dialog = Some(Dialog::NewProject(Default::default())),
            Key::W => editor.request(Action::Close),
            Key::Z if held.shift => editor.redo(),
            Key::Z => editor.undo(),
            Key::Y => editor.redo(),
            Key::G if held.shift => editor.ungroup_selection(),
            Key::G => editor.group_selection(),
            Key::D => duplicate(editor),
            Key::F => {
                editor.tool = Tool::Place;
                editor.search_focus = true;
            }
            Key::A => select_all(editor),
            _ => {}
        }
        return;
    }
    if let Some(slot) = digit(key) {
        editor.use_favorite(slot);
        return;
    }
    if !held.shift {
        if let Some(tool) = Tool::ALL.into_iter().find(|tool| tool.key() == key) {
            editor.tool = tool;
            return;
        }
    }
    match key {
        Key::F5 if held.shift => editor.play(PlayFrom::Beginning),
        Key::F5 => editor.play(PlayFrom::Room),
        Key::F6 => editor.play(PlayFrom::Cursor),
        Key::Tab => editor.toggle_reference(),
        Key::C => editor.view.player = !editor.view.player,
        Key::S => editor.tool = editor.last_tools[1],
        Key::Z => editor.show_work(),
        Key::H if !held.shift => editor.panels_hidden = !editor.panels_hidden,
        // The menu that is open closes, and nothing else.
        Key::Escape if editor.context.is_some() => {}
        Key::Escape if editor.tool == Tool::Place && editor.placing.is_some() && editor.gesture.is_none() => {
            editor.placing = None;
        }
        Key::Escape if editor.tool == Tool::Plan && editor.gesture.is_none() => {
            match editor.plans.held.take() {
                Some(_) => {}
                None => editor.plans.chosen = None,
            }
        }
        Key::Escape => {
            editor.area = None;
            editor.cancel_gesture();
            editor.selection.clear();
        }
        Key::Delete | Key::Backspace if editor.tool == Tool::Rooms => editor.delete_rooms(),
        Key::Delete | Key::Backspace => delete_selection(editor),
        Key::I => pick(editor),
        Key::F => editor.swap_decals(),
        Key::N => add_node(editor),
        Key::R => transform(editor, "rotate", if held.shift { -1.0 } else { 1.0 }),
        Key::H if held.shift && editor.tool == Tool::Plan => editor.flip_held_plan(),
        Key::H if held.shift => transform(editor, "flip", 0.0),
        Key::V if held.shift => transform(editor, "flip", 1.0),
        Key::T => editor.tile_layer = other_layer(editor.tile_layer),
        Key::X => editor.pixel_precision = !editor.pixel_precision,
        Key::ArrowLeft if held.alt => editor.go_beside(vec2(-1.0, 0.0)),
        Key::ArrowRight if held.alt => editor.go_beside(vec2(1.0, 0.0)),
        Key::ArrowUp if held.alt => editor.go_beside(vec2(0.0, -1.0)),
        Key::ArrowDown if held.alt => editor.go_beside(vec2(0.0, 1.0)),
        Key::ArrowLeft => nudge(editor, vec2(-1.0, 0.0), held),
        Key::ArrowRight => nudge(editor, vec2(1.0, 0.0), held),
        Key::ArrowUp => nudge(editor, vec2(0.0, -1.0), held),
        Key::ArrowDown => nudge(editor, vec2(0.0, 1.0), held),
        _ => {}
    }
}

fn digit(key: Key) -> Option<usize> {
    use Key::*;
    [Num1, Num2, Num3, Num4, Num5, Num6, Num7, Num8, Num9].iter().position(|k| *k == key)
}

pub fn other_layer(layer: TileLayer) -> TileLayer {
    match layer {
        TileLayer::Foreground => TileLayer::Background,
        TileLayer::Background => TileLayer::Foreground,
    }
}

fn nudge(editor: &mut CelesteMapEditor, direction: Vec2, held: Modifiers) {
    if let Some((start, map)) = editor.area.filter(|_| editor.tool == Tool::Area).zip(editor.map.as_mut()) {
        map.begin("Move area");
        editor.drag_area(start, (direction.x as i32, direction.y as i32), false);
        editor.commit();
        return;
    }
    if editor.tool == Tool::Plan {
        editor.nudge_plan((direction.x as i32, direction.y as i32));
        return;
    }
    if editor.tool == Tool::Rooms {
        let moved = editor.selected_rooms();
        editor.edit("Move room", |doc| rooms::translate(doc, &moved, direction * TILE_PX));
        return;
    }
    let step = if held.shift != editor.pixel_precision { 1.0 } else { TILE_PX };
    editor.edit_selection("Move", |level, parts| items::translate(level, parts, direction * step));
}

pub fn delete_selection(editor: &mut CelesteMapEditor) {
    if editor.tool == Tool::Area {
        editor.clear_area();
        return;
    }
    if editor.tool == Tool::Plan {
        editor.remove_plan();
        return;
    }
    editor.edit_selection("Delete", items::remove);
    editor.selection.clear();
}

pub fn copy(editor: &mut CelesteMapEditor, ctx: &egui::Context) {
    let clipping = match editor.tool {
        Tool::Area => editor.area_piece().map(Clipping::Area),
        Tool::Rooms => {
            let levels = editor.selected_rooms().into_iter().filter_map(|room| editor.level(room));
            Some(Clipping::Rooms(levels.cloned().collect()))
        }
        _ => editor
            .level(editor.selection.room)
            .and_then(|level| Clipping::objects(level, editor.selection.items())),
    };
    if let Some(clipping) = clipping {
        let text = clipping.to_text();
        ctx.output().copied_text = text.clone();
        editor.copied = Some(text);
    }
}

pub fn paste(editor: &mut CelesteMapEditor, text: &str) {
    match Clipping::parse(text) {
        Some(Clipping::Area(piece)) => {
            let Some(p) = editor.pointer.or(editor.last_pointer) else { return };
            let Some(room) = target_room(editor, p) else { return };
            let at = editor.map.as_ref().map(|map| map.rooms[room].fg.unbounded_cell_at(p));
            editor.put_piece("Paste area", room, &piece, at.unwrap_or_default());
        }
        Some(Clipping::Rooms(levels)) => editor.paste_rooms(levels),
        Some(Clipping::Room(level)) => editor.paste_rooms(vec![level]),
        Some(Clipping::Objects(objects)) => {
            let Some(p) = editor.pointer.or(editor.last_pointer) else { return };
            let Some(room) = target_room(editor, p) else { return };
            let step = if editor.pixel_precision { 1.0 } else { TILE_PX };
            let target = p - editor.map.as_ref().unwrap().rooms[room].bounds.min;
            editor.add_objects("Paste", room, placed_at(objects, target, step));
        }
        None => {}
    }
}

pub fn duplicate(editor: &mut CelesteMapEditor) {
    if editor.tool == Tool::Rooms {
        editor.duplicate_rooms();
        return;
    }
    if editor.tool == Tool::Area {
        editor.duplicate_area();
        return;
    }
    if editor.tool == Tool::Plan {
        editor.duplicate_plan();
        return;
    }
    let Some(mut copies) = editor.selected_objects() else { return };
    let (from, offset) = (editor.selection_corner(), editor.copy_offset());
    for (_, item) in &mut copies {
        items::shift_with_nodes(item, offset);
    }
    editor.add_objects("Duplicate", editor.selection.room, copies);
    editor.remember_copy(from);
}

pub fn select_all(editor: &mut CelesteMapEditor) {
    if editor.tool == Tool::Rooms {
        editor.chosen_rooms = (0..editor.map.as_ref().map_or(0, |map| map.rooms.len())).collect();
        return;
    }
    let layers = editor.selectable_layers();
    let room = editor.current_room;
    let Some(all) = editor.current_room().map(|r| {
        let items = &r.objects(editor.assets.as_ref()).items;
        let hidden = &editor.groups.hidden;
        let chosen = items
            .iter()
            .filter(|item| layers.contains(&item.id.layer) && r.shows(item.id, hidden));
        chosen.map(|item| Part { item: item.id, node: None }).collect()
    }) else {
        return;
    };
    editor.selection.set(room, all);
    editor.tool = Tool::Select;
}

pub fn add_node(editor: &mut CelesteMapEditor) {
    let Some(part) = editor.selection.parts.first().copied() else { return };
    let added = editor.edit_selection("Add node", |level, _| {
        items::add_node(level, part.item, vec2(TILE_PX * 2.0, 0.0))
    });
    if let Some(Some(node)) = added {
        editor.selection.parts = vec![Part { node: Some(node), ..part }];
    }
}

/// Turns or mirrors objects the way their plugin wants, decals directly.
pub fn transform(editor: &mut CelesteMapEditor, action: &str, argument: f64) {
    let ids: Vec<ItemId> = editor.selection.items().collect();
    let changed: Vec<(ItemId, Value)> = ids
        .into_iter()
        .filter_map(|id| Some((id, editor.transformed(id, action, argument)?)))
        .collect();
    if changed.is_empty() {
        return;
    }
    let label = if action == "flip" { "Flip" } else { "Rotate" };
    editor.edit_selection(label, |level, _| {
        for (id, new) in changed {
            if let Some(item) = items::item_mut(level, id) {
                *item = new;
            }
        }
    });
}

pub fn transformed_decal(decal: &Value, action: &str, argument: f64) -> Value {
    let mut decal = decal.clone();
    if action == "flip" {
        let axis = if argument == 0.0 { "scaleX" } else { "scaleY" };
        let scale = decal[axis].as_f64().unwrap_or(1.0) as f32;
        decal[axis] = tidy_number(-scale);
        return decal;
    }
    let angle = decal["rotation"].as_f64().unwrap_or(0.0) + argument * 90.0;
    decal["rotation"] = tidy_number(angle.rem_euclid(360.0) as f32);
    decal
}

fn within(cells: impl IntoIterator<Item = Cell>, size: (usize, usize)) -> Vec<(usize, usize)> {
    let mut inside: Vec<(usize, usize)> = cells
        .into_iter()
        .filter_map(|(x, y)| Some((usize::try_from(x).ok()?, usize::try_from(y).ok()?)))
        .filter(|(x, y)| *x < size.0 && *y < size.1)
        .collect();
    inside.sort_unstable();
    inside.dedup();
    inside
}

pub fn brush_cells((x, y): Cell, size: i32) -> impl Iterator<Item = Cell> {
    let start = -(size - 1) / 2;
    (start..start + size).flat_map(move |dy| (start..start + size).map(move |dx| (x + dx, y + dy)))
}

fn rectangle_cells(a: Cell, b: Cell, outline: bool) -> Vec<Cell> {
    let (left, right) = (a.0.min(b.0), a.0.max(b.0));
    let (top, bottom) = (a.1.min(b.1), a.1.max(b.1));
    let on_edge = |x: i32, y: i32| x == left || x == right || y == top || y == bottom;
    (top..=bottom)
        .flat_map(|y| (left..=right).map(move |x| (x, y)))
        .filter(|&(x, y)| !outline || on_edge(x, y))
        .collect()
}

/// The corner that makes both sides as long as the longest.
fn regular(from: Cell, to: Cell) -> Cell {
    let (width, height) = (to.0 - from.0, to.1 - from.1);
    let side = width.abs().max(height.abs());
    let toward = |length: i32| if length < 0 { -side } else { side };
    (from.0 + toward(width), from.1 + toward(height))
}

/// Cells whose center is in the ellipse that fits between two corners.
fn ellipse_cells(a: Cell, b: Cell, outline: bool) -> Vec<Cell> {
    let (left, right) = (a.0.min(b.0), a.0.max(b.0));
    let (top, bottom) = (a.1.min(b.1), a.1.max(b.1));
    let center = ((left + right) as f32 / 2.0, (top + bottom) as f32 / 2.0);
    let radius = ((right - left + 1) as f32 / 2.0, (bottom - top + 1) as f32 / 2.0);
    let inside = |x: i32, y: i32| {
        let (x, y) = ((x as f32 - center.0) / radius.0, (y as f32 - center.1) / radius.1);
        x * x + y * y <= 1.0
    };
    let on_edge = |x: i32, y: i32| {
        [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(dx, dy)| !inside(x + dx, y + dy))
    };
    (top..=bottom)
        .flat_map(|y| (left..=right).map(move |x| (x, y)))
        .filter(|&(x, y)| inside(x, y) && (!outline || on_edge(x, y)))
        .collect()
}

fn line_cells(from: Cell, to: Cell) -> Vec<Cell> {
    let steps = (to.0 - from.0).abs().max((to.1 - from.1).abs());
    let at = |a: i32, b: i32, i: i32| a + ((b - a) as f32 * i as f32 / steps.max(1) as f32).round() as i32;
    (0..=steps).map(|i| (at(from.0, to.0, i), at(from.1, to.1, i))).collect()
}

/// Cells of the same tile as this one, side by side.
pub fn connected(grid: &TileGrid, cell: (usize, usize)) -> Vec<(usize, usize)> {
    connected_cells(cell, grid.size(), |cell| grid.get(cell))
}

fn connected_cells(
    start: (usize, usize),
    size: (usize, usize),
    tile_at: impl Fn((usize, usize)) -> char,
) -> Vec<(usize, usize)> {
    let wanted = tile_at(start);
    let mut seen = vec![false; size.0 * size.1];
    let mut queue = vec![start];
    let mut cells = Vec::new();
    while let Some((x, y)) = queue.pop() {
        if std::mem::replace(&mut seen[y * size.0 + x], true) || tile_at((x, y)) != wanted {
            continue;
        }
        cells.push((x, y));
        if x > 0 {
            queue.push((x - 1, y));
        }
        if y > 0 {
            queue.push((x, y - 1));
        }
        if x + 1 < size.0 {
            queue.push((x + 1, y));
        }
        if y + 1 < size.1 {
            queue.push((x, y + 1));
        }
    }
    cells
}

pub fn layer_of_decal(background: bool) -> Layer {
    if background {
        Layer::BgDecals
    } else {
        Layer::FgDecals
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;

    #[test]
    fn fast_strokes_have_no_gaps() {
        let cells = line_cells((0, 0), (5, 2));
        assert_eq!((cells[0], *cells.last().unwrap()), ((0, 0), (5, 2)));
        assert!(cells.windows(2).all(|w| (w[1].0 - w[0].0).abs() <= 1 && (w[1].1 - w[0].1).abs() <= 1));
    }

    #[test]
    fn outlines_leave_the_inside_alone() {
        assert_eq!(rectangle_cells((3, 3), (0, 0), false).len(), 16);
        assert!(!rectangle_cells((3, 3), (0, 0), true).contains(&(1, 1)));
    }

    #[test]
    fn brushes_are_centered() {
        assert_eq!(brush_cells((5, 5), 1).collect::<Vec<_>>(), [(5, 5)]);
        let cells: Vec<_> = brush_cells((5, 5), 3).collect();
        assert_eq!((cells[0], cells[8]), ((4, 4), (6, 6)));
    }

    #[test]
    fn filling_stops_at_other_tiles() {
        let rows = ["0100", "0100", "0111"].map(|r| r.chars().collect::<Vec<_>>());
        let cells = connected_cells((0, 0), (4, 3), |(x, y)| rows[y][x]);
        assert_eq!(cells.len(), 3);
    }

    #[test]
    fn corners_and_sides_can_be_grabbed() {
        let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(100.0, 60.0));
        assert_eq!(edges_at(rect, pos2(1.0, 59.0), [true; 2]), Some([-1, 1]));
        assert_eq!(edges_at(rect, pos2(50.0, 1.0), [true, false]), None);
        assert_eq!(edges_at(rect, pos2(50.0, 30.0), [true; 2]), None);
    }

    #[test]
    fn decals_turn_and_mirror() {
        let decal = json!({ "scaleX": 1, "rotation": 270 });
        assert_eq!(transformed_decal(&decal, "rotate", 1.0)["rotation"], 0);
        assert_eq!(transformed_decal(&decal, "flip", 0.0)["scaleX"], -1);
    }
}
