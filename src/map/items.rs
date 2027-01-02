//! Changes to the objects and tiles of a room, straight on the map data.

use eframe::egui::{vec2, Vec2};
use serde_json::{json, Map, Value};

use crate::language::t;
use crate::data::tile_xml::EMPTY_TILE;
use crate::map::document::{child, child_or_insert, children, children_mut, number};
use crate::plugins::Kind;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Layer {
    Entities,
    Triggers,
    FgDecals,
    BgDecals,
}

impl Layer {
    pub const ALL: [Self; 4] = [Self::Entities, Self::Triggers, Self::FgDecals, Self::BgDecals];

    pub fn element(self) -> &'static str {
        match self {
            Self::Entities => "entities",
            Self::Triggers => "triggers",
            Self::FgDecals => "fgdecals",
            Self::BgDecals => "bgdecals",
        }
    }

    pub fn kind(self) -> Option<Kind> {
        match self {
            Self::Entities => Some(Kind::Entity),
            Self::Triggers => Some(Kind::Trigger),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Entities => t("Entities"),
            Self::Triggers => t("Triggers"),
            Self::FgDecals => t("Foreground decals"),
            Self::BgDecals => t("Background decals"),
        }
    }
}

/// An object of a room, by position in its layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ItemId {
    pub layer: Layer,
    pub index: usize,
}

/// An object, or one of its nodes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Part {
    pub item: ItemId,
    pub node: Option<usize>,
}

pub fn item(level: &Value, id: ItemId) -> Option<&Value> {
    children(child(level, id.layer.element())).get(id.index)
}

pub fn item_mut(level: &mut Value, id: ItemId) -> Option<&mut Value> {
    children_mut(child_or_insert(level, id.layer.element())).get_mut(id.index)
}

/// Adds an object with an identifier of its own.
pub fn add(level: &mut Value, layer: Layer, mut item: Value) -> ItemId {
    if layer.kind().is_some() {
        item["id"] = next_id(level).into();
    }
    let items = children_mut(child_or_insert(level, layer.element()));
    items.push(item);
    ItemId { layer, index: items.len() - 1 }
}

fn next_id(level: &Value) -> i64 {
    [Layer::Entities, Layer::Triggers]
        .iter()
        .flat_map(|layer| children(child(level, layer.element())))
        .filter_map(|item| item["id"].as_i64())
        .max()
        .map_or(0, |id| id + 1)
}

/// Removes objects, and nodes of the objects that stay.
pub fn remove(level: &mut Value, parts: &[Part]) {
    let mut parts = parts.to_vec();
    parts.sort();
    for part in parts.iter().rev() {
        let whole_item_goes = parts.contains(&Part { node: None, ..*part });
        if part.node.is_some() && whole_item_goes {
            continue;
        }
        match part.node {
            None => {
                let items = children_mut(child_or_insert(level, part.item.layer.element()));
                if part.item.index < items.len() {
                    items.remove(part.item.index);
                }
            }
            Some(node) => {
                let Some(item) = item_mut(level, part.item) else { continue };
                let nodes = children_mut(item);
                if node < nodes.len() {
                    nodes.remove(node);
                }
            }
        }
    }
}

/// Moves objects with their nodes, and nodes selected on their own.
pub fn translate(level: &mut Value, parts: &[Part], offset: Vec2) {
    for part in parts {
        let whole_item_moves = part.node.is_some() && parts.contains(&Part { node: None, ..*part });
        if whole_item_moves {
            continue;
        }
        let Some(item) = item_mut(level, part.item) else { continue };
        match part.node {
            Some(node) => {
                if let Some(node) = children_mut(item).get_mut(node) {
                    shift(node, offset);
                }
            }
            None => {
                shift_with_nodes(item, offset);
            }
        }
    }
}

pub fn shift(element: &mut Value, offset: Vec2) {
    for (key, delta) in [("x", offset.x), ("y", offset.y)] {
        let value = number(element, key).unwrap_or(0.0) + delta;
        element[key] = tidy_number(value);
    }
}

