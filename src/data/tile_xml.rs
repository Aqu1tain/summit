use std::collections::HashMap;
use std::fs::File;
use std::io::{self, BufRead, BufReader};
use std::path::Path;

use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;

pub const EMPTY_TILE: char = '0';

pub type Tilesets = HashMap<char, Tileset>;
pub type TileCoord = (u32, u32);

#[derive(Debug, Clone, Default)]
pub struct Tileset {
    pub id: char,
    pub sprite_path: String,
    ignores: Vec<char>,
    rules: Vec<(Mask, Vec<TileCoord>)>,
}

#[derive(Debug, Clone, PartialEq)]
enum Mask {
    Neighbors([[Option<bool>; 3]; 3]),
    Padding,
    Center,
}

impl Tileset {
    pub fn name(&self) -> String {
        let name = self.sprite_path.rsplit('/').next().unwrap_or_default();
        let mut words = String::new();
        for c in name.trim_start_matches("bg").chars() {
            if words.is_empty() {
                words.extend(c.to_uppercase());
                continue;
            }
            if c.is_uppercase() {
                words.push(' ');
            }
            words.extend(c.to_lowercase());
        }
        words
    }

    fn connects_to(&self, tile: char) -> bool {
        let ignored = || self.ignores.contains(&'*') || self.ignores.contains(&tile);
        tile == self.id || (tile != EMPTY_TILE && !ignored())
    }

    fn tiles_for(&self, wanted: impl Fn(&Mask) -> bool) -> Option<&[TileCoord]> {
        self.rules
            .iter()
            .find(|(mask, tiles)| wanted(mask) && !tiles.is_empty())
            .map(|(_, tiles)| tiles.as_slice())
    }
}

/// Picks the tile of the sheet to draw at each cell of the grid.
pub fn autotile(grid: &[Vec<char>], tilesets: &Tilesets) -> Vec<Vec<Option<TileCoord>>> {
    grid.iter()
        .enumerate()
        .map(|(y, row)| {
            row.iter()
                .enumerate()
                .map(|(x, tile)| autotile_cell(grid, x, y, tilesets.get(tile)?))
                .collect()
        })
        .collect()
}

fn autotile_cell(grid: &[Vec<char>], x: usize, y: usize, tileset: &Tileset) -> Option<TileCoord> {
    let connected = |dx: isize, dy: isize| {
        tileset.connects_to(nearest_tile(grid, x as isize + dx, y as isize + dy))
    };
    let neighbors = [-1, 0, 1].map(|dy| [-1, 0, 1].map(|dx| connected(dx, dy)));

    let tiles = if neighbors.iter().flatten().all(|&n| n) {
        let near_edge = [(-2, 0), (2, 0), (0, -2), (0, 2)]
            .iter()
            .any(|&(dx, dy)| !connected(dx, dy));
        let wanted = if near_edge { Mask::Padding } else { Mask::Center };
        tileset.tiles_for(|mask| *mask == wanted)
    } else {
        tileset.tiles_for(|mask| mask.matches(&neighbors))
    }?;

    Some(tiles[(x * 31 + y * 17) % tiles.len()])
}

/// The game extends the border tiles of a room past its edges.
fn nearest_tile(grid: &[Vec<char>], x: isize, y: isize) -> char {
    let row = &grid[y.clamp(0, grid.len() as isize - 1) as usize];
    row[x.clamp(0, row.len() as isize - 1) as usize]
}

impl Mask {
    fn parse(mask: &str) -> Option<Self> {
        match mask {
            "padding" => return Some(Self::Padding),
            "center" => return Some(Self::Center),
            _ => {}
        }
        let mut cells = [[None; 3]; 3];
        let rows: Vec<Vec<char>> = mask.split('-').map(|row| row.chars().collect()).collect();
        if rows.len() != 3 || rows.iter().any(|row| row.len() != 3) {
            return None;
        }
        for (cells, row) in cells.iter_mut().zip(rows) {
            for (cell, symbol) in cells.iter_mut().zip(row) {
                *cell = match symbol {
                    '0' => Some(false),
                    '1' => Some(true),
                    _ => None,
                };
            }
        }
        Some(Self::Neighbors(cells))
    }

    fn matches(&self, neighbors: &[[bool; 3]; 3]) -> bool {
        let Self::Neighbors(cells) = self else { return false };
        cells
            .iter()
            .flatten()
            .zip(neighbors.iter().flatten())
            .all(|(expected, actual)| expected.is_none_or(|e| e == *actual))
    }
}

pub fn load_tilesets(path: &Path) -> io::Result<Tilesets> {
    parse_tilesets(BufReader::new(File::open(path)?))
}

