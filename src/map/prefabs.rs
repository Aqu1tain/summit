//! Groups of objects used several times, whose copies can be updated together.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::map::document::{child, children, number, Document};
use crate::map::items::{corner_of, item_mut, shift_with_nodes, ItemId, Layer};

const PREFAB: &str = "summitPrefab";
const COPY: &str = "summitCopy";
const PART: &str = "summitPart";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Prefab {
    pub name: String,
    /// Layer and content of each object, from the top left corner of the group.
    pub objects: Vec<(String, Value)>,
}

impl Prefab {
    pub fn new(name: &str, mut objects: Vec<(Layer, Value)>) -> Self {
        let corner = corner_of(objects.iter().map(|(_, item)| item));
        for (_, item) in &mut objects {
            shift_with_nodes(item, -corner);
            if let Some(fields) = item.as_object_mut() {
                fields.retain(|key, _| ![PREFAB, COPY, PART, "id"].contains(&key.as_str()));
            }
        }
        let objects =
            objects.into_iter().map(|(layer, item)| (layer.element().to_string(), item)).collect();
        Self { name: name.to_string(), objects }
    }

    /// Objects of a new copy, which remember where they come from.
    pub fn instantiate(&self, copy: u64) -> Vec<(String, Value)> {
        let mark = |(part, (layer, item)): (usize, &(String, Value))| {
            let mut item = item.clone();
            item[PREFAB] = self.name.clone().into();
            item[COPY] = copy.to_string().into();
            item[PART] = part.into();
            (layer.clone(), item)
        };
        self.objects.iter().enumerate().map(mark).collect()
    }

    pub fn save(&self, folder: &Path) -> io::Result<()> {
        fs::create_dir_all(folder)?;
        fs::write(folder.join(format!("{}.json", self.name)), serde_json::to_string_pretty(self)?)
    }
}

pub fn load_all(folder: &Path) -> BTreeMap<String, Prefab> {
    fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(|entry| fs::read_to_string(entry.ok()?.path()).ok())
        .filter_map(|json| serde_json::from_str::<Prefab>(&json).ok())
        .map(|prefab| (prefab.name.clone(), prefab))
        .collect()
}

/// Prefab and copy an object belongs to.
pub fn origin(item: &Value) -> Option<(String, String)> {
    Some((item[PREFAB].as_str()?.to_string(), item[COPY].as_str()?.to_string()))
}

/// Objects of a copy, in the order of the prefab.
pub fn objects_of(level: &Value, copy: &str) -> Vec<(Layer, Value)> {
    let mut found: Vec<(i64, Layer, Value)> = Layer::ALL
        .into_iter()
        .flat_map(|layer| {
            let items = children(child(level, layer.element())).iter();
            items.filter(|item| item[COPY] == copy).map(move |item| {
                (item[PART].as_i64().unwrap_or_default(), layer, item.clone())
            })
        })
        .collect();
    found.sort_by_key(|(part, ..)| *part);
    found.into_iter().map(|(_, layer, item)| (layer, item)).collect()
}

/// Brings every copy up to date with `new`. What was changed by hand on a copy stays.
pub fn update_copies(document: &mut Document, old: &Prefab, new: &Prefab) -> usize {
    let mut updated = 0;
    for room in 0..document.levels.len() {
        let parts: Vec<(ItemId, usize)> = Layer::ALL
            .into_iter()
            .flat_map(|layer| {
                let items = children(child(&document.levels[room], layer.element()));
                let ours = items.iter().enumerate().filter(|(_, item)| item[PREFAB] == *old.name);
                ours.filter_map(|(index, item)| {
                    Some((ItemId { layer, index }, item[PART].as_u64()? as usize))
                })
                .collect::<Vec<_>>()
            })
            .collect();
        if parts.is_empty() {
            continue;
        }
        let Some(level) = document.level_mut(room) else { continue };
        for (id, part) in parts {
            let (Some((_, before)), Some((_, after))) = (old.objects.get(part), new.objects.get(part))
            else {
                continue;
            };
            if let Some(item) = item_mut(level, id) {
                merge(item, before, after);
                updated += 1;
            }
        }
    }
    updated
}

fn merge(item: &mut Value, before: &Value, after: &Value) {
    let Some(fields) = after.as_object() else { return };
    for (key, value) in fields {
        if key == "x" || key == "y" {
            let moved = number(after, key).unwrap_or(0.0) - number(before, key).unwrap_or(0.0);
            let position = number(item, key).unwrap_or(0.0) + moved;
            item[key] = crate::map::items::tidy_number(position);
            continue;
        }
        let untouched = item[key] == before[key];
        if untouched && key != "__children" {
            item[key] = value.clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::items::{add, item};
    use serde_json::json;

    fn prefab(color: &str, x: i32) -> Prefab {
        let refill = json!({ "__name": "refill", "id": 3, "x": 40, "y": 8, "color": color });
        let spring = json!({ "__name": "spring", "id": 4, "x": 40 + x, "y": 16 });
        Prefab::new("gate", vec![(Layer::Entities, refill), (Layer::Entities, spring)])
    }

    #[test]
    fn copies_follow_their_prefab_but_keep_local_changes() {
        let mut document = Document::empty("a");
        document.levels.push(std::sync::Arc::new(json!({ "__children": [] })));
        let old = prefab("red", 8);
        let level = document.level_mut(0).unwrap();
        for copy in 0..2 {
            for (_, mut object) in old.instantiate(copy) {
                shift_with_nodes(&mut object, eframe::egui::vec2(100.0 * copy as f32, 0.0));
                add(level, Layer::Entities, object);
            }
        }
        item_mut(level, ItemId { layer: Layer::Entities, index: 2 }).unwrap()["color"] = "pink".into();

        assert_eq!(update_copies(&mut document, &old, &prefab("blue", 24)), 4);
        let at = |index| item(&document.levels[0], ItemId { layer: Layer::Entities, index }).unwrap();
        assert_eq!(at(0)["color"], "blue");
        assert_eq!(at(2)["color"], "pink");
        assert_eq!(at(3)["x"], 124);
    }

    #[test]
    fn a_copy_can_become_the_new_model() {
        let level = json!({ "__children": [{ "__name": "entities", "__children":
            prefab("red", 8).instantiate(7).into_iter().map(|(_, item)| item).collect::<Vec<_>>() }]});
        let first = children(child(&level, "entities"))[0].clone();
        assert_eq!(origin(&first), Some(("gate".into(), "7".into())));
        assert_eq!(Prefab::new("gate", objects_of(&level, "7")), prefab("red", 8));
    }
}
