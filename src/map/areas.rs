//! A rectangle of a room taken as a whole: its tiles and the objects that start in it.

use eframe::egui::{vec2, Vec2};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::data::tile_xml::EMPTY_TILE;
use crate::map::document::{child, children};
use crate::map::items::{self, ItemId, Layer, Part, TileLayer};
use crate::map::room::TILE_PX;

/// Cells from the top left one, in tiles of the room.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cells {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Cells {
    pub fn between(a: (i32, i32), b: (i32, i32)) -> Self {
        let (x, y) = (a.0.min(b.0), a.1.min(b.1));
        Self { x, y, width: (a.0 - b.0).abs() + 1, height: (a.1 - b.1).abs() + 1 }
    }

    /// The part inside a room of this size, if any.
    pub fn within(self, size: (usize, usize)) -> Option<Self> {
        let (left, top) = (self.x.max(0), self.y.max(0));
        let right = (self.x + self.width).min(size.0 as i32);
        let bottom = (self.y + self.height).min(size.1 as i32);
        let inside = Self { x: left, y: top, width: right - left, height: bottom - top };
        (inside.width > 0 && inside.height > 0).then_some(inside)
    }

    pub fn moved(self, by: (i32, i32)) -> Self {
        Self { x: self.x + by.0, y: self.y + by.1, ..self }
    }

    pub fn contains(self, (x, y): (i32, i32)) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.width && y < self.y + self.height
    }

    fn corner(self) -> Vec2 {
        vec2(self.x as f32, self.y as f32) * TILE_PX
    }

    fn all(self) -> impl Iterator<Item = (i32, i32)> {
        (0..self.height).flat_map(move |y| (0..self.width).map(move |x| (x, y)))
    }
}

/// What an area is made of, for those of its layers that are on display.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scope {
    pub tiles: Vec<TileLayer>,
    pub objects: Vec<Layer>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Piece {
    pub width: i32,
    pub height: i32,
    /// Rows of both layers of tiles, front then back.
    tiles: [Vec<String>; 2],
    /// Objects by layer, placed from the corner of the piece.
    objects: Vec<(String, Value)>,
}

impl Piece {
    pub fn new(width: i32, height: i32, tiles: [Vec<String>; 2], objects: Vec<(String, Value)>) -> Self {
        Self { width, height, tiles, objects }
    }
}

fn objects_in(level: &Value, cells: Cells, scope: &Scope) -> Vec<ItemId> {
    let inside = |item: &Value| {
        let at = items::position(item) / TILE_PX;
        cells.contains((at.x.floor() as i32, at.y.floor() as i32))
    };
    let of_layer = |layer: &Layer| {
        let layer = *layer;
        let found = children(child(level, layer.element())).iter().enumerate();
        found.filter(|(_, item)| inside(item)).map(move |(index, _)| ItemId { layer, index }).collect::<Vec<_>>()
    };
    scope.objects.iter().flat_map(of_layer).collect()
}

pub fn take(level: &Value, cells: Cells, scope: &Scope) -> Piece {
    let rows = |layer: TileLayer| {
        if !scope.tiles.contains(&layer) {
            return Vec::new();
        }
        let tiles = items::tiles(level, layer);
        let tile = |x: i32, y: i32| {
            let row = tiles.get(usize::try_from(y).ok()?)?;
            row.get(usize::try_from(x).ok()?).copied()
        };
        (0..cells.height)
            .map(|y| (0..cells.width).map(|x| tile(cells.x + x, cells.y + y).unwrap_or(EMPTY_TILE)).collect())
            .collect()
    };
    let objects = objects_in(level, cells, scope).into_iter().filter_map(|id| {
        let mut item = items::item(level, id)?.clone();
        items::shift_with_nodes(&mut item, -cells.corner());
        Some((id.layer.element().to_string(), item))
    });
    Piece {
        width: cells.width,
        height: cells.height,
        tiles: [rows(TileLayer::Foreground), rows(TileLayer::Background)],
        objects: objects.collect(),
    }
}

/// Leaves air where the area was.
pub fn clear(level: &mut Value, cells: Cells, scope: &Scope) {
    let parts: Vec<Part> =
        objects_in(level, cells, scope).into_iter().map(|item| Part { item, node: None }).collect();
    items::remove(level, &parts);
    for &layer in &scope.tiles {
        let air = cells.all().filter_map(|(x, y)| cell(cells.x + x, cells.y + y)).map(|at| (at, EMPTY_TILE));
        items::set_tiles(level, layer, air);
    }
}

