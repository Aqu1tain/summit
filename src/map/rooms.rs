//! Changes to rooms as a whole.

use std::sync::Arc;

use eframe::egui::{pos2, Rect, Vec2};
use serde_json::{json, Value};

use crate::map::document::{children_mut, number, Document};
use crate::map::items::{position, shift, shift_tiles, shift_with_nodes, tidy_number, Layer};
use crate::map::plans;
use crate::map::room::TILE_PX;

pub const MINIMUM_SIZE: Vec2 = Vec2::new(8.0, 8.0);
pub const SCREEN_SIZE: Vec2 = Vec2::new(320.0, 184.0);

/// Adds a room with a spawn point, ready to be played.
pub fn add(document: &mut Document, name: &str, bounds: Rect) -> usize {
    let size = bounds.size();
    let spawn = json!({
        "__name": "player", "id": 0, "isDefaultSpawn": false,
        "x": tidy_number((size.x / 16.0).floor() * TILE_PX),
        "y": tidy_number((size.y / 16.0).floor() * TILE_PX),
    });
    let level = json!({
        "__name": "level", "name": format!("lvl_{}", free_name(document, name)),
        "x": tidy_number(bounds.min.x), "y": tidy_number(bounds.min.y),
        "width": tidy_number(size.x), "height": tidy_number(size.y),
        "windPattern": "None", "dark": false, "space": false, "underwater": false,
        "whisper": false, "disableDownTransition": false, "delayAltMusicFade": false,
        "music": "", "alt_music": "", "ambience": "", "musicProgress": "", "ambienceProgress": "",
        "musicLayer1": true, "musicLayer2": true, "musicLayer3": true, "musicLayer4": true,
        "c": 0, "cameraOffsetX": 0, "cameraOffsetY": 0,
        "__children": [
            { "__name": "solids" }, { "__name": "bg" },
            { "__name": "entities", "__children": [spawn] },
        ],
    });
    insert(document, level)
}

/// Adds an existing room, from this map or another, under a name of its own.
pub fn insert(document: &mut Document, mut level: Value) -> usize {
    let name = level["name"].as_str().unwrap_or_default().trim_start_matches("lvl_").to_string();
    level["name"] = format!("lvl_{}", free_name(document, &name)).into();
    document.levels.push(Arc::new(level));
    document.levels.len() - 1
}

/// The name itself when nobody has it, or the next one in the series: a-01, a-02…
pub fn free_name(document: &Document, wanted: &str) -> String {
    let taken = |name: &str| {
        let full = format!("lvl_{name}");
        document.levels.iter().any(|level| level["name"] == full.as_str())
    };
    if !wanted.is_empty() && !taken(wanted) {
        return wanted.to_string();
    }
    let prefix = wanted.trim_end_matches(|c: char| c.is_ascii_digit());
    let digits = &wanted[prefix.len()..];
    let (prefix, width) = match (prefix, digits) {
        ("", "") => ("a-", 2),
        (prefix, "") => return (2..).map(|n| format!("{prefix}-{n}")).find(|n| !taken(n)).unwrap(),
        (prefix, digits) => (prefix, digits.len()),
    };
    let first: u64 = digits.parse().unwrap_or(0);
    (first..).map(|n| format!("{prefix}{n:0width$}")).find(|name| !taken(name)).unwrap()
}

pub fn bounds(level: &Value) -> Rect {
    let min = position(level).to_pos2();
    let side = |key, default| number(level, key).unwrap_or(default);
    Rect::from_min_size(min, Vec2::new(side("width", SCREEN_SIZE.x), side("height", SCREEN_SIZE.y)))
}

pub fn translate(document: &mut Document, rooms: &[usize], offset: Vec2) {
    for &room in rooms {
        if let Some(level) = document.level_mut(room) {
            shift(level, offset);
        }
    }
}

