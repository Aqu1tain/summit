use std::ops::Range;

use eframe::egui::{pos2, vec2, Pos2, Rect, Vec2};
use serde_json::Value;

use crate::data::assets::CelesteAssets;
use crate::data::celeste_atlas::{Atlas, Image, Sprite};
use crate::data::tile_xml::{autotile, Tilesets, EMPTY_TILE};

pub const TILE_PX: f32 = 8.0;
const MARKER_SIZE: f32 = 8.0;

pub struct Room {
    pub name: String,
    pub bounds: Rect,
    pub fg: TileGrid,
    pub bg: TileGrid,
    pub fg_decals: Vec<Image>,
    pub bg_decals: Vec<Image>,
    pub entities: Vec<Image>,
    /// Entities drawn as plain outlines, for lack of a known sprite.
    pub markers: Vec<Rect>,
}

impl Room {
    pub fn parse(level: &Value, assets: Option<&CelesteAssets>) -> Self {
        let atlas = assets.map(|a| &a.atlas);
        let bounds = Rect::from_min_size(
            position(level),
            vec2(number(level, "width").unwrap_or(320.0), number(level, "height").unwrap_or(184.0)),
        );
        let (entities, markers) = place_entities(level, bounds.min, atlas);

        Self {
            name: room_name(level).to_string(),
            fg: TileGrid::parse(child(level, "solids"), bounds, assets.map(|a| &a.fg_tilesets), atlas),
            bg: TileGrid::parse(child(level, "bg"), bounds, assets.map(|a| &a.bg_tilesets), atlas),
            fg_decals: place_decals(level, "fgdecals", bounds.min, atlas),
            bg_decals: place_decals(level, "bgdecals", bounds.min, atlas),
            entities,
            markers,
            bounds,
        }
    }

    pub fn contains(&self, p: Pos2) -> bool {
        let Rect { min, max } = self.bounds;
        p.x >= min.x && p.x < max.x && p.y >= min.y && p.y < max.y
    }
}

pub struct TileGrid {
    origin: Pos2,
    tiles: Vec<Vec<char>>,
    images: Vec<Vec<Option<Image>>>,
}

impl TileGrid {
    fn parse(
        layer: Option<&Value>,
        bounds: Rect,
        tilesets: Option<&Tilesets>,
        atlas: Option<&Atlas>,
    ) -> Self {
        let offset = layer.map_or(Vec2::ZERO, |l| {
            vec2(number(l, "offsetX").unwrap_or(0.0), number(l, "offsetY").unwrap_or(0.0))
        });
        let text = layer.and_then(|l| l["innerText"].as_str()).unwrap_or_default();
        let columns = (bounds.width() / TILE_PX).ceil() as usize;
        let rows = (bounds.height() / TILE_PX).ceil() as usize;

        let mut grid = Self {
            origin: bounds.min + offset,
            tiles: pad_tiles(text, columns, rows),
            images: Vec::new(),
        };
        grid.retile(tilesets, atlas);
        grid
    }

    pub fn set(
        &mut self,
        (x, y): (usize, usize),
        tile: char,
        tilesets: Option<&Tilesets>,
        atlas: Option<&Atlas>,
    ) {
        self.tiles[y][x] = tile;
        self.retile(tilesets, atlas);
    }

    pub fn get(&self, (x, y): (usize, usize)) -> char {
        self.tiles[y][x]
    }

    pub fn cell_at(&self, p: Pos2) -> Option<(usize, usize)> {
        let cell = (p - self.origin) / TILE_PX;
        if cell.x < 0.0 || cell.y < 0.0 {
            return None;
        }
        let (x, y) = (cell.x as usize, cell.y as usize);
        (x < self.tiles.get(y)?.len()).then_some((x, y))
    }

    pub fn cell_rect(&self, (x, y): (usize, usize)) -> Rect {
        let min = self.origin + vec2(x as f32, y as f32) * TILE_PX;
        Rect::from_min_size(min, Vec2::splat(TILE_PX))
    }

    /// Filled cells touching `area`, with the image to draw when there is one.
    pub fn filled_cells(&self, area: Rect) -> impl Iterator<Item = (Rect, Option<&Image>)> {
        let columns = cell_range(area.min.x - self.origin.x, area.max.x - self.origin.x);
        let rows = cell_range(area.min.y - self.origin.y, area.max.y - self.origin.y);
        rows.take_while(|&y| y < self.tiles.len()).flat_map(move |y| {
            let columns = columns.start..columns.end.min(self.tiles[y].len());
            columns
                .filter(move |&x| self.tiles[y][x] != EMPTY_TILE)
                .map(move |x| (self.cell_rect((x, y)), self.images[y][x].as_ref()))
        })
    }

