//! Pictures of rooms as they were: what each step of the history and each earlier
//! version of the map changed.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use eframe::egui::{pos2, vec2, Pos2, Rect, Vec2};
use serde_json::{json, Value};

use crate::app::CelesteMapEditor;
use crate::data::assets::CelesteAssets;
use crate::map::document::{child, children, number, Document};
use crate::map::file::read_map;
use crate::map::items::{position, Layer};
use crate::map::room::{Room, TILE_PX};

/// What a picture shows at least, as wide as the screen of the game.
const FRAME: Vec2 = vec2(160.0, 90.0);
const KEPT: usize = 48;

pub struct Shot {
    pub room: Room,
    /// What changed, on the map: the whole room when there is nothing to compare it with.
    pub change: Rect,
    /// The room before and after, kept so that no other takes their place in memory.
    _of: [Option<Arc<Value>>; 2],
}

/// An earlier version, compared with the map as it is now.
pub struct Earlier {
    pub shot: Option<Shot>,
    pub changed_rooms: usize,
}

/// The same content is at the same place in memory.
type Key = (usize, usize);

#[derive(Default)]
pub struct Shots {
    steps: HashMap<Key, Rc<Shot>>,
    versions: HashMap<PathBuf, Option<Rc<Earlier>>>,
}

impl Shots {
    pub fn forget_versions(&mut self) {
        self.versions.clear();
    }
}

impl Shot {
    fn new(before: Option<Arc<Value>>, after: Arc<Value>, assets: Option<&CelesteAssets>) -> Self {
        let change = before.as_ref().and_then(|before| changed_area(before, &after));
        let near = change.map(|area| Arc::new(around(&after, framing(area))));
        let room = Room::parse(near.unwrap_or_else(|| after.clone()), assets);
        let change = change.map(|area| area.translate(room.bounds.min.to_vec2()));
        Self { change: change.unwrap_or(room.bounds), room, _of: [before, Some(after)] }
    }

    pub fn frame(&self) -> Rect {
        framing(self.change)
    }
}

/// What to show so that a change fills the picture without being cut.
fn framing(change: Rect) -> Rect {
    let change = change.expand(8.0);
    let scale = (change.size() / FRAME).max_elem().max(1.0);
    Rect::from_center_size(change.center(), FRAME * scale)
}

/// The room with only the objects that can show in a picture, as large rooms take long to draw.
fn around(level: &Value, frame: Rect) -> Value {
    const MARGIN: f32 = 128.0;
    let near = frame.expand(MARGIN);
    let objects = |list: &Value| {
        let kept = children(Some(list)).iter().filter(|item| area_of(item).intersects(near));
        json!({ "__name": list["__name"], "__children": kept.collect::<Vec<_>>() })
    };
    let is_objects = |list: &Value| Layer::ALL.iter().any(|layer| list["__name"] == layer.element());
    let lists = children(Some(level)).iter();
    let lists: Vec<Value> = lists.map(|l| if is_objects(l) { objects(l) } else { l.clone() }).collect();
    let attributes = level.as_object().into_iter().flatten().filter(|(key, _)| *key != "__children");
    let mut near: Value = attributes.map(|(key, value)| (key.clone(), value.clone())).collect();
    near["__children"] = lists.into();
    near
}

impl CelesteMapEditor {
    /// What a step of the history changed. Nothing for one that did not touch the rooms.
    pub fn shot_of_step(&mut self, step: usize, in_time: bool) -> Option<Rc<Shot>> {
        let map = self.map.as_ref()?;
        let state = |step| map.history.state(step, map.document());
        let (before, after) = (state(step.checked_sub(1)?)?, state(step)?);
        let (before, after) = changed_room(before, after)?;
        let address = |level: &Arc<Value>| Arc::as_ptr(level) as usize;
        let key = (before.map_or(0, address), address(after));
        if let Some(shot) = self.shots.steps.get(&key) {
            return Some(shot.clone());
        }
        if !in_time {
            return None;
        }
        let shot = Rc::new(Shot::new(before.cloned(), after.clone(), self.assets.as_ref()));
        if self.shots.steps.len() >= KEPT {
            self.shots.steps.clear();
        }
        self.shots.steps.insert(key, shot.clone());
        Some(shot)
    }