fn cell(x: i32, y: i32) -> Option<(usize, usize)> {
    Some((usize::try_from(x).ok()?, usize::try_from(y).ok()?))
}

/// Puts a piece at a cell of a room of this size. Its air leaves what is there.
pub fn put(level: &mut Value, piece: &Piece, at: (i32, i32), size: (usize, usize)) -> Cells {
    let cells = Cells { x: at.0, y: at.1, width: piece.width, height: piece.height };
    for (layer, rows) in [TileLayer::Foreground, TileLayer::Background].into_iter().zip(&piece.tiles) {
        let tiles = rows.iter().enumerate().flat_map(|(y, row)| {
            row.chars().enumerate().filter_map(move |(x, tile)| {
                let (x, y) = cell(at.0 + x as i32, at.1 + y as i32)?;
                (tile != EMPTY_TILE && x < size.0 && y < size.1).then_some(((x, y), tile))
            })
        });
        let tiles: Vec<_> = tiles.collect();
        if !tiles.is_empty() {
            items::set_tiles(level, layer, tiles);
        }
    }
    for (element, item) in &piece.objects {
        let Some(layer) = Layer::ALL.into_iter().find(|layer| layer.element() == element) else { continue };
        let mut item = item.clone();
        items::shift_with_nodes(&mut item, cells.corner());
        items::add(level, layer, item);
    }
    cells
}

/// A room made of a piece alone.
pub fn alone(piece: &Piece) -> Value {
    let (width, height) = (piece.width * 8, piece.height * 8);
    let mut level = json!({
        "__name": "level", "name": "plan", "x": 0, "y": 0, "width": width, "height": height,
        "__children": [{ "__name": "solids" }, { "__name": "bg" }, { "__name": "entities" }, { "__name": "triggers" }],
    });
    put(&mut level, piece, (0, 0), (piece.width as usize, piece.height as usize));
    level
}

#[cfg(test)]
mod tests {
    use super::*;

    fn everything() -> Scope {
        Scope { tiles: vec![TileLayer::Foreground, TileLayer::Background], objects: Layer::ALL.to_vec() }
    }

    fn level() -> Value {
        json!({ "__children": [
            { "__name": "solids", "innerText": "333\n3a3\n333" },
            { "__name": "entities", "__children": [
                { "__name": "refill", "id": 1, "x": 12, "y": 12 },
                { "__name": "spring", "id": 2, "x": 80, "y": 80 },
            ]},
        ]})
    }

    fn solids(level: &Value) -> &str {
        child(level, "solids").unwrap()["innerText"].as_str().unwrap()
    }

    #[test]
    fn an_area_moves_with_its_tiles_and_objects() {
        let mut level = level();
        let cells = Cells::between((1, 1), (1, 1));
        let piece = take(&level, cells, &everything());
        clear(&mut level, cells, &everything());
        assert_eq!(solids(&level), "333\n303\n333");
        put(&mut level, &piece, (4, 0), (10, 10));
        assert_eq!(solids(&level), "3330a\n303\n333");
        let moved = children(child(&level, "entities")).last().unwrap();
        assert_eq!((&moved["__name"], &moved["x"], &moved["y"]), (&json!("refill"), &json!(36), &json!(4)));
    }

    #[test]
    fn what_leaves_the_room_is_cut() {
        let mut level = level();
        let piece = take(&level, Cells::between((0, 0), (2, 2)), &everything());
        put(&mut level, &piece, (-1, 8), (4, 9));
        assert_eq!(solids(&level), "333\n3a3\n333\n\n\n\n\n\n33");
        assert_eq!(Cells { x: -2, y: 0, width: 4, height: 4 }.within((1, 9)).unwrap().width, 1);
        assert!(Cells { x: 20, y: 0, width: 4, height: 4 }.within((9, 9)).is_none());
    }

    #[test]
    fn hidden_layers_are_left_alone() {
        let scope = Scope { tiles: vec![], objects: vec![Layer::Triggers] };
        let mut level = level();
        clear(&mut level, Cells::between((0, 0), (9, 9)), &scope);
        assert_eq!(solids(&level), "333\n3a3\n333");
        assert_eq!(children(child(&level, "entities")).len(), 2);
    }
}