/// Changes the bounds of a room while everything inside stays where it is on the map.
pub fn set_bounds(level: &mut Value, new: Rect) {
    let old = bounds(level);
    let offset = old.min - new.min;
    level["x"] = tidy_number(new.min.x);
    level["y"] = tidy_number(new.min.y);
    level["width"] = tidy_number(new.width());
    level["height"] = tidy_number(new.height());

    let cells = |length: f32| (length / TILE_PX).round() as i32;
    let size = ((new.width() / TILE_PX).ceil() as usize, (new.height() / TILE_PX).ceil() as usize);
    shift_tiles(level, cells(offset.x), cells(offset.y), size);
    if offset == Vec2::ZERO {
        return;
    }
    plans::shift_all(level, offset);
    let layers = Layer::ALL.map(Layer::element);
    for layer in children_mut(level).iter_mut() {
        if !layers.iter().any(|name| layer["__name"] == *name) {
            continue;
        }
        for item in children_mut(layer) {
            shift_with_nodes(item, offset);
        }
    }
}

/// How far to the right rooms find free space, at the same height.
pub fn spot_beside(document: &Document, rooms: &[usize]) -> Option<Vec2> {
    let sources: Vec<Rect> =
        rooms.iter().filter_map(|&room| Some(bounds(document.levels.get(room)?))).collect();
    let all = sources.iter().copied().reduce(Rect::union)?;
    let others: Vec<Rect> = document.levels.iter().map(|level| bounds(level)).collect();
    let mut offset = all.width();
    loop {
        let blocked = sources.iter().find_map(|source| {
            let spot = source.translate(Vec2::new(offset, 0.0));
            others.iter().find(|other| overlap(**other, spot)).map(|other| other.max.x - spot.min.x)
        });
        match blocked {
            Some(further) => offset += further,
            None => return Some(Vec2::new(offset, 0.0)),
        }
    }
}

pub fn overlap(a: Rect, b: Rect) -> bool {
    a.min.x < b.max.x && b.min.x < a.max.x && a.min.y < b.max.y && b.min.y < a.max.y
}

pub fn snapped(rect: Rect) -> Rect {
    let snap = |v: f32| (v / TILE_PX).round() * TILE_PX;
    let min = pos2(snap(rect.min.x), snap(rect.min.y));
    let size = Vec2::new(snap(rect.width()), snap(rect.height())).max(MINIMUM_SIZE);
    Rect::from_min_size(min, size)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::document::{child, children};
    use crate::map::items::{set_tiles, TileLayer};
    use eframe::egui::vec2;

    fn document() -> Document {
        let mut document = Document::empty("test");
        add(&mut document, "a-01", Rect::from_min_size(pos2(0.0, 0.0), SCREEN_SIZE));
        document
    }

    #[test]
    fn new_rooms_can_be_played() {
        let document = document();
        let entities = children(child(&document.levels[0], "entities"));
        assert_eq!(entities[0]["__name"], "player");
        assert_eq!(document.levels[0]["name"], "lvl_a-01");
    }

    #[test]
    fn names_follow_the_series() {
        let document = document();
        assert_eq!(free_name(&document, "a-01"), "a-02");
        assert_eq!(free_name(&document, "b-00"), "b-00");
        assert_eq!(free_name(&document, ""), "a-00");
    }

    #[test]
    fn copies_land_on_free_ground() {
        let mut document = document();
        let right = Rect::from_min_size(pos2(320.0, 0.0), vec2(400.0, 184.0));
        add(&mut document, "a-02", right);
        assert_eq!(spot_beside(&document, &[0]), Some(vec2(720.0, 0.0)));
    }

    #[test]
    fn resizing_from_the_left_leaves_objects_in_place() {
        let mut document = document();
        let level = document.level_mut(0).unwrap();
        set_tiles(level, TileLayer::Foreground, [((0, 0), '3')]);
        let spawn_on_map = |level: &Value| {
            position(&children(child(level, "entities"))[0]) + position(level)
        };
        let before = spawn_on_map(level);
        set_bounds(level, Rect::from_min_max(pos2(-16.0, 0.0), pos2(320.0, 184.0)));
        assert_eq!(spawn_on_map(level), before);
        assert_eq!(child(level, "solids").unwrap()["innerText"], "003");
        assert_eq!(level["width"], 336);
    }
}