pub fn shift_with_nodes(item: &mut Value, offset: Vec2) {
    shift(item, offset);
    if let Some(nodes) = item.get_mut("__children").and_then(Value::as_array_mut) {
        nodes.iter_mut().for_each(|node| shift(node, offset));
    }
}

/// Whole numbers are stored as integers, which is how the game wrote them.
pub fn tidy_number(value: f32) -> Value {
    if value.fract() == 0.0 {
        return (value as i64).into();
    }
    json!(value)
}

pub fn add_node(level: &mut Value, id: ItemId, offset: Vec2) -> Option<usize> {
    let item = item_mut(level, id)?;
    let last = children(Some(item)).last().unwrap_or(item);
    let x = number(last, "x").unwrap_or(0.0) + offset.x;
    let y = number(last, "y").unwrap_or(0.0) + offset.y;
    let nodes = children_mut(item);
    nodes.push(json!({ "__name": "node", "x": tidy_number(x), "y": tidy_number(y) }));
    Some(nodes.len() - 1)
}

/// Grows or shrinks an object from one of its sides, and keeps it at least `minimum` large.
pub fn resize(item: &mut Value, delta: Vec2, from_left: bool, from_top: bool, minimum: Vec2) {
    for (size, position, delta, moves, minimum) in [
        ("width", "x", delta.x, from_left, minimum.x),
        ("height", "y", delta.y, from_top, minimum.y),
    ] {
        let Some(old) = number(item, size) else { continue };
        let growth = if moves { -delta } else { delta };
        let new = (old + growth).max(minimum);
        item[size] = tidy_number(new);
        if moves {
            let start = number(item, position).unwrap_or(0.0);
            item[position] = tidy_number(start + old - new);
        }
    }
}

pub fn attributes(item: &Value) -> Map<String, Value> {
    let mut attributes = item.as_object().cloned().unwrap_or_default();
    attributes.retain(|key, _| !key.starts_with("__"));
    attributes
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TileLayer {
    Foreground,
    Background,
}

impl TileLayer {
    fn element(self) -> &'static str {
        match self {
            Self::Foreground => "solids",
            Self::Background => "bg",
        }
    }
}

pub fn set_tiles(
    level: &mut Value,
    layer: TileLayer,
    cells: impl IntoIterator<Item = ((usize, usize), char)>,
) {
    let element = child_or_insert(level, layer.element());
    let text = element["innerText"].as_str().unwrap_or_default();
    let mut rows = parse_rows(text);
    for ((x, y), tile) in cells {
        if rows.len() <= y {
            rows.resize(y + 1, Vec::new());
        }
        if rows[y].len() <= x {
            rows[y].resize(x + 1, EMPTY_TILE);
        }
        rows[y][x] = tile;
    }
    element["innerText"] = join_rows(rows).into();
}

/// Keeps tiles in place when cells are added to or taken from the left and top.
pub fn shift_tiles(level: &mut Value, columns: i32, rows: i32, size: (usize, usize)) {
    for layer in [TileLayer::Foreground, TileLayer::Background] {
        let element = child_or_insert(level, layer.element());
        let old = parse_rows(element["innerText"].as_str().unwrap_or_default());
        let tile_at = |x: i32, y: i32| {
            let row = old.get(usize::try_from(y).ok()?)?;
            row.get(usize::try_from(x).ok()?).copied()
        };
        let new = (0..size.1 as i32)
            .map(|y| {
                (0..size.0 as i32)
                    .map(|x| tile_at(x - columns, y - rows).unwrap_or(EMPTY_TILE))
                    .collect()
            })
            .collect();
        element["innerText"] = join_rows(new).into();
    }
}

/// Rows of a layer, without the air the map leaves out.
pub fn tiles(level: &Value, layer: TileLayer) -> Vec<Vec<char>> {
    let text = child(level, layer.element()).and_then(|element| element["innerText"].as_str());
    parse_rows(text.unwrap_or_default())
}

fn parse_rows(text: &str) -> Vec<Vec<char>> {
    text.lines().map(|row| row.chars().collect()).collect()
}

/// Trailing air is left out, like in the maps of the game.
fn join_rows(rows: Vec<Vec<char>>) -> String {
    let rows: Vec<String> = rows
        .into_iter()
        .map(|row| row.into_iter().collect::<String>().trim_end_matches(EMPTY_TILE).to_string())
        .collect();
    rows.join("\n").trim_end_matches('\n').to_string()
}

