use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use cairn::{decode_map, encode_map, DecodedElement};
use eframe::egui::Pos2;
use serde_json::Value;

use crate::data::assets::CelesteAssets;
use crate::map::document::{child, Document, History};
use crate::map::items::{set_tiles, TileLayer};
use crate::map::room::Room;

pub struct MapFile {
    pub path: PathBuf,
    pub rooms: Vec<Room>,
    pub history: History,
    document: Document,
    saved: Option<Document>,
    /// Room whose tiles are being painted.
    painted: Option<usize>,
}

impl MapFile {
    pub fn open(path: &Path, assets: Option<&CelesteAssets>) -> io::Result<Self> {
        Ok(Self::opened(path, read_map(path)?, assets))
    }

    /// A map just read from `path`, with nothing to save.
    pub fn opened(path: &Path, data: Value, assets: Option<&CelesteAssets>) -> Self {
        let document = Document::new(data);
        let mut map = Self::new(path, document.clone(), assets);
        map.saved = Some(document);
        map
    }

    /// A map that is not on disk yet.
    pub fn new(path: &Path, document: Document, assets: Option<&CelesteAssets>) -> Self {
        Self {
            path: path.to_path_buf(),
            rooms: document.levels.iter().map(|l| Room::parse(l.clone(), assets)).collect(),
            history: History::default(),
            document,
            saved: None,
            painted: None,
        }
    }

    pub fn name(&self) -> String {
        self.path.file_stem().unwrap_or_default().to_string_lossy().into_owned()
    }

    pub fn is_modified(&self) -> bool {
        !self.saved.as_ref().is_some_and(|saved| saved.is_same(&self.document))
    }

    pub fn document(&self) -> &Document {
        &self.document
    }

    /// Room indices sorted by name, numbers compared as numbers.
    pub fn rooms_by_name(&self) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.rooms.len()).collect();
        order.sort_by_cached_key(|&i| sort_key(&self.rooms[i].name));
        order
    }

    /// Where the game starts: the room named in the settings, or the one at the origin.
    pub fn first_room(&self) -> usize {
        let meta = child(&self.document.root, "meta");
        let mode = meta.and_then(|meta| child(meta, "mode"));
        let chosen = mode.and_then(|mode| mode["StartLevel"].as_str());
        let named = chosen.and_then(|name| self.rooms.iter().position(|room| room.name == name));
        named.or_else(|| self.room_at(Pos2::ZERO)).unwrap_or_default()
    }

    pub fn save(&mut self) -> io::Result<()> {
        write_map(&self.document.to_value(), &self.path)?;
        self.saved = Some(self.document.clone());
        Ok(())
    }

    pub fn save_as(&mut self, path: &Path) -> io::Result<()> {
        write_map(&self.document.to_value(), path)?;
        self.path = path.to_path_buf();
        self.saved = Some(self.document.clone());
        Ok(())
    }

    /// Writes a copy without touching the file nor what counts as saved.
    pub fn write_copy(&self, path: &Path) -> io::Result<()> {
        write_map(&self.document.to_value(), path)
    }

    pub fn reload_assets(&mut self, assets: Option<&CelesteAssets>) {
        self.rooms = self.document.levels.iter().map(|l| Room::parse(l.clone(), assets)).collect();
    }

    pub fn room_at(&self, p: Pos2) -> Option<usize> {
        self.rooms.iter().position(|room| room.contains(p))
    }

    /// Applies a change as one undoable step, or as part of the step being recorded.
    pub fn edit<R>(
        &mut self,
        label: &str,
        assets: Option<&CelesteAssets>,
        change: impl FnOnce(&mut Document) -> R,
    ) -> R {
        let alone = !self.history.is_open();
        self.history.begin(label, &self.document);
        let result = change(&mut self.document);
        if alone {
            self.history.commit(&self.document);
        }
        self.refresh(assets);
        result
    }

    pub fn begin(&mut self, label: &str) {
        self.history.begin(label, &self.document);
    }

    pub fn commit(&mut self, assets: Option<&CelesteAssets>) -> bool {
        let changed = self.history.commit(&self.document);
        self.refresh(assets);
        if let Some(room) = self.painted.take().filter(|&room| room < self.rooms.len()) {
            let old = self.rooms.remove(room);
            self.rooms.insert(room, old.look_again(assets));
        }
        changed
    }

    pub fn cancel(&mut self, assets: Option<&CelesteAssets>) {
        if let Some(document) = self.history.cancel() {
            self.replace(document, assets);
        }
    }

    pub fn undo(&mut self, assets: Option<&CelesteAssets>) {
        if let Some(document) = self.history.undo(&self.document) {
            self.replace(document, assets);
        }
    }

    pub fn redo(&mut self, assets: Option<&CelesteAssets>) {
        if let Some(document) = self.history.redo(&self.document) {
            self.replace(document, assets);
        }
    }

    pub fn go_to(&mut self, step: usize, assets: Option<&CelesteAssets>) {
        if let Some(document) = self.history.go_to(step, &self.document) {
            self.replace(document, assets);
        }
    }

    pub fn replace(&mut self, document: Document, assets: Option<&CelesteAssets>) {
        self.document = document;
        self.refresh(assets);
    }

    /// Paints cells while a stroke is going on. Objects are only looked at again at its end.
    pub fn paint_tiles(
        &mut self,
        room: usize,
        layer: TileLayer,
        cells: &[(usize, usize)],
        tile: char,
        assets: Option<&CelesteAssets>,
    ) {
        let Some(grid) = self.rooms.get(room).map(|r| r.tiles(layer)) else { return };
        let changes: Vec<_> =
            cells.iter().filter(|cell| grid.get(**cell) != tile).map(|cell| (*cell, tile)).collect();
        if changes.is_empty() {
            return;
        }
        let Some(level) = self.document.level_mut(room) else { return };
        set_tiles(level, layer, changes);
        let level = self.document.levels[room].clone();
        let old = self.rooms.remove(room);
        self.rooms.insert(room, old.with_new_tiles(level, assets));
        self.painted = Some(room);
    }

    /// Goes on looking at the objects around what changed. Returns whether there is more to do.
    pub fn review(&mut self, assets: Option<&CelesteAssets>, time: Duration) -> bool {
        let Some(assets) = assets else { return false };
        let until = Instant::now() + time;
        for room in self.rooms.iter_mut().filter(|room| room.is_in_review()) {
            room.review(assets, until);
        }
        self.rooms.iter().any(Room::is_in_review)
    }

    /// Rebuilds the rooms whose content changed, and only those.
    fn refresh(&mut self, assets: Option<&CelesteAssets>) {
        let mut old: Vec<Option<Room>> = std::mem::take(&mut self.rooms).into_iter().map(Some).collect();
        let mut reuse = |index: usize, level: &Arc<Value>| {
            let same = |room: &Option<Room>| room.as_ref().is_some_and(|r| Arc::ptr_eq(&r.level, level));
            let at = match old.get(index).is_some_and(same) {
                true => index,
                false => old.iter().position(same)?,
            };
            old[at].take()
        };
        let levels = self.document.levels.iter().enumerate();
        let kept: Vec<Option<Room>> = levels.map(|(i, level)| reuse(i, level)).collect();
        let same_count = kept.len() == old.len();
        let rooms = kept.into_iter().zip(&self.document.levels).enumerate();
        self.rooms = rooms
            .map(|(i, (kept, level))| {
                let before = old.get_mut(i).filter(|_| same_count).and_then(Option::take);
                kept.unwrap_or_else(|| match before {
                    Some(before) => before.changed(level.clone(), assets),
                    None => Room::parse(level.clone(), assets),
                })
            })
            .collect();
    }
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

