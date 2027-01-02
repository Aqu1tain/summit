//! What a room is made of, one line per kind of object.

use std::cell::OnceCell;
use std::rc::Rc;
use std::sync::Arc;

use serde_json::Value;

use crate::app::CelesteMapEditor;
use crate::data::celeste_atlas::Image;
use crate::map::document::{child, children};
use crate::map::items::{ItemId, Layer, Part};

pub struct Kind {
    pub layer: Layer,
    pub name: String,
    pub parts: Vec<Part>,
    example: Value,
    picture: OnceCell<Vec<Image>>,
}

#[derive(Default)]
pub struct Contents {
    level: Option<Arc<Value>>,
    kinds: Rc<Vec<Kind>>,
}

impl CelesteMapEditor {
    pub fn contents_of_room(&mut self) -> Rc<Vec<Kind>> {
        let level = self.map.as_ref().and_then(|map| map.document().levels.get(self.current_room));
        let Some(level) = level else { return Rc::default() };
        let known = self.contents.level.as_ref().is_some_and(|known| Arc::ptr_eq(known, level));
        if !known {
            let kinds = Rc::new(list(level, |layer, item| self.catalog.name_of(layer, item)));
            self.contents = Contents { level: Some(level.clone()), kinds };
        }
        self.contents.kinds.clone()
    }

    /// Drawn once, as the first one of the room looks. Nothing when there is no time for it.
    pub fn picture_of<'a>(&self, kind: &'a Kind, in_time: bool) -> Option<&'a [Image]> {
        let assets = self.assets.as_ref()?;
        if kind.picture.get().is_none() && !in_time {
            return None;
        }
        Some(kind.picture.get_or_init(|| self.catalog.draw(kind.layer, &kind.example, assets)))
    }
}

fn list(level: &Value, name_of: impl Fn(Layer, &Value) -> String) -> Vec<Kind> {
    let mut kinds: Vec<Kind> = Vec::new();
    for layer in Layer::ALL {
        let key = if layer.kind().is_some() { "__name" } else { "texture" };
        let first = kinds.len();
        for (index, item) in children(child(level, layer.element())).iter().enumerate() {
            let part = Part { item: ItemId { layer, index }, node: None };
            match kinds[first..].iter_mut().find(|kind| kind.example[key] == item[key]) {
                Some(kind) => kind.parts.push(part),
                None => kinds.push(Kind {
                    layer,
                    name: name_of(layer, item),
                    parts: vec![part],
                    example: item.clone(),
                    picture: OnceCell::new(),
                }),
            }
        }
        kinds[first..].sort_by(|a, b| a.name.cmp(&b.name));
    }
    kinds
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn objects_alike_share_a_line() {
        let level = json!({ "__children": [
            { "__name": "entities", "__children": [
                { "__name": "spring" }, { "__name": "refill" }, { "__name": "spring" },
            ]},
            { "__name": "fgdecals", "__children": [{ "__name": "decal", "texture": "a.png" }] },
        ]});
        let name = |_: Layer, item: &Value| item["__name"].as_str().unwrap().to_string();
        let kinds = list(&level, name);
        let shown: Vec<_> = kinds.iter().map(|kind| (kind.name.as_str(), kind.parts.len())).collect();
        assert_eq!(shown, [("refill", 1), ("spring", 2), ("decal", 1)]);
    }
}
