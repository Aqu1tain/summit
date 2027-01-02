//! What a right click offers, by what is under the mouse.

use eframe::egui::{self, Pos2, Rect};

use crate::language::t;
use crate::app::workspace::{Dialog, PlayFrom};
use crate::app::CelesteMapEditor;
use crate::data::tile_xml::EMPTY_TILE;
use crate::map::items::TileLayer;
use crate::map::plans;
use crate::map::rooms;
use crate::ui::menus::{self, item, with, Entry};
use crate::ui::tools::{self, Tool};

/// Left under the menu so that it never leaves the window.
const MARGIN: f32 = 8.0;

/// A menu that is open, at a point of the screen.
#[derive(Clone)]
pub struct Opened {
    at: Pos2,
    /// The same point, on the map.
    point: Pos2,
    target: Target,
    /// Whether it was drawn once, so that the click that opened it does not close it.
    shown: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    Objects,
    Plan,
    Area,
    Tile { room: usize, layer: TileLayer, cell: (usize, usize) },
    Room(usize),
    /// Between rooms.
    Outside,
}

/// Chooses what is under a point of the map and opens its menu.
pub fn open(editor: &mut CelesteMapEditor, at: Pos2, point: Pos2) {
    let target = target(editor, point);
    editor.context = Some(Opened { at, point, target, shown: false });
}

fn target(editor: &mut CelesteMapEditor, p: Pos2) -> Target {
    if editor.view.plans {
        if let Some(plan) = editor.plan_at(p) {
            editor.tool = Tool::Plan;
            editor.plans.held = None;
            editor.plans.chosen = Some(plan);
            return Target::Plan;
        }
    }
    let Some(room) = tools::target_room(editor, p) else { return Target::Outside };
    let Some(map) = &editor.map else { return Target::Outside };
    let cell = map.rooms[room].fg.unbounded_cell_at(p);
    if editor.tool == Tool::Area && editor.area.is_some_and(|area| area.room == room && area.cells.contains(cell)) {
        return Target::Area;
    }
    if editor.tool == Tool::Rooms {
        editor.choose_room(room);
        return Target::Room(room);
    }
    let layers = editor.selectable_layers();
    if let Some(part) = map.rooms[room].part_at(p, &layers, &editor.groups.hidden, editor.assets.as_ref()) {
        if !editor.selection.contains(room, part) {
            editor.selection.set(room, vec![part]);
        }
        editor.tool = Tool::Select;
        return Target::Objects;
    }
    let tile = [TileLayer::Foreground, TileLayer::Background].into_iter().find_map(|layer| {
        let grid = map.rooms[room].tiles(layer);
        let cell = grid.cell_at(p)?;
        (grid.get(cell) != EMPTY_TILE).then_some(Target::Tile { room, layer, cell })
    });
    tile.unwrap_or(Target::Room(room))
}

pub fn show(editor: &mut CelesteMapEditor, ctx: &egui::Context) {
    let Some(mut opened) = editor.context.take() else { return };
    let entries = entries(editor, &opened);
    let inside = ctx.input().screen_rect().shrink(MARGIN);
    let size = menus::size(&entries);
    let corner = opened.at.min(inside.max - size).max(inside.min);
    let mut chosen = None;
    let area = egui::Area::new("context menu").order(egui::Order::Foreground).fixed_pos(corner);
    let shown = area.show(ctx, |ui| {
        egui::Frame::popup(ui.style()).inner_margin(egui::style::Margin::same(0.0)).show(ui, |ui| chosen = menus::entries(ui, entries));
    });
    if let Some(run) = chosen {
        // What is done where the mouse is means where the menu was opened.
        editor.pointer = Some(opened.point);
        editor.last_pointer = editor.pointer;
        run(editor, ctx);
        return;
    }
    let (pressed, again, escaped) = {
        let input = ctx.input();
        let outside = input.pointer.interact_pos().is_some_and(|p| !shown.response.rect.contains(p));
        let pressed = input.pointer.any_pressed() && outside && opened.shown;
        (pressed, pressed && input.pointer.secondary_down(), input.key_pressed(egui::Key::Escape))
    };
    if escaped || pressed {
        // Another right click opens the menu somewhere else.
        editor.canvas_blocked &= !again;
        return;
    }
    opened.shown = true;
    editor.context = Some(opened);
}

fn entries(editor: &CelesteMapEditor, opened: &Opened) -> Vec<Entry> {
    let mut entries = match opened.target {
        Target::Objects => of_objects(editor),
        Target::Plan => of_plan(editor),
        Target::Area => of_area(),
        Target::Tile { room, layer, cell } => of_tile(editor, room, layer, cell),
        Target::Room(_) => Vec::new(),
        Target::Outside => return outside(editor, opened.point),
    };
    if !entries.is_empty() {
        entries.push(Entry::Line);
    }
    entries.extend([
        with("F6", item("Play from here", editor.playing.test.is_none(), |editor, _| editor.play(PlayFrom::Cursor))),
        paste(editor),
    ]);
    if let Target::Room(_) | Target::Tile { .. } = opened.target {
        entries.extend(of_room(editor));
    }
    entries
}