pub fn parse_tilesets(source: impl BufRead) -> io::Result<Tilesets> {
    let mut tilesets = Tilesets::new();
    let mut copies = Vec::new();
    let mut current = EMPTY_TILE;
    let mut reader = Reader::from_reader(source);
    let mut buf = Vec::new();

    loop {
        buf.clear();
        let event = reader
            .read_event_into(&mut buf)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        let element = match &event {
            Event::Start(element) | Event::Empty(element) => element,
            Event::Eof => break,
            _ => continue,
        };
        match element.name().as_ref() {
            b"Tileset" => {
                let Some(tileset) = parse_tileset(element) else { continue };
                current = tileset.id;
                copies.extend(attribute_char(element, "copy").map(|source| (current, source)));
                tilesets.insert(current, tileset);
            }
            b"set" => {
                let Some(tileset) = tilesets.get_mut(&current) else { continue };
                tileset.rules.extend(parse_rule(element));
            }
            _ => {}
        }
    }

    for (id, source) in copies {
        let inherited = tilesets.get(&source).map(|t| t.rules.clone()).unwrap_or_default();
        if let Some(tileset) = tilesets.get_mut(&id) {
            tileset.rules.extend(inherited);
        }
    }
    Ok(tilesets)
}

fn parse_tileset(element: &BytesStart) -> Option<Tileset> {
    Some(Tileset {
        id: attribute_char(element, "id")?,
        sprite_path: format!("tilesets/{}", attribute(element, "path")?),
        ignores: attribute(element, "ignores")
            .unwrap_or_default()
            .chars()
            .filter(|c| *c != ',')
            .collect(),
        rules: Vec::new(),
    })
}

fn parse_rule(element: &BytesStart) -> Option<(Mask, Vec<TileCoord>)> {
    let mask = Mask::parse(&attribute(element, "mask")?)?;
    let tiles = attribute(element, "tiles")?
        .split(';')
        .filter_map(|pair| {
            let (x, y) = pair.split_once(',')?;
            Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
        })
        .collect();
    Some((mask, tiles))
}

fn attribute(element: &BytesStart, name: &str) -> Option<String> {
    let attribute = element.try_get_attribute(name).ok()??;
    Some(attribute.unescape_value().ok()?.into_owned())
}

fn attribute_char(element: &BytesStart, name: &str) -> Option<char> {
    attribute(element, name)?.chars().next()
}

#[cfg(test)]
mod tests {
    use super::*;

    const XML: &str = r#"<Data>
        <!-- comment -->
        <Tileset id="z" path="template">
            <set mask="x0x-111-x1x" tiles="0,0"/>
            <set mask="x0x-010-x0x" tiles="0,10"/>
            <set mask="111-111-110" tiles="4,0"/>
            <set mask="padding" tiles="5,0"/>
            <set mask="center" tiles="5,12"/>
        </Tileset>
        <Tileset id="1" copy="z" path="dirt" ignores="g"/>
        <Tileset id="g" copy="z" path="reflection"><set mask="center" tiles="9,9"/></Tileset>
        <Tileset id="h" copy="z" path="grass" ignores="*"/>
    </Data>"#;

    fn tile_at(rows: &[&str], x: usize, y: usize) -> Option<TileCoord> {
        let grid: Vec<Vec<char>> = rows.iter().map(|r| r.chars().collect()).collect();
        autotile(&grid, &parse_tilesets(XML.as_bytes()).unwrap())[y][x]
    }

    #[test]
    fn copied_tilesets_inherit_rules_and_keep_overrides() {
        let tilesets = parse_tilesets(XML.as_bytes()).unwrap();
        assert_eq!(tilesets[&'1'].sprite_path, "tilesets/dirt");
        assert_eq!(tilesets[&'1'].rules.len(), 5);
        assert_eq!(tile_at(&["ggggg"; 5], 2, 2), Some((9, 9)));
    }

    #[test]
    fn room_edges_count_as_solid() {
        assert_eq!(tile_at(&["111"; 3], 1, 1), Some((5, 12)));
        assert_eq!(tile_at(&["000", "111", "111"], 0, 1), Some((0, 0)));
    }

    #[test]
    fn air_two_cells_away_uses_padding() {
        assert_eq!(tile_at(&["00000", "11111", "11111", "11111"], 2, 2), Some((5, 0)));
    }

    #[test]
    fn ignored_tiles_count_as_air() {
        assert_eq!(tile_at(&["ggg", "g1g", "ggg"], 1, 1), Some((0, 10)));
        assert_eq!(tile_at(&["111", "1h1", "111"], 1, 1), Some((0, 10)));
        assert_eq!(tile_at(&["hhh"; 3], 1, 1), Some((5, 12)));
    }

    #[test]
    fn unknown_and_empty_tiles_have_no_sprite() {
        assert_eq!(tile_at(&["0?"], 0, 0), None);
        assert_eq!(tile_at(&["0?"], 1, 0), None);
    }

    #[test]
    fn names_are_readable() {
        let named = |path: &str| Tileset { sprite_path: path.into(), ..Default::default() }.name();
        assert_eq!(named("tilesets/woodStoneEdges"), "Wood stone edges");
        assert_eq!(named("tilesets/bgBrickRuined"), "Brick ruined");
    }

    #[test]
    fn malformed_xml_is_an_error() {
        assert!(parse_tilesets("<Data><set></Data>".as_bytes()).is_err());
    }
}
