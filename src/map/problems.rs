//! Mistakes that would only show up in the game.

use std::collections::{BTreeSet, HashMap, HashSet};

use eframe::egui::Rect;
use serde_json::Value;

use crate::language::{say, t};
use crate::data::assets::CelesteAssets;
use crate::map::document::{child, children, number, Document};
use crate::map::items::{item_mut, ItemId, Layer};
use crate::map::room::decal_path;
use crate::map::rooms;

#[derive(Debug, Clone, PartialEq)]
pub struct Problem {
    pub message: String,
    pub severity: Severity,
    pub room: Option<usize>,
    pub item: Option<ItemId>,
    pub fix: Option<Fix>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    /// The map will break.
    Error,
    /// The map works, but probably not as intended.
    Warning,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Fix {
    AddSpawn,
    Renumber,
    RenameRoom,
    RemoveItem,
    AddDependency { name: String, version: String },
}

impl Fix {
    pub fn label(&self) -> &'static str {
        match self {
            Self::AddSpawn => t("Add spawn"),
            Self::Renumber => t("Renumber"),
            Self::RenameRoom => t("Rename"),
            Self::RemoveItem => t("Remove"),
            Self::AddDependency { .. } => t("Add dependency"),
        }
    }
}

/// What installed mods and plugins know, in the shape the checks need.
#[derive(Default)]
pub struct Known {
    /// Mods providing each object, for objects that are not from the game.
    pub origins: HashMap<(Layer, String), Vec<String>>,
    pub names: HashSet<(Layer, String)>,
}

impl Known {
    pub fn knows(&self, layer: Layer, name: &str) -> bool {
        self.names.is_empty() || self.names.contains(&(layer, name.to_string()))
    }
}

pub fn find(document: &Document, known: &Known, assets: Option<&CelesteAssets>) -> Vec<Problem> {
    let mut problems = Vec::new();
    for (room, level) in document.levels.iter().enumerate() {
        check_room(room, level, known, assets, &mut problems);
    }
    check_names(document, &mut problems);
    check_reach(document, &mut problems);
    problems.sort_by_key(|problem| (problem.severity, problem.room));
    problems
}

fn room_label(level: &Value) -> &str {
    level["name"].as_str().unwrap_or_default().trim_start_matches("lvl_")
}

fn check_room(
    room: usize,
    level: &Value,
    known: &Known,
    assets: Option<&CelesteAssets>,
    problems: &mut Vec<Problem>,
) {
    let name = room_label(level);
    let mut report = |severity, message: String, item, fix| {
        problems.push(Problem { message, severity, room: Some(room), item, fix });
    };
    let entities = children(child(level, "entities"));
    if !entities.iter().any(|entity| entity["__name"] == "player") {
        let message = say("{} has no spawn, entering it crashes the game", &[&name]);
        report(Severity::Error, message, None, Some(Fix::AddSpawn));
    }

    for layer in [Layer::Entities, Layer::Triggers] {
        let mut ids = HashSet::new();
        let mut duplicates = 0;
        for (index, item) in children(child(level, layer.element())).iter().enumerate() {
            let id = ItemId { layer, index };
            let object = item["__name"].as_str().unwrap_or_default();
            if item["id"].as_i64().is_some_and(|number| !ids.insert(number)) {
                duplicates += 1;
            }
            if !known.knows(layer, object) {
                let (severity, message) = match object.split_once('/') {
                    Some((owner, _)) => {
                        (Severity::Error, say("{0} in {1} needs the mod {2}", &[&object, &name, &owner]))
                    }
                    None => (Severity::Warning, say("{0} in {1} has no plugin", &[&object, &name])),
                };
                report(severity, message, Some(id), Some(Fix::RemoveItem));
            }
        }
        if duplicates > 0 {
            let message = say("{0} {1} in {2} share an identifier", &[&duplicates, &layer.label(), &name]);
            report(Severity::Warning, message, None, Some(Fix::Renumber));
        }
    }

    let Some(atlas) = assets.map(|a| &a.atlas) else { return };
    for layer in [Layer::FgDecals, Layer::BgDecals] {
        for (index, decal) in children(child(level, layer.element())).iter().enumerate() {
            let texture = decal["texture"].as_str().unwrap_or_default();
            if atlas.sprite(&decal_path(texture)).is_none() {
                let message = say("Decal {0} in {1} has no image", &[&texture, &name]);
                let id = ItemId { layer, index };
                report(Severity::Warning, message, Some(id), Some(Fix::RemoveItem));
            }
        }
    }
}

fn check_names(document: &Document, problems: &mut Vec<Problem>) {
    let mut seen = HashSet::new();
    for (room, level) in document.levels.iter().enumerate() {
        let name = room_label(level);
        if !seen.insert(name) {
            problems.push(Problem {
                message: say("Two rooms are named {}", &[&name]),
                severity: Severity::Error,
                room: Some(room),
                item: None,
                fix: Some(Fix::RenameRoom),
            });
        }
    }
}

