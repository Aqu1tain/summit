//! What is meant to be built, laid over a room. A plan is a small room of its own, kept in the
//! map beside the objects, where the game does not look.

use eframe::egui::Vec2;
use serde_json::{json, Value};

use crate::data::tile_xml::EMPTY_TILE;
use crate::map::areas::{self, Cells, Piece, Scope};
use crate::map::document::{child, child_or_insert, children, children_mut, number};
use crate::map::items::{position, shift, tiles, Layer, TileLayer};
use crate::map::room::TILE_PX;

const PLANS: &str = "plans";
/// Holds what the whole room has to become, such as windy.
const SETTINGS: &str = "settings";

pub fn plans(level: &Value) -> &[Value] {
    children(child(level, PLANS))
}

fn plans_mut(level: &mut Value) -> &mut Vec<Value> {
    children_mut(child_or_insert(level, PLANS))
}

pub fn of_piece(name: &str, piece: &Piece, settings: &[(&str, Value)]) -> Value {
    let mut plan = areas::alone(piece);
    plan["__name"] = "plan".into();
    plan["name"] = name.into();
    if !settings.is_empty() {
        let mut room = json!({ "__name": SETTINGS });
        for (key, value) in settings {
            room[*key] = value.clone();
        }
        children_mut(&mut plan).push(room);
    }
    plan
}

/// Words over a part of the room, with nothing to build.
pub fn note(text: &str, width: i32, height: i32) -> Value {
    of_piece(text, &Piece::new(width, height, Default::default(), Vec::new()), &[])
}

pub fn solid(width: i32, height: i32, tile: char) -> Value {
    let rows = vec![tile.to_string().repeat(width as usize); height as usize];
    of_piece("", &Piece::new(width, height, [rows, Vec::new()], Vec::new()), &[])
}

pub fn is_note(plan: &Value) -> bool {
    let empty = |layer| tiles(plan, layer).iter().flatten().all(|tile| *tile == EMPTY_TILE);
    let bare = |layer: Layer| children(child(plan, layer.element())).is_empty();
    empty(TileLayer::Foreground) && empty(TileLayer::Background) && Layer::ALL.into_iter().all(bare)
}

/// Where a plan is, in tiles of its room.
pub fn cells(plan: &Value) -> Cells {
    let in_tiles = |length: f32| (length / TILE_PX).round() as i32;
    let side = |key: &str| in_tiles(number(plan, key).unwrap_or(TILE_PX)).max(1);
    let at = position(plan);
    Cells { x: in_tiles(at.x), y: in_tiles(at.y), width: side("width"), height: side("height") }
}

pub fn put_at(plan: &mut Value, (x, y): (i32, i32)) {
    let pixels = |tiles: i32| Value::from(i64::from(tiles) * TILE_PX as i64);
    (plan["x"], plan["y"]) = (pixels(x), pixels(y));
}

pub fn add(level: &mut Value, plan: Value) -> usize {
    let plans = plans_mut(level);
    plans.push(plan);
    plans.len() - 1
}

pub fn get_mut(level: &mut Value, index: usize) -> Option<&mut Value> {
    plans_mut(level).get_mut(index)
}

pub fn remove(level: &mut Value, index: usize) -> Option<Value> {
    let plans = plans_mut(level);
    let plan = (index < plans.len()).then(|| plans.remove(index));
    if plans.is_empty() {
        children_mut(level).retain(|child| child["__name"] != PLANS);
    }
    plan
}

pub fn shift_all(level: &mut Value, offset: Vec2) {
    if !plans(level).is_empty() {
        plans_mut(level).iter_mut().for_each(|plan| shift(plan, offset));
    }
}

/// The plan becomes part of a room of this size: its ground and its air replace what was there.
pub fn build(level: &mut Value, index: usize, size: (usize, usize)) -> Option<Cells> {
    let plan = remove(level, index)?;
    let cells = cells(&plan);
    let everything = Scope { tiles: vec![TileLayer::Foreground, TileLayer::Background], objects: Layer::ALL.to_vec() };
    // Objects held by the last wall of a plan are right at its end.
    let whole = Cells { x: 0, y: 0, width: cells.width + 1, height: cells.height + 1 };
    let piece = areas::take(&plan, whole, &everything);
    if let Some(inside) = cells.within(size) {
        areas::clear(level, inside, &Scope { tiles: vec![TileLayer::Foreground], objects: Vec::new() });
    }
    areas::put(level, &piece, (cells.x, cells.y), size);
    let settings = child(&plan, SETTINGS).and_then(Value::as_object).into_iter().flatten();
    for (key, value) in settings.filter(|(key, _)| !key.starts_with("__")) {
        level[key] = value.clone();
    }
    Some(cells)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn level() -> Value {
        json!({ "__name": "level", "width": 80, "height": 40, "__children": [
            { "__name": "solids", "innerText": "3333333333\n3333333333" },
            { "__name": "entities", "__children": [{ "__name": "player", "id": 4, "x": 8, "y": 32 }] },
        ] })
    }

    fn plan() -> Value {
        let rows = vec!["000".to_string(), "a0a".to_string()];
        let spring = json!({ "__name": "wallSpringRight", "x": 24, "y": 4 });
        let piece = Piece::new(3, 2, [rows, Vec::new()], vec![("entities".to_string(), spring)]);
        of_piece("Spring", &piece, &[("windPattern", "Up".into())])
    }

    #[test]
    fn what_is_planned_replaces_what_was_there() {
        let mut level = level();
        let mut plan = plan();
        put_at(&mut plan, (2, 1));
        let index = add(&mut level, plan);
        assert_eq!(cells(&plans(&level)[index]), Cells { x: 2, y: 1, width: 3, height: 2 });
        build(&mut level, index, (10, 5)).unwrap();
        let tiles = child(&level, "solids").unwrap()["innerText"].as_str().unwrap();
        assert_eq!(tiles, "3333333333\n3300033333\n00a0a");
        let spring = &children(child(&level, "entities"))[1];
        assert_eq!((&spring["x"], &spring["y"], &spring["id"]), (&json!(40), &json!(12), &json!(5)));
        assert_eq!(level["windPattern"], "Up");
        assert!(child(&level, PLANS).is_none(), "nothing is left of the plan");
    }

    #[test]
    fn notes_have_nothing_to_build() {
        assert!(is_note(&note("Secret here", 4, 2)));
        assert!(!is_note(&solid(4, 2, '3')));
        assert!(!is_note(&plan()));
    }

    #[test]
    fn plans_outside_the_room_are_cut() {
        let mut level = level();
        let mut ground = solid(4, 4, '5');
        put_at(&mut ground, (-2, 3));
        let index = add(&mut level, ground);
        build(&mut level, index, (10, 5)).unwrap();
        let tiles = child(&level, "solids").unwrap()["innerText"].as_str().unwrap();
        assert_eq!(tiles, "3333333333\n3333333333\n\n55\n55");
    }
}