    /// An earlier version of the map, or nothing while there is no time to read it.
    pub fn earlier(&mut self, version: &Path, in_time: bool) -> Option<Rc<Earlier>> {
        if let Some(known) = self.shots.versions.get(version) {
            return known.clone();
        }
        if !in_time {
            return None;
        }
        let now = self.map.as_ref()?.document();
        let read = read_map(version).ok().map(Document::new);
        let earlier = read.map(|then| Rc::new(compare(now, then, self.current_room, self.assets.as_ref())));
        self.shots.versions.insert(version.to_path_buf(), earlier.clone());
        earlier
    }

    pub fn knows_version(&self, version: &Path) -> bool {
        self.shots.versions.contains_key(version)
    }
}

/// Shows the current room when it is among those that changed.
fn compare(now: &Document, then: Document, current: usize, assets: Option<&CelesteAssets>) -> Earlier {
    let same_room = |level: &Value| now.levels.iter().position(|other| other["name"] == level["name"]);
    let changed: Vec<(Option<usize>, &Arc<Value>)> = then
        .levels
        .iter()
        .map(|level| (same_room(level), level))
        .filter(|(index, level)| index.is_none_or(|index| now.levels[index] != **level))
        .collect();
    let gone = now.levels.iter().filter(|level| !then.levels.iter().any(|old| old["name"] == level["name"]));
    let changed_rooms = changed.len() + gone.count();
    let shown = changed.iter().find(|(index, _)| *index == Some(current)).or(changed.first());
    let shot = match shown {
        Some((index, level)) => {
            Some(Shot::new(index.map(|index| now.levels[index].clone()), (*level).clone(), assets))
        }
        None => then.levels.get(current).map(|level| Shot::new(None, level.clone(), assets)),
    };
    Earlier { shot, changed_rooms }
}

/// The first room that is not the same, or the one that was added.
fn changed_room<'a>(
    before: &'a Document,
    after: &'a Document,
) -> Option<(Option<&'a Arc<Value>>, &'a Arc<Value>)> {
    if before.levels.len() < after.levels.len() {
        let known = |level: &Arc<Value>| before.levels.iter().any(|old| Arc::ptr_eq(old, level));
        return after.levels.iter().find(|level| !known(level)).map(|level| (None, level));
    }
    let mut pairs = before.levels.iter().zip(&after.levels);
    pairs.find(|(old, new)| !Arc::ptr_eq(old, new)).map(|(old, new)| (Some(old), new))
}

/// What is not the same in two versions of a room, from its corner.
fn changed_area(before: &Value, after: &Value) -> Option<Rect> {
    let areas = ["solids", "bg"].into_iter().filter_map(|layer| changed_tiles(before, after, layer));
    let objects = Layer::ALL.into_iter().filter_map(|layer| changed_objects(before, after, layer));
    areas.chain(objects).reduce(Rect::union)
}

fn changed_tiles(before: &Value, after: &Value, layer: &str) -> Option<Rect> {
    let text = |level| child(level, layer).and_then(|tiles| tiles["innerText"].as_str()).unwrap_or_default();
    let (before, after) = (text(before), text(after));
    if before == after {
        return None;
    }
    let rows = |text: &str| text.split('\n').map(|row| row.chars().collect()).collect::<Vec<Vec<char>>>();
    let (before, after) = (rows(before), rows(after));
    let cell = |rows: &[Vec<char>], x: usize, y: usize| {
        rows.get(y).and_then(|row| row.get(x)).copied().unwrap_or('0')
    };
    let mut area: Option<Rect> = None;
    for y in 0..before.len().max(after.len()) {
        let width = |rows: &[Vec<char>]| rows.get(y).map_or(0, Vec::len);
        for x in (0..width(&before).max(width(&after))).filter(|&x| cell(&before, x, y) != cell(&after, x, y)) {
            let corner = pos2(x as f32 * TILE_PX, y as f32 * TILE_PX);
            let tile = Rect::from_min_size(corner, Vec2::splat(TILE_PX));
            area = Some(area.map_or(tile, |area| area.union(tile)));
        }
    }
    area
}