/// Rooms that no other room touches can only be reached by teleporting.
fn check_reach(document: &Document, problems: &mut Vec<Problem>) {
    if document.levels.len() < 2 {
        return;
    }
    let all: Vec<Rect> = document.levels.iter().map(|level| rooms::bounds(level)).collect();
    for (room, bounds) in all.iter().enumerate() {
        let touched = all.iter().enumerate().any(|(other, b)| {
            other != room && rooms::overlap(*b, bounds.expand(0.5)) && !is_corner(*bounds, *b)
        });
        if !touched {
            problems.push(Problem {
                message: say("{} touches no other room", &[&room_label(&document.levels[room])]),
                severity: Severity::Warning,
                room: Some(room),
                item: None,
                fix: None,
            });
        }
    }
}

fn is_corner(a: Rect, b: Rect) -> bool {
    let shared_width = a.max.x.min(b.max.x) - a.min.x.max(b.min.x);
    let shared_height = a.max.y.min(b.max.y) - a.min.y.max(b.min.y);
    shared_width <= 0.0 && shared_height <= 0.0
}

/// Gives every object of the room an identifier of its own.
pub fn renumber(level: &mut Value) {
    let mut next = 0;
    for layer in [Layer::Entities, Layer::Triggers] {
        let count = children(child(level, layer.element())).len();
        for index in 0..count {
            if let Some(item) = item_mut(level, ItemId { layer, index }) {
                item["id"] = next.into();
                next += 1;
            }
        }
    }
}

/// Mods whose objects are used in the map.
pub fn used_mods(document: &Document, known: &Known) -> BTreeSet<String> {
    let mut used = BTreeSet::new();
    for level in &document.levels {
        for layer in [Layer::Entities, Layer::Triggers] {
            for item in children(child(level, layer.element())) {
                let name = item["__name"].as_str().unwrap_or_default().to_string();
                if let Some(mods) = known.origins.get(&(layer, name)) {
                    used.extend(mods.iter().cloned());
                }
            }
        }
    }
    used
}

/// Middle of the room, for a spawn that someone will then move.
pub fn spawn_position(level: &Value) -> (i64, i64) {
    let middle = |key| (number(level, key).unwrap_or(320.0) / 16.0).floor() as i64 * 8;
    (middle("width"), middle("height"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn document(levels: Value) -> Document {
        Document::new(json!({ "__children": [{ "__name": "levels", "__children": levels }] }))
    }

    fn room(name: &str, x: i32, entities: Value) -> Value {
        json!({
            "name": format!("lvl_{name}"), "x": x, "y": 0, "width": 320, "height": 184,
            "__children": [{ "__name": "entities", "__children": entities }],
        })
    }

    fn spawn() -> Value {
        json!({ "__name": "player", "id": 0 })
    }

    fn messages(document: &Document, known: &Known) -> Vec<String> {
        find(document, known, None).into_iter().map(|problem| problem.message).collect()
    }

    #[test]
    fn a_sound_map_has_no_problem() {
        let map = document(json!([room("a", 0, json!([spawn()])), room("b", 320, json!([spawn()]))]));
        assert!(messages(&map, &Known::default()).is_empty());
    }

    #[test]
    fn rooms_without_spawn_are_found() {
        let map = document(json!([room("a", 0, json!([]))]));
        let problems = find(&map, &Known::default(), None);
        assert_eq!(problems[0].fix, Some(Fix::AddSpawn));
        assert_eq!(problems[0].severity, Severity::Error);
    }

    #[test]
    fn isolated_and_homonymous_rooms_are_found() {
        let map = document(json!([
            room("a", 0, json!([spawn()])),
            room("b", 320, json!([spawn()])),
            room("a", 2000, json!([spawn()])),
        ]));
        let found = messages(&map, &Known::default());
        assert_eq!(found, ["Two rooms are named a", "a touches no other room"]);
    }

    #[test]
    fn unknown_objects_point_to_their_mod() {
        let map = document(json!([room("a", 0, json!([spawn(), { "__name": "Frost/Ice", "id": 1 }]))]));
        let names = HashSet::from([(Layer::Entities, "player".to_string())]);
        let found = messages(&map, &Known { names, ..Default::default() });
        assert_eq!(found, ["Frost/Ice in a needs the mod Frost"]);
    }

    #[test]
    fn shared_identifiers_are_renumbered() {
        let mut map = document(json!([room("a", 0, json!([spawn(), { "__name": "refill", "id": 0 }]))]));
        assert_eq!(find(&map, &Known::default(), None)[0].fix, Some(Fix::Renumber));
        renumber(map.level_mut(0).unwrap());
        assert!(messages(&map, &Known::default()).is_empty());
    }

    #[test]
    fn used_mods_are_listed_once() {
        let ice = json!({ "__name": "Frost/Ice" });
        let map = document(json!([room("a", 0, json!([ice, ice]))]));
        let origins = HashMap::from([(
            (Layer::Entities, "Frost/Ice".to_string()),
            vec!["FrostHelper".to_string()],
        )]);
        let known = Known { origins, ..Default::default() };
        assert_eq!(used_mods(&map, &known).into_iter().collect::<Vec<_>>(), ["FrostHelper"]);
    }
}
