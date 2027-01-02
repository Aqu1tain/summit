use std::cmp::Ordering;
use std::sync::Arc;

use serde_json::{json, Value};

const HISTORY_LIMIT: usize = 500;

/// The content of a map. Rooms are shared between copies, which makes a copy cheap enough
/// to keep one per change.
#[derive(Clone)]
pub struct Document {
    /// Everything but the rooms.
    pub root: Arc<Value>,
    pub levels: Vec<Arc<Value>>,
}

impl Document {
    pub fn new(mut map: Value) -> Self {
        let levels = child_mut(&mut map, "levels")
            .and_then(|levels| levels.get_mut("__children")?.as_array_mut())
            .map(std::mem::take)
            .unwrap_or_default();
        Self { root: Arc::new(map), levels: levels.into_iter().map(Arc::new).collect() }
    }

    pub fn empty(package: &str) -> Self {
        Self::new(json!({
            "__name": "Map", "package": package,
            "__children": [
                { "__name": "levels" },
                { "__name": "Style", "__children": [
                    { "__name": "Foregrounds" }, { "__name": "Backgrounds" },
                ]},
                { "__name": "Filler" },
            ],
        }))
    }

    pub fn to_value(&self) -> Value {
        let mut map = (*self.root).clone();
        let levels: Vec<Value> = self.levels.iter().map(|level| (**level).clone()).collect();
        child_or_insert(&mut map, "levels")["__children"] = levels.into();
        map
    }

    pub fn level_mut(&mut self, room: usize) -> Option<&mut Value> {
        self.levels.get_mut(room).map(Arc::make_mut)
    }

    pub fn root_mut(&mut self) -> &mut Value {
        Arc::make_mut(&mut self.root)
    }

    /// Whether both share the very same content.
    pub fn is_same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.root, &other.root)
            && self.levels.len() == other.levels.len()
            && self.levels.iter().zip(&other.levels).all(|(a, b)| Arc::ptr_eq(a, b))
    }
}

/// Past and undone versions of a document.
#[derive(Default)]
pub struct History {
    past: Vec<Version>,
    future: Vec<Version>,
    open: Option<Version>,
}

pub struct Version {
    pub label: String,
    pub document: Document,
}

impl History {
    /// Groups every change until `commit` into a single step.
    pub fn begin(&mut self, label: &str, document: &Document) {
        if self.open.is_none() {
            self.open = Some(Version { label: label.to_string(), document: document.clone() });
        }
    }

    /// The document as it was at `begin`.
    pub fn before(&self) -> Option<&Document> {
        self.open.as_ref().map(|version| &version.document)
    }

    /// Joins the step being recorded with the previous one when both have the same label.
    pub fn merge_with_previous(&mut self) {
        let same = self.open.as_ref().map(|v| &v.label) == self.past.last().map(|v| &v.label);
        if same && self.future.is_empty() {
            self.open = self.past.pop();
        }
    }

    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// Returns whether something changed since `begin`.
    pub fn commit(&mut self, document: &Document) -> bool {
        let Some(version) = self.open.take() else { return false };
        if version.document.is_same(document) {
            return false;
        }
        self.past.push(version);
        self.future.clear();
        if self.past.len() > HISTORY_LIMIT {
            self.past.remove(0);
        }
        true
    }

    /// Drops the changes made since `begin`.
    pub fn cancel(&mut self) -> Option<Document> {
        Some(self.open.take()?.document)
    }

    pub fn undo(&mut self, current: &Document) -> Option<Document> {
        Self::step(&mut self.past, &mut self.future, current)
    }

    pub fn redo(&mut self, current: &Document) -> Option<Document> {
        Self::step(&mut self.future, &mut self.past, current)
    }

    fn step(from: &mut Vec<Version>, to: &mut Vec<Version>, current: &Document) -> Option<Document> {
        let Version { label, document } = from.pop()?;
        to.push(Version { label, document: current.clone() });
        Some(document)
    }

    /// What was done, undone changes included, from first to last.
    pub fn steps(&self) -> impl Iterator<Item = &str> {
        self.past.iter().chain(self.future.iter().rev()).map(|version| version.label.as_str())
    }

    /// The document once this many changes were made.
    pub fn state<'a>(&'a self, step: usize, current: &'a Document) -> Option<&'a Document> {
        let made = self.past.len();
        match step.cmp(&made) {
            Ordering::Less => Some(&self.past[step].document),
            Ordering::Equal => Some(current),
            Ordering::Greater => self.future.iter().rev().nth(step - made - 1).map(|v| &v.document),
        }
    }