pub fn read_map(path: &Path) -> io::Result<Value> {
    Ok(serde_json::to_value(decode_map(path)?)?)
}

/// Encodes next to the target and reads it back first, so a failed save never damages the map.
pub fn write_map(data: &Value, path: &Path) -> io::Result<()> {
    let map: DecodedElement = serde_json::from_value(data.clone())?;
    // Two windows can keep the same map at once.
    let draft = path.with_extension(format!("bin.{}.tmp", std::process::id()));
    encode_map(&map, &draft)
        .and_then(|_| decode_map(&draft))
        .and_then(|_| fs::rename(&draft, path))
        .inspect_err(|_| {
            let _ = fs::remove_file(&draft);
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::tile_xml::EMPTY_TILE;
    use crate::map::document::child_or_insert;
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
    fn maps_start_at_the_origin_or_where_their_settings_say() {
        let path = map_on_disk("start");
        let mut map = MapFile::open(&path, None).unwrap();
        map.edit("Move", None, |document| {
            document.level_mut(0).unwrap()["x"] = json!(-320);
            document.level_mut(1).unwrap()["x"] = json!(0);
        });
        assert_eq!(map.first_room(), 1);
        map.edit("Settings", None, |document| {
            let meta = child_or_insert(document.root_mut(), "meta");
            child_or_insert(meta, "mode")["StartLevel"] = json!("a");
        });
        assert_eq!(map.first_room(), 0);
        std::fs::remove_file(path).unwrap();
    }

    fn paint(map: &mut MapFile, room: usize, cell: (usize, usize), tile: char) {
        map.begin("Paint");
        map.paint_tiles(room, TileLayer::Foreground, &[cell], tile, None);
        map.commit(None);
    }

    #[test]
    fn edits_survive_a_save_in_the_binary_format() {
        let path = map_on_disk("edit");
        let mut map = MapFile::open(&path, None).unwrap();
        paint(&mut map, 1, (2, 1), '9');
        assert!(map.is_modified());
        map.save().unwrap();
        assert!(!map.is_modified());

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
        let drafts = fs::read_dir(path.parent().unwrap()).unwrap().flatten();
        let name = path.file_stem().unwrap().to_string_lossy().into_owned();
        let own = |file: &str| file.starts_with(&name) && file.ends_with(".tmp");
        assert!(!drafts.into_iter().any(|file| own(&file.file_name().to_string_lossy())));
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn placing_the_same_tile_is_not_a_change() {
        let path = map_on_disk("same");
        let mut map = MapFile::open(&path, None).unwrap();
        paint(&mut map, 0, (0, 0), EMPTY_TILE);
        assert!(!map.is_modified());
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn undoing_back_to_the_saved_version_leaves_nothing_to_save() {
        let path = map_on_disk("undo");
        let mut map = MapFile::open(&path, None).unwrap();
        paint(&mut map, 0, (3, 3), '9');
        map.undo(None);
        assert_eq!(map.rooms[0].fg.get((3, 3)), EMPTY_TILE);
        assert!(!map.is_modified());
        map.redo(None);
        assert_eq!(map.rooms[0].fg.get((3, 3)), '9');
        assert!(map.is_modified());
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn room_numbers_sort_as_numbers() {
        let mut names = ["b-00", "10", "2", "a-01b", "a-01", "1"];
        names.sort_by_cached_key(|name| sort_key(name));
        assert_eq!(names, ["1", "2", "10", "a-01", "a-01b", "b-00"]);
    }
}