/// Top left corner of a group of objects.
pub fn corner_of<'a>(items: impl Iterator<Item = &'a Value>) -> Vec2 {
    items.map(position).reduce(Vec2::min).unwrap_or_default()
}

pub fn position(element: &Value) -> Vec2 {
    vec2(number(element, "x").unwrap_or(0.0), number(element, "y").unwrap_or(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENTITY: ItemId = ItemId { layer: Layer::Entities, index: 0 };

    fn level() -> Value {
        json!({ "__children": [{ "__name": "entities", "__children": [
            { "__name": "zipMover", "id": 4, "x": 8, "y": 8, "width": 16, "height": 24,
              "__children": [{ "__name": "node", "x": 80, "y": 8 }] },
            { "__name": "refill", "id": 7, "x": 0, "y": 0 },
        ]}]})
    }

    #[test]
    fn new_items_get_a_free_identifier() {
        let mut level = level();
        let id = add(&mut level, Layer::Triggers, json!({ "__name": "windTrigger" }));
        assert_eq!(item(&level, id).unwrap()["id"], 8);
        add(&mut level, Layer::FgDecals, json!({ "__name": "decal" }));
        assert!(item(&level, ItemId { layer: Layer::FgDecals, index: 0 }).unwrap()["id"].is_null());
    }

    #[test]
    fn moving_an_item_takes_its_nodes_along_once() {
        let mut level = level();
        let parts = [Part { item: ENTITY, node: None }, Part { item: ENTITY, node: Some(0) }];
        translate(&mut level, &parts, vec2(8.0, -4.0));
        let moved = item(&level, ENTITY).unwrap();
        assert_eq!((&moved["x"], &moved["y"]), (&json!(16), &json!(4)));
        assert_eq!(moved["__children"][0]["x"], 88);
    }

    #[test]
    fn moving_a_node_leaves_its_item() {
        let mut level = level();
        translate(&mut level, &[Part { item: ENTITY, node: Some(0) }], vec2(0.5, 0.0));
        let item = item(&level, ENTITY).unwrap();
        assert_eq!(item["x"], 8);
        assert_eq!(item["__children"][0]["x"], 80.5);
    }

    #[test]
    fn removing_several_items_keeps_the_others() {
        let mut level = level();
        let refill = ItemId { index: 1, ..ENTITY };
        remove(&mut level, &[Part { item: ENTITY, node: Some(0) }, Part { item: refill, node: None }]);
        let left = children(child(&level, "entities"));
        assert_eq!(left.len(), 1);
        assert!(children(Some(&left[0])).is_empty());
    }

    #[test]
    fn resizing_from_the_left_keeps_the_right_side() {
        let mut item = json!({ "x": 8, "y": 8, "width": 16, "height": 24 });
        resize(&mut item, vec2(-8.0, 8.0), true, false, vec2(8.0, 8.0));
        assert_eq!(item, json!({ "x": 0, "y": 8, "width": 24, "height": 32 }));
        resize(&mut item, vec2(100.0, 0.0), true, false, vec2(8.0, 8.0));
        assert_eq!((&item["x"], &item["width"]), (&json!(16), &json!(8)));
    }

    #[test]
    fn tiles_are_written_without_trailing_air() {
        let mut level = json!({});
        set_tiles(&mut level, TileLayer::Foreground, [((2, 1), '3'), ((0, 0), '9')]);
        assert_eq!(child(&level, "solids").unwrap()["innerText"], "9\n003");
        set_tiles(&mut level, TileLayer::Foreground, [((2, 1), '0')]);
        assert_eq!(child(&level, "solids").unwrap()["innerText"], "9");
    }

    #[test]
    fn growing_a_room_to_the_left_shifts_its_tiles() {
        let mut level = json!({});
        set_tiles(&mut level, TileLayer::Background, [((0, 0), '1')]);
        shift_tiles(&mut level, 2, 1, (4, 4));
        assert_eq!(child(&level, "bg").unwrap()["innerText"], "\n001");
    }
}