    /// Undoes or redoes until this many changes are left.
    pub fn go_to(&mut self, step: usize, current: &Document) -> Option<Document> {
        let mut reached = None;
        while self.past.len() != step {
            let from = reached.as_ref().unwrap_or(current);
            let next = if self.past.len() > step { self.undo(from) } else { self.redo(from) };
            reached = Some(next?);
        }
        reached
    }

    pub fn past(&self) -> &[Version] {
        &self.past
    }

    pub fn undo_label(&self) -> Option<&str> {
        self.past.last().map(|version| version.label.as_str())
    }

    pub fn redo_label(&self) -> Option<&str> {
        self.future.last().map(|version| version.label.as_str())
    }
}

pub fn child<'a>(element: &'a Value, name: &str) -> Option<&'a Value> {
    children(Some(element)).iter().find(|c| c["__name"] == name)
}

pub fn child_mut<'a>(element: &'a mut Value, name: &str) -> Option<&'a mut Value> {
    element.get_mut("__children")?.as_array_mut()?.iter_mut().find(|c| c["__name"] == name)
}

pub fn child_or_insert<'a>(element: &'a mut Value, name: &str) -> &'a mut Value {
    if !element["__children"].is_array() {
        element["__children"] = json!([]);
    }
    let children = element["__children"].as_array_mut().unwrap();
    let index = children.iter().position(|c| c["__name"] == name).unwrap_or_else(|| {
        children.push(json!({ "__name": name }));
        children.len() - 1
    });
    &mut children[index]
}

pub fn children(element: Option<&Value>) -> &[Value] {
    element.and_then(|e| e["__children"].as_array()).map_or(&[], Vec::as_slice)
}

pub fn children_mut(element: &mut Value) -> &mut Vec<Value> {
    if !element["__children"].is_array() {
        element["__children"] = json!([]);
    }
    element["__children"].as_array_mut().unwrap()
}

pub fn number(element: &Value, key: &str) -> Option<f32> {
    element.get(key)?.as_f64().map(|n| n as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn document() -> Document {
        Document::new(json!({ "__name": "Map", "__children": [
            { "__name": "Filler" },
            { "__name": "levels", "__children": [{ "name": "a" }, { "name": "b" }] },
        ]}))
    }

    #[test]
    fn rooms_are_put_back_where_they_were() {
        let value = document().to_value();
        assert_eq!(value["__children"][1]["__children"][1]["name"], "b");
        assert_eq!(Document::new(value.clone()).to_value(), value);
    }

    #[test]
    fn undo_and_redo_walk_through_changes() {
        let mut history = History::default();
        let mut current = document();
        let original = current.clone();

        history.begin("Rename", &current);
        current.level_mut(0).unwrap()["name"] = "z".into();
        assert!(history.commit(&current));
        assert!(Arc::ptr_eq(&current.levels[1], &original.levels[1]), "untouched rooms are shared");

        let changed = current.clone();
        current = history.undo(&current).unwrap();
        assert!(current.is_same(&original));
        current = history.redo(&current).unwrap();
        assert!(current.is_same(&changed));
        assert!(history.redo(&current).is_none());
    }

    #[test]
    fn every_state_can_be_looked_at() {
        let mut history = History::default();
        let mut current = document();
        let states: Vec<Document> = (0..4)
            .map(|step| {
                if step > 0 {
                    history.begin("Change", &current);
                    current.root_mut()["step"] = step.into();
                    history.commit(&current);
                }
                current.clone()
            })
            .collect();
        for made in [3, 1] {
            current = history.go_to(made, &current).unwrap_or(current);
            for (step, state) in states.iter().enumerate() {
                assert!(history.state(step, &current).unwrap().is_same(state), "{step} of {made}");
            }
            assert!(history.state(4, &current).is_none());
        }
    }

    #[test]
    fn steps_without_change_are_not_recorded() {
        let mut history = History::default();
        let current = document();
        history.begin("Nothing", &current);
        assert!(!history.commit(&current));
        assert!(history.undo_label().is_none());
    }

    #[test]
    fn cancelling_returns_the_version_before() {
        let mut history = History::default();
        let mut current = document();
        let original = current.clone();
        history.begin("Move", &current);
        current.levels.clear();
        assert!(history.cancel().unwrap().is_same(&original));
    }

    #[test]
    fn any_step_can_be_reached() {
        let mut history = History::default();
        let mut document = Document::empty("");
        for label in ["a", "b", "c"] {
            history.begin(label, &document);
            document = Document::empty(label);
            history.commit(&document);
        }
        let first = history.go_to(1, &document).unwrap();
        assert!(first.root["package"] == "a");
        assert_eq!(history.steps().collect::<Vec<_>>(), ["a", "b", "c"]);
        let last = history.go_to(3, &first).unwrap();
        assert!(last.root["package"] == "c");
        assert!(history.go_to(3, &last).is_none());
    }
}
