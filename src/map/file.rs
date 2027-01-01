use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use cairn::{decode_map, encode_map, DecodedElement};
use eframe::egui::Pos2;
use serde_json::Value;

use crate::data::assets::CelesteAssets;
use crate::data::tile_xml::EMPTY_TILE;
use crate::map::room::{child_mut, levels, Room};

pub struct MapFile {
    pub path: PathBuf,
    pub rooms: Vec<Room>,
    pub modified: bool,
    data: Value,
}

impl MapFile {
    pub fn open(path: &Path, assets: Option<&CelesteAssets>) -> io::Result<Self> {
        let data = serde_json::to_value(decode_map(path)?)?;
        Ok(Self {
            path: path.to_path_buf(),
            rooms: parse_rooms(&data, assets),
            modified: false,
            data,
        })
    }

    pub fn name(&self) -> String {
        self.path.file_stem().unwrap_or_default().to_string_lossy().into_owned()
    }

    /// Room indices sorted by name, numbers compared as numbers.
    pub fn rooms_by_name(&self) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.rooms.len()).collect();
        order.sort_by_cached_key(|&i| sort_key(&self.rooms[i].name));
        order
    }

    pub fn save(&mut self) -> io::Result<()> {
        write_map(&self.data, &self.path)?;
        self.modified = false;
        Ok(())
    }

    pub fn save_as(&mut self, path: &Path) -> io::Result<()> {
        write_map(&self.data, path)?;
        self.path = path.to_path_buf();
        self.modified = false;
        Ok(())
    }

    pub fn reload_assets(&mut self, assets: Option<&CelesteAssets>) {
        self.rooms = parse_rooms(&self.data, assets);
    }

    pub fn room_at(&self, p: Pos2) -> Option<usize> {
        self.rooms.iter().position(|room| room.contains(p))
    }

    pub fn set_tile(&mut self, room: usize, p: Pos2, tile: char, assets: Option<&CelesteAssets>) {
        let Some(grid) = self.rooms.get_mut(room).map(|r| &mut r.fg) else { return };
        let Some(cell) = grid.cell_at(p).filter(|cell| grid.get(*cell) != tile) else { return };
        let Some(solids) = child_mut(&mut self.data, "levels")
            .and_then(|levels| levels["__children"].get_mut(room))
            .and_then(|level| child_mut(level, "solids"))
        else {
            return;
        };

        let text = solids["innerText"].as_str().unwrap_or_default();
        solids["innerText"] = replace_tile(text, cell, tile).into();
        grid.set(cell, tile, assets.map(|a| &a.fg_tilesets), assets.map(|a| &a.atlas));
        self.modified = true;
    }
}

fn parse_rooms(data: &Value, assets: Option<&CelesteAssets>) -> Vec<Room> {
    levels(data).iter().map(|level| Room::parse(level, assets)).collect()
}

fn sort_key(name: &str) -> String {
    let mut key = String::new();
    let mut digits = String::new();
    for c in name.chars().chain(['\0']) {
        if c.is_ascii_digit() {
            digits.push(c);
            continue;
        }
        if !digits.is_empty() {
            key += &format!("{digits:0>8}");
            digits.clear();
        }
        key.push(c);
    }
    key
}

/// Encodes next to the target and reads it back first, so a failed save never damages the map.
fn write_map(data: &Value, path: &Path) -> io::Result<()> {
    let map: DecodedElement = serde_json::from_value(data.clone())?;
    let draft = path.with_extension("bin.tmp");
    encode_map(&map, &draft)
        .and_then(|_| decode_map(&draft))
        .and_then(|_| fs::rename(&draft, path))
        .inspect_err(|_| {
            let _ = fs::remove_file(&draft);
        })
}

fn replace_tile(text: &str, (x, y): (usize, usize), tile: char) -> String {
    let mut rows: Vec<Vec<char>> = text.lines().map(|row| row.chars().collect()).collect();
    if rows.len() <= y {
        rows.resize(y + 1, Vec::new());
    }
    if rows[y].len() <= x {
        rows[y].resize(x + 1, EMPTY_TILE);
    }
    rows[y][x] = tile;
    rows.iter().map(|row| row.iter().collect::<String>()).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;
    use serde_json::json;

    fn map_on_disk(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("summit-{}-{name}.bin", std::process::id()));
        let level = |name: &str, x: i32| {
            json!({
                "__name": "level", "name": name, "x": x, "y": 0, "width": 320, "height": 184,
                "__children": [{ "__name": "solids", "offsetX": 0, "offsetY": 0 }],
            })
        };
        let map = json!({
            "__name": "Map", "package": "test",
            "__children": [
                { "__name": "levels", "__children": [level("a", 0), level("b", 320)] },
            ],
        });
        write_map(&map, &path).unwrap();
        path
    }

    #[test]
    fn edits_survive_a_save_in_the_binary_format() {
        let path = map_on_disk("edit");
        let mut map = MapFile::open(&path, None).unwrap();
        map.set_tile(1, pos2(320.0 + 17.0, 9.0), '9', None);
        assert!(map.modified);
        map.save().unwrap();
        assert!(!map.modified);

        let saved = MapFile::open(&path, None).unwrap();
        assert_eq!(saved.rooms[1].fg.get((2, 1)), '9');
        assert_eq!(saved.rooms[0].fg.get((2, 1)), EMPTY_TILE);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn save_as_writes_a_map_and_follows_it() {
        let source = map_on_disk("source");
        let copy = source.with_file_name(format!("summit-{}-copy.bin", std::process::id()));
        let mut map = MapFile::open(&source, None).unwrap();
        map.save_as(&copy).unwrap();
        assert_eq!(map.path, copy);
        assert_eq!(MapFile::open(&copy, None).unwrap().rooms.len(), 2);
        fs::remove_file(source).unwrap();
        fs::remove_file(copy).unwrap();
    }

    #[test]
    fn failed_save_keeps_the_original_file() {
        let path = map_on_disk("failure");
        let before = fs::read(&path).unwrap();
        assert!(write_map(&json!({ "__name": "Map" }), &path).is_err());
        assert_eq!(fs::read(&path).unwrap(), before);
        assert!(!path.with_extension("bin.tmp").exists());
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn placing_the_same_tile_is_not_a_change() {
        let path = map_on_disk("same");
        let mut map = MapFile::open(&path, None).unwrap();
        map.set_tile(0, pos2(0.0, 0.0), EMPTY_TILE, None);
        map.set_tile(0, pos2(-1.0, 0.0), '9', None);
        assert!(!map.modified);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn room_numbers_sort_as_numbers() {
        let mut names = ["b-00", "10", "2", "a-01b", "a-01", "1"];
        names.sort_by_cached_key(|name| sort_key(name));
        assert_eq!(names, ["1", "2", "10", "a-01", "a-01b", "b-00"]);
    }

    #[test]
    fn replacing_a_tile_extends_trimmed_text() {
        assert_eq!(replace_tile("11\n1", (2, 2), '9'), "11\n1\n009");
        assert_eq!(replace_tile("", (1, 0), '9'), "09");
        assert_eq!(replace_tile("é1", (1, 0), '0'), "é0");
    }
}