    fn retile(&mut self, tilesets: Option<&Tilesets>, atlas: Option<&Atlas>) {
        let image_of = |x: usize, y: usize, coord: Option<(u32, u32)>| {
            let (column, row) = coord?;
            let tileset = tilesets?.get(&self.tiles[y][x])?;
            let sprite = atlas?.sprite(&tileset.sprite_path)?;
            let corner = vec2(column as f32, row as f32) * TILE_PX;
            let region = Rect::from_min_size(corner.to_pos2(), Vec2::splat(TILE_PX));
            Some(sprite.region_image(region, self.cell_rect((x, y))))
        };
        let coords = tilesets.map(|t| autotile(&self.tiles, t)).unwrap_or_default();
        self.images = (0..self.tiles.len())
            .map(|y| {
                (0..self.tiles[y].len())
                    .map(|x| image_of(x, y, *coords.get(y)?.get(x)?))
                    .collect()
            })
            .collect();
    }
}

fn cell_range(min: f32, max: f32) -> Range<usize> {
    (min / TILE_PX).floor().max(0.0) as usize..(max / TILE_PX).ceil().max(0.0) as usize
}

/// Maps drop trailing air from rows and rooms, so missing cells are empty.
fn pad_tiles(text: &str, columns: usize, rows: usize) -> Vec<Vec<char>> {
    let mut lines = text.lines();
    (0..rows)
        .map(|_| {
            let line = lines.next().unwrap_or_default();
            line.chars().chain(std::iter::repeat(EMPTY_TILE)).take(columns).collect()
        })
        .collect()
}

fn place_decals(level: &Value, layer: &str, origin: Pos2, atlas: Option<&Atlas>) -> Vec<Image> {
    let Some(atlas) = atlas else { return Vec::new() };
    children(child(level, layer))
        .iter()
        .filter_map(|decal| {
            let sprite = atlas.sprite(&decal_path(decal["texture"].as_str()?))?;
            let scale = vec2(
                number(decal, "scaleX").unwrap_or(1.0),
                number(decal, "scaleY").unwrap_or(1.0),
            );
            Some(sprite.image(origin + position(decal).to_vec2(), Vec2::splat(0.5), scale))
        })
        .collect()
}

fn decal_path(texture: &str) -> String {
    let path = texture.replace('\\', "/");
    let path = path.strip_suffix(".png").unwrap_or(&path);
    format!("decals/{}", path.strip_prefix("decals/").unwrap_or(path))
}

fn place_entities(level: &Value, origin: Pos2, atlas: Option<&Atlas>) -> (Vec<Image>, Vec<Rect>) {
    let mut images = Vec::new();
    let mut markers = Vec::new();
    for value in children(child(level, "entities")) {
        let entity = Entity::parse(value, origin);
        match atlas.and_then(|a| a.entity_sprite(entity.name)) {
            Some(sprite) if !entity.is_block() => images.extend(entity.images(sprite)),
            _ => markers.push(entity.marker()),
        }
    }
    (images, markers)
}

struct Entity<'a> {
    name: &'a str,
    pos: Pos2,
    origin: Vec2,
    width: Option<f32>,
    height: Option<f32>,
}

impl<'a> Entity<'a> {
    fn parse(value: &'a Value, room_origin: Pos2) -> Self {
        Self {
            name: value["__name"].as_str().unwrap_or_default(),
            pos: room_origin + position(value).to_vec2(),
            origin: vec2(
                number(value, "originX").unwrap_or(0.0),
                number(value, "originY").unwrap_or(0.0),
            ),
            width: number(value, "width"),
            height: number(value, "height"),
        }
    }

    fn is_block(&self) -> bool {
        self.width.is_some() && self.height.is_some()
    }

    fn marker(&self) -> Rect {
        let size = vec2(self.width.unwrap_or(MARKER_SIZE), self.height.unwrap_or(MARKER_SIZE));
        Rect::from_min_size(self.pos - self.origin, size)
    }

    /// Repeats the sprite along the stretched axis, like a row of spikes.
    fn images(&self, sprite: &Sprite) -> Vec<Image> {
        let scale = Vec2::splat(1.0);
        let across = |origin: f32| if origin == 0.0 { 0.0 } else { 1.0 };
        let start = self.pos - self.origin;

        if let Some(width) = self.width {
            return centers(width, sprite.frame_size.x)
                .map(|x| {
                    let anchor = pos2(start.x + x, self.pos.y);
                    sprite.image(anchor, vec2(0.5, across(self.origin.y)), scale)
                })
                .collect();
        }
        if let Some(height) = self.height {
            return centers(height, sprite.frame_size.y)
                .map(|y| {
                    let anchor = pos2(self.pos.x, start.y + y);
                    sprite.image(anchor, vec2(across(self.origin.x), 0.5), scale)
                })
                .collect();
        }
        vec![sprite.image(self.pos, self.justify(), scale)]
    }

    /// Map files store the anchor in pixels of an unknown frame: 0 is a near edge,
    /// a lone 8 the far edge of a tile, anything else the middle.
    fn justify(&self) -> Vec2 {
        let axis = |own: f32, other: f32| {
            if own == 0.0 {
                return 0.0;
            }
            if own == TILE_PX && other != TILE_PX {
                return 1.0;
            }
            0.5
        };
        vec2(axis(self.origin.x, self.origin.y), axis(self.origin.y, self.origin.x))
    }
}

