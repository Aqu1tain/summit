//! Moves that save time: areas, copies that repeat, lining up and getting around.

use eframe::egui::{Rect, Vec2};
use serde_json::Value;

use crate::app::CelesteMapEditor;
use crate::data::tile_xml::EMPTY_TILE;
use crate::map::areas::{self, Cells, Piece, Scope};
use crate::map::arrange::{self, Arrangement};
use crate::map::items::{self, Part, TileLayer};
use crate::map::problems::{self, Fix};
use crate::map::room::TILE_PX;
use crate::ui::tools::Tool;

/// Part of a room being worked on as a whole.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    pub room: usize,
    pub cells: Cells,
}

/// The last copies made, and where what they were copied from was.
#[derive(Debug, Clone, PartialEq)]
pub struct LastCopy {
    pub room: usize,
    pub parts: Vec<Part>,
    pub from: Vec2,
}

impl CelesteMapEditor {
    /// What an area takes: the layers on display.
    pub fn scope(&self) -> Scope {
        let tiles = [
            (TileLayer::Foreground, self.view.fg_tiles),
            (TileLayer::Background, self.view.bg_tiles),
        ];
        let tiles = tiles.into_iter().filter_map(|(layer, shown)| shown.then_some(layer));
        Scope { tiles: tiles.collect(), objects: self.selectable_layers() }
    }

    fn area_and_size(&self) -> Option<(Area, (usize, usize))> {
        let area = self.area?;
        let size = self.map.as_ref()?.rooms.get(area.room)?.fg.size();
        Some((Area { cells: area.cells.within(size)?, ..area }, size))
    }

    pub fn area_piece(&self) -> Option<Piece> {
        let (area, _) = self.area_and_size()?;
        Some(areas::take(self.level(area.room)?, area.cells, &self.scope()))
    }

    pub fn clear_area(&mut self) {
        let (Some((area, _)), scope) = (self.area_and_size(), self.scope()) else { return };
        self.edit("Clear area", |document| {
            document.level_mut(area.room).map(|level| areas::clear(level, area.cells, &scope))
        });
        self.forget_missing();
    }

    /// Puts a piece in a room, and keeps it as the area.
    pub fn put_piece(&mut self, label: &str, room: usize, piece: &Piece, at: (i32, i32)) {
        let Some(size) = self.map.as_ref().and_then(|map| Some(map.rooms.get(room)?.fg.size())) else {
            return;
        };
        let put = self.edit(label, |document| {
            document.level_mut(room).map(|level| areas::put(level, piece, at, size))
        });
        if let Some(cells) = put.flatten() {
            self.area = Some(Area { room, cells });
            self.tool = Tool::Area;
        }
    }

    pub fn duplicate_area(&mut self) {
        let Some((piece, area)) = self.area_piece().zip(self.area) else { return };
        let beside = (area.cells.x + area.cells.width, area.cells.y);
        self.put_piece("Duplicate area", area.room, &piece, beside);
    }

    /// Changes the room as if the area had been moved from where it was before the gesture.
    pub fn drag_area(&mut self, start: Area, by: (i32, i32), copies: bool) {
        let Some(before) = self.level_before_gesture(start.room) else { return };
        let Some(size) = self.map.as_ref().map(|map| map.rooms[start.room].fg.size()) else { return };
        let Some(cells) = start.cells.within(size) else { return };
        let scope = self.scope();
        self.edit("Move area", |document| {
            let Some(level) = document.level_mut(start.room) else { return };
            *level = before;
            let piece = areas::take(level, cells, &scope);
            if !copies {
                areas::clear(level, cells, &scope);
            }
            areas::put(level, &piece, (cells.x + by.0, cells.y + by.1), size);
        });
        self.area = Some(Area { cells: cells.moved(by), ..start });
    }

    /// Every tile of the kind under a cell becomes the one being drawn.
    pub fn replace_tiles(&mut self, room: usize, like: (usize, usize), tile: char) {
        let (layer, assets) = (self.tile_layer, self.assets.as_ref());
        let Some(map) = &mut self.map else { return };
        let grid = map.rooms[room].tiles(layer);
        let (wanted, (columns, rows)) = (grid.get(like), grid.size());
        if wanted == EMPTY_TILE {
            return;
        }
        let all = (0..rows).flat_map(|y| (0..columns).map(move |x| (x, y)));
        let cells: Vec<_> = all.filter(|cell| grid.get(*cell) == wanted).collect();
        map.begin("Replace tiles");
        map.paint_tiles(room, layer, &cells, tile, assets);
        map.commit(assets);
    }

    // Copies

    /// Where a copy goes: as far from the original as the last copy was put from its own.
    pub fn copy_offset(&self) -> Vec2 {
        let usual = Vec2::splat(TILE_PX);
        let Some(last) = self.last_copy.as_ref().filter(|last| {
            last.room == self.selection.room && last.parts == self.selection.parts
        }) else {
            return usual;
        };
        self.selection_corner().map_or(usual, |corner| match corner - last.from {
            Vec2::ZERO => usual,
            moved => moved,
        })
    }

