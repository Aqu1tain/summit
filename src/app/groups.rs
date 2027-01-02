//! Groups of objects, kept in maps the way Lönn does: a number on each object.
//! Names are not part of the map, so they stay on this computer.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::PathBuf;

use serde_json::{Map, Value};

use crate::language::say;
use crate::app::CelesteMapEditor;
use crate::map::document::{child, children, Document};
use crate::map::items::{self, ItemId, Layer, Part};

pub const ATTRIBUTE: &str = "_editorLayer";

#[derive(Default)]
pub struct Groups {
    pub hidden: BTreeSet<i64>,
    /// Where new objects go.
    pub active: Option<i64>,
    names: BTreeMap<String, BTreeMap<i64, String>>,
    file: Option<PathBuf>,
    counted: Option<(Document, BTreeMap<i64, usize>)>,
}

/// The group of an object, 0 being none.
pub fn of(item: &Value) -> i64 {
    item[ATTRIBUTE].as_i64().unwrap_or(0)
}

pub fn put(item: &mut Value, group: i64) {
    match group {
        0 => drop(item.as_object_mut().and_then(|fields: &mut Map<_, _>| fields.remove(ATTRIBUTE))),
        group => item[ATTRIBUTE] = group.into(),
    }
}

impl Groups {
    pub fn load(file: PathBuf) -> Self {
        let names = fs::read_to_string(&file).ok().and_then(|json| serde_json::from_str(&json).ok());
        Self { names: names.unwrap_or_default(), file: Some(file), ..Self::default() }
    }

    fn save(&self) -> io::Result<()> {
        let Some(file) = &self.file else { return Ok(()) };
        if let Some(folder) = file.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::write(file, serde_json::to_string_pretty(&self.names)?)
    }

    /// Starts over for another map.
    pub fn leave_map(&mut self) {
        self.hidden.clear();
        self.active = None;
    }
}

fn count(document: &Document) -> BTreeMap<i64, usize> {
    let mut groups = BTreeMap::new();
    let layers = document.levels.iter().flat_map(|level| {
        Layer::ALL.into_iter().flat_map(|layer| children(child(level, layer.element())))
    });
    for group in layers.map(of).filter(|group| *group != 0) {
        *groups.entry(group).or_default() += 1;
    }
    groups
}

impl CelesteMapEditor {
    /// Groups of the map, with how many objects each has.
    pub fn groups_of_map(&mut self) -> BTreeMap<i64, usize> {
        let Some(document) = self.map.as_ref().map(|map| map.document()) else {
            return BTreeMap::new();
        };
        let known = self.groups.counted.as_ref().filter(|(counted, _)| counted.is_same(document));
        let mut groups = match known {
            Some((_, groups)) => groups.clone(),
            None => {
                let groups = count(document);
                self.groups.counted = Some((document.clone(), groups.clone()));
                groups
            }
        };
        if let Some(active) = self.groups.active {
            groups.entry(active).or_default();
        }
        groups
    }

    fn map_key(&self) -> String {
        self.map.as_ref().map(|map| map.path.display().to_string()).unwrap_or_default()
    }

    pub fn group_name(&self, group: i64) -> String {
        let named = self.groups.names.get(&self.map_key()).and_then(|names| names.get(&group));
        named.cloned().unwrap_or_else(|| say("Group {}", &[&group]))
    }

    pub fn name_group(&mut self, group: i64, name: &str) {
        let names = self.groups.names.entry(self.map_key()).or_default();
        match name.trim() {
            "" => drop(names.remove(&group)),
            name => drop(names.insert(group, name.to_string())),
        }
        let saved = self.groups.save();
        self.report("Group name not saved", saved);
    }

    /// Puts the selected objects in a group of their own.
    pub fn group_selection(&mut self) {
        let group = self.groups_of_map().keys().max().copied().unwrap_or(0).max(0) + 1;
        self.move_to_group("Group", group);
    }

    pub fn ungroup_selection(&mut self) {
        self.move_to_group("Ungroup", 0);
    }

    fn move_to_group(&mut self, label: &str, group: i64) {
        let ids: Vec<ItemId> = self.selection.parts.iter().map(|part| part.item).collect();
        self.edit_selection(label, |level, _| {
            for id in ids {
                if let Some(item) = items::item_mut(level, id) {
                    put(item, group);
                }
            }
        });
    }

    pub fn show_group(&mut self, group: i64, shown: bool) {
        match shown {
            true => drop(self.groups.hidden.remove(&group)),
            false => drop(self.groups.hidden.insert(group)),
        }
        self.forget_missing();
    }

    /// Selects a group where the user is, or goes to the first room that has some of it.
    pub fn select_group(&mut self, group: i64) {
        let in_room = |level: &Value| -> Vec<Part> {
            let found = Layer::ALL.into_iter().flat_map(|layer| {
                let items = children(child(level, layer.element())).iter().enumerate();
                items.filter(|(_, item)| of(item) == group).map(move |(index, _)| ItemId { layer, index })
            });
            found.map(|item| Part { item, node: None }).collect()
        };
        let Some(map) = &self.map else { return };
        let levels = &map.document().levels;
        let here = std::iter::once(self.current_room).chain(0..levels.len());
        let found = here
            .filter_map(|room| Some((room, in_room(levels.get(room)?))))
            .find(|(_, parts)| !parts.is_empty());
        let Some((room, parts)) = found else { return };
        self.groups.hidden.remove(&group);
        self.focus_requested |= room != self.current_room;
        self.go_to_room(room);
        self.selection.set(room, parts);
        self.tool = crate::ui::tools::Tool::Select;
    }

    pub fn dissolve_group(&mut self, group: i64) {
        self.edit("Dissolve group", |document| {
            for room in 0..document.levels.len() {
                let concerned = Layer::ALL.iter().any(|layer| {
                    let items = children(child(&document.levels[room], layer.element()));
                    items.iter().any(|item| of(item) == group)
                });
                let Some(level) = document.level_mut(room).filter(|_| concerned) else { continue };
                for layer in Layer::ALL {
                    let Some(items) = crate::map::document::child_mut(level, layer.element()) else { continue };
                    for item in items.get_mut("__children").and_then(Value::as_array_mut).into_iter().flatten() {
                        if of(item) == group {
                            put(item, 0);
                        }
                    }
                }
            }
        });
        self.groups.hidden.remove(&group);
        self.groups.active = self.groups.active.filter(|active| *active != group);
    }
}