fn changed_objects(before: &Value, after: &Value, layer: Layer) -> Option<Rect> {
    let list = |level| children(child(level, layer.element()));
    let (before, after) = (list(before), list(after));
    let start = before.iter().zip(after).take_while(|(a, b)| a == b).count();
    let (before, after) = (&before[start..], &after[start..]);
    let end = before.iter().rev().zip(after.iter().rev()).take_while(|(a, b)| a == b).count();
    let (before, after) = (&before[..before.len() - end], &after[..after.len() - end]);
    let moved = |list: &'_ [Value], other: &[Value]| {
        list.iter().filter(|item| !other.contains(item)).map(area_of).reduce(Rect::union)
    };
    match (moved(before, after), moved(after, before)) {
        (Some(a), Some(b)) => Some(a.union(b)),
        (a, b) => a.or(b),
    }
}

fn area_of(item: &Value) -> Rect {
    let size = vec2(number(item, "width").unwrap_or_default(), number(item, "height").unwrap_or_default());
    let corner: Pos2 = position(item).to_pos2();
    Rect::from_min_size(corner, size).expand(if size == Vec2::ZERO { 8.0 } else { 0.0 })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn level(name: &str, tiles: &str, entities: Value) -> Value {
        json!({ "name": name, "x": 0, "y": 0, "width": 320, "height": 184, "__children": [
            { "__name": "solids", "innerText": tiles },
            { "__name": "entities", "__children": entities },
        ] })
    }

    #[test]
    fn tiles_and_objects_that_changed_are_framed() {
        let before = level("a", "00\n00", json!([{ "x": 80, "y": 40 }, { "x": 9, "y": 9 }]));
        let painted = level("a", "00\n003", json!([{ "x": 80, "y": 40 }, { "x": 9, "y": 9 }]));
        let tile = Rect::from_min_size(pos2(16.0, 8.0), Vec2::splat(8.0));
        assert_eq!(changed_area(&before, &painted), Some(tile));
        let moved = level("a", "00\n00", json!([{ "x": 120, "y": 40 }, { "x": 9, "y": 9 }]));
        let both = Rect::from_min_max(pos2(72.0, 32.0), pos2(128.0, 48.0));
        assert_eq!(changed_area(&before, &moved), Some(both));
        assert_eq!(changed_area(&before, &before), None);
    }

    #[test]
    fn only_objects_near_the_change_are_drawn() {
        let level = level("a", "3", json!([{ "x": 80, "y": 40 }, { "x": 900, "y": 9 }]));
        let near = around(&level, framing(Rect::from_min_size(pos2(60.0, 40.0), vec2(8.0, 8.0))));
        assert_eq!(child(&near, "entities").unwrap()["__children"], json!([{ "x": 80, "y": 40 }]));
        assert_eq!(child(&near, "solids"), child(&level, "solids"));
        assert_eq!(near["width"], 320);
    }

    #[test]
    fn versions_tell_how_many_rooms_differ() {
        let document = |levels: Vec<Value>| {
            Document::new(json!({ "__children": [{ "__name": "levels", "__children": levels }] }))
        };
        let now = document(vec![level("a", "0", json!([])), level("b", "0", json!([])), level("c", "0", json!([]))]);
        let then = document(vec![level("a", "0", json!([])), level("b", "3", json!([]))]);
        let earlier = compare(&now, then, 0, None);
        assert_eq!(earlier.changed_rooms, 2);
        assert_eq!(earlier.shot.unwrap().room.name, "b");
    }
}