fn centers(length: f32, step: f32) -> impl Iterator<Item = f32> {
    let count = (length / step.max(1.0)).round().max(1.0);
    (0..count as usize).map(move |i| (i as f32 + 0.5) * length / count)
}

/// Every room is named `lvl_…` in map files.
fn room_name(level: &Value) -> &str {
    let name = level["name"].as_str().unwrap_or_default();
    name.strip_prefix("lvl_").unwrap_or(name)
}

pub fn levels(map: &Value) -> &[Value] {
    children(child(map, "levels"))
}

pub fn child<'a>(element: &'a Value, name: &str) -> Option<&'a Value> {
    children(Some(element)).iter().find(|c| c["__name"] == name)
}

pub fn child_mut<'a>(element: &'a mut Value, name: &str) -> Option<&'a mut Value> {
    element["__children"].as_array_mut()?.iter_mut().find(|c| c["__name"] == name)
}

fn children(element: Option<&Value>) -> &[Value] {
    element
        .and_then(|e| e["__children"].as_array())
        .map_or(&[], Vec::as_slice)
}

fn position(element: &Value) -> Pos2 {
    pos2(number(element, "x").unwrap_or(0.0), number(element, "y").unwrap_or(0.0))
}

fn number(element: &Value, key: &str) -> Option<f32> {
    element[key].as_f64().map(|n| n as f32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn room() -> Room {
        let level = json!({
            "__name": "level", "name": "lvl_a-00", "x": 80, "y": -184, "width": 32, "height": 20,
            "__children": [
                { "__name": "solids", "innerText": "11\n\n01" },
                { "__name": "entities", "__children": [
                    { "__name": "refill", "x": 16, "y": 8, "originX": 4, "originY": 4 },
                    { "__name": "dreamBlock", "x": 0, "y": 0, "width": 24, "height": 16 },
                ]},
            ],
        });
        Room::parse(&level, None)
    }

    #[test]
    fn room_names_lose_their_file_prefix() {
        assert_eq!(room().name, "a-00");
    }

    #[test]
    fn trimmed_rows_are_padded_with_air() {
        let tiles: Vec<String> = room().fg.tiles.iter().map(|r| r.iter().collect()).collect();
        assert_eq!(tiles, ["1100", "0000", "0100"]);
    }

    #[test]
    fn cells_follow_room_position() {
        let grid = room().fg;
        assert_eq!(grid.cell_at(pos2(80.0, -184.0)), Some((0, 0)));
        assert_eq!(grid.cell_at(pos2(111.9, -160.1)), Some((3, 2)));
        assert_eq!(grid.cell_at(pos2(79.9, -184.0)), None);
        assert_eq!(grid.cell_at(pos2(112.0, -184.0)), None);
    }

    #[test]
    fn only_visible_filled_cells_are_listed() {
        let grid = room().fg;
        assert_eq!(grid.filled_cells(Rect::EVERYTHING).count(), 3);
        let first_cell = Rect::from_min_size(pos2(80.0, -184.0), Vec2::splat(7.0));
        assert_eq!(grid.filled_cells(first_cell).count(), 1);
    }

    #[test]
    fn neighbouring_rooms_do_not_share_an_edge() {
        let room = room();
        assert!(room.contains(room.bounds.min));
        assert!(!room.contains(room.bounds.max));
    }

    #[test]
    fn entities_without_sprite_become_markers() {
        let markers = room().markers;
        assert_eq!(markers[0], Rect::from_min_size(pos2(92.0, -180.0), vec2(8.0, 8.0)));
        assert_eq!(markers[1], Rect::from_min_size(pos2(80.0, -184.0), vec2(24.0, 16.0)));
    }

    #[test]
    fn entity_anchor_depends_on_origin() {
        let justify = |x, y| {
            let entity = json!({ "originX": x, "originY": y });
            Entity::parse(&entity, Pos2::ZERO).justify()
        };
        assert_eq!(justify(0, 0), vec2(0.0, 0.0));
        assert_eq!(justify(4, 8), vec2(0.5, 1.0));
        assert_eq!(justify(8, 8), vec2(0.5, 0.5));
        assert_eq!(justify(0, 4), vec2(0.0, 0.5));
    }

    #[test]
    fn stretched_entities_repeat_their_sprite() {
        assert_eq!(centers(24.0, 8.0).collect::<Vec<_>>(), [4.0, 12.0, 20.0]);
        assert_eq!(centers(8.0, 32.0).collect::<Vec<_>>(), [4.0]);
    }

    #[test]
    fn decal_paths_are_normalized() {
        assert_eq!(decal_path("1-forsakencity\\sign.png"), "decals/1-forsakencity/sign");
        assert_eq!(decal_path("decals/generic/snow"), "decals/generic/snow");
    }
}