fn paste(editor: &CelesteMapEditor) -> Entry {
    let can = editor.copied.is_some() && !editor.read_only();
    with("Cmd V", item("Paste", can, |editor, _| {
        if let Some(text) = editor.copied.clone() {
            tools::paste(editor, &text);
        }
    }))
}

fn of_objects(editor: &CelesteMapEditor) -> Vec<Entry> {
    let change = !editor.read_only();
    let selected = editor.selected_items();
    let decals = selected.iter().any(|(id, _)| id.layer.kind().is_none());
    let one = selected.len() == 1;
    let mut entries = vec![
        with("Cmd D", item("Duplicate", change, |editor, _| tools::duplicate(editor))),
        with("Cmd C", item("Copy", true, tools::copy)),
        with("R", item("Rotate", change, |editor, _| tools::transform(editor, "rotate", 1.0))),
        with("Shift H", item("Flip across", change, |editor, _| tools::transform(editor, "flip", 0.0))),
        with("Shift V", item("Flip down", change, |editor, _| tools::transform(editor, "flip", 1.0))),
    ];
    if decals {
        entries.push(with("F", item("In front or behind", change, |editor, _| editor.swap_decals())));
    }
    if one && !decals {
        entries.push(with("N", item("Add node", change, |editor, _| tools::add_node(editor))));
    }
    entries.push(Entry::Line);
    if one {
        entries.push(with("I", item("Place another like it", change, |editor, _| {
            let like = editor.selected_objects().and_then(|objects| objects.into_iter().next());
            if let Some((layer, item)) = like {
                editor.place_copy_of(layer, item);
            }
        })));
    }
    entries.push(item("Select all alike", true, |editor, _| {
        editor.select_similar();
    }));
    if !one {
        entries.push(with("Cmd G", item("Group", change, |editor, _| editor.group_selection())));
    }
    entries.push(item("Save as prefab…", true, |editor, _| {
        editor.dialog = Some(Dialog::SavePrefab(String::new()));
    }));
    entries.push(Entry::Line);
    entries.push(with("Delete", item("Delete", change, |editor, _| tools::delete_selection(editor))));
    entries
}

fn of_plan(editor: &CelesteMapEditor) -> Vec<Entry> {
    let builds = editor.chosen_plan().is_some_and(|plan| !plans::is_note(plan));
    vec![
        item("Build", builds, |editor, _| editor.build_plan()),
        with("Cmd D", item("Duplicate", true, |editor, _| editor.duplicate_plan())),
        with("Delete", item("Remove", true, |editor, _| editor.remove_plan())),
    ]
}

fn of_area() -> Vec<Entry> {
    vec![
        with("Cmd D", item("Duplicate", true, |editor, _| editor.duplicate_area())),
        with("Cmd C", item("Copy", true, tools::copy)),
        with("Delete", item("Empty", true, |editor, _| editor.clear_area())),
    ]
}

fn of_tile(editor: &CelesteMapEditor, room: usize, layer: TileLayer, cell: (usize, usize)) -> Vec<Entry> {
    let change = !editor.read_only();
    vec![
        with("I", item("Draw with this tile", change, move |editor, _| {
            let tile = editor.map.as_ref().map(|map| map.rooms[room].tiles(layer).get(cell));
            if let Some(tile) = tile {
                editor.tile_layer = layer;
                editor.set_tile(tile);
                editor.tool = Tool::Brush;
            }
        })),
        item("Erase this tile", change, move |editor, _| {
            editor.paint_cells("Erase tiles", room, layer, &[cell], EMPTY_TILE);
        }),
        item("Erase what is connected", change, move |editor, _| {
            let cells = editor.map.as_ref().map(|map| tools::connected(map.rooms[room].tiles(layer), cell));
            editor.paint_cells("Erase tiles", room, layer, &cells.unwrap_or_default(), EMPTY_TILE);
        }),
    ]
}

fn of_room(editor: &CelesteMapEditor) -> Vec<Entry> {
    let change = !editor.read_only();
    let several = editor.selected_rooms().len() > 1;
    vec![
        Entry::Line,
        with("P", item("Place an object…", change, |editor, _| {
            editor.tool = Tool::Place;
            editor.search_focus = true;
        })),
        item("Add a spawn here", change, |editor, _| editor.add_spawn_here()),
        Entry::Line,
        item("Room settings", true, |editor, _| editor.tool = Tool::Rooms),
        item(if several { t("Duplicate rooms") } else { t("Duplicate room") }, change, |editor, _| editor.duplicate_rooms()),
        item(if several { t("Delete rooms") } else { t("Delete room") }, change, |editor, _| editor.delete_rooms()),
    ]
}

fn outside(editor: &CelesteMapEditor, point: Pos2) -> Vec<Entry> {
    vec![
        item("New room here", !editor.read_only(), move |editor, _| {
            editor.add_room(rooms::snapped(Rect::from_min_size(point, rooms::SCREEN_SIZE)));
        }),
        paste(editor),
        Entry::Line,
        item("Fit map", true, |editor, _| editor.show_map_whole()),
    ]
}