    pub fn selection_corner(&self) -> Option<Vec2> {
        let items = self.selected_items();
        (!items.is_empty()).then(|| items::corner_of(items.iter().map(|(_, item)| *item)))
    }

    pub fn remember_copy(&mut self, from: Option<Vec2>) {
        let (room, parts) = (self.selection.room, self.selection.parts.clone());
        self.last_copy = from.map(|from| LastCopy { room, parts, from });
    }

    pub fn arrange(&mut self, arrangement: Arrangement) {
        let Some(room) = self.map.as_ref().and_then(|map| map.rooms.get(self.selection.room)) else {
            return;
        };
        let whole = self.selection.parts.iter().filter(|part| part.node.is_none());
        let placed: Vec<(Part, Rect)> = whole
            .filter_map(|part| Some((*part, room.part_rect(*part, self.assets.as_ref())?)))
            .collect();
        let rects: Vec<Rect> = placed.iter().map(|(_, rect)| *rect).collect();
        let moves = arrange::moves(&rects, arrangement);
        self.edit_selection(arrangement.label(), |level, _| {
            for ((part, _), offset) in placed.iter().zip(moves).filter(|(_, offset)| *offset != Vec2::ZERO) {
                items::translate(level, &[*part], offset);
            }
        });
    }

    // Getting around

    /// Shows the selection, or else the whole room.
    pub fn show_work(&mut self) {
        let assets = self.assets.as_ref();
        let room = self.map.as_ref().and_then(|map| map.rooms.get(self.selection.room));
        let rects = room.into_iter().flat_map(|room| {
            self.selection.parts.iter().filter_map(|part| room.part_rect(*part, assets))
        });
        match rects.reduce(Rect::union) {
            Some(area) => self.camera.frame(area.expand(TILE_PX * 6.0), self.canvas_rect),
            None => self.focus_requested = true,
        }
    }

    pub fn show_map_whole(&mut self) {
        let rooms = self.map.iter().flat_map(|map| &map.rooms).map(|room| room.bounds);
        if let Some(area) = rooms.reduce(Rect::union) {
            self.camera.frame(area, self.canvas_rect);
        }
    }

    /// Goes to the closest room on one side of the current one.
    pub fn go_beside(&mut self, direction: Vec2) {
        let Some(map) = &self.map else { return };
        let Some(here) = map.rooms.get(self.current_room).map(|room| room.bounds) else { return };
        let distance = |bounds: Rect| {
            let gap = [
                (bounds.min.x - here.max.x).max(here.min.x - bounds.max.x).max(0.0),
                (bounds.min.y - here.max.y).max(here.min.y - bounds.max.y).max(0.0),
            ];
            let toward = bounds.center() - here.center();
            let (ahead, aside) = match direction.x != 0.0 {
                true => (toward.x * direction.x, gap[1]),
                false => (toward.y * direction.y, gap[0]),
            };
            let beyond = match direction.x != 0.0 {
                true => gap[0],
                false => gap[1],
            };
            let overlaps = gap == [0.0, 0.0] && here.intersect(bounds).area() > 0.0;
            (ahead > 0.0 && !overlaps).then_some(beyond + aside * 3.0 + toward.length() * 0.01)
        };
        let others = map.rooms.iter().enumerate().filter(|(i, _)| *i != self.current_room);
        let closest = others
            .filter_map(|(i, room)| Some((i, distance(room.bounds)?)))
            .min_by(|(_, a), (_, b)| a.total_cmp(b));
        if let Some((room, _)) = closest {
            self.chosen_rooms.clear();
            self.selection.clear();
            self.go_to_room(room);
            self.focus_requested = true;
        }
    }

    /// Goes where an undone or redone change is, when it is somewhere else.
    pub fn show_changes(&mut self, before: &[std::sync::Arc<Value>]) {
        let Some(map) = &self.map else { return };
        let levels = &map.document().levels;
        let changed: Vec<usize> = (0..levels.len())
            .filter(|&room| !before.iter().any(|level| std::sync::Arc::ptr_eq(level, &levels[room])))
            .collect();
        if changed.is_empty() || changed.contains(&self.current_room) {
            return;
        }
        self.go_to_room(changed[0]);
        let shown = self.camera.rect_to_screen(self.map.as_ref().unwrap().rooms[changed[0]].bounds);
        self.focus_requested |= !shown.intersects(self.canvas_rect);
    }

    /// Applies every fix that loses nothing. Returns how many there were.
    pub fn fix_all(&mut self) -> usize {
        const MOST: usize = 500;
        let mut fixed = 0;
        if let Some(map) = &mut self.map {
            map.begin("Fix problems");
        }
        while fixed < MOST {
            let Some(map) = &self.map else { break };
            let found = problems::find(map.document(), &self.checks.known, self.assets.as_ref());
            let safe = |fix: &Fix| matches!(fix, Fix::AddSpawn | Fix::Renumber | Fix::RenameRoom);
            let Some(problem) = found.into_iter().find(|p| p.fix.as_ref().is_some_and(safe)) else { break };
            self.fix_problem(&problem);
            fixed += 1;
        }
        self.commit();
        fixed
    }
}
