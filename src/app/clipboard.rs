//! What is copied travels as text, so it can go from a map to another or to someone else.

use eframe::egui::{vec2, Vec2};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::map::document::number;
use crate::map::items::{item, shift_with_nodes, ItemId, Layer};

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Clipping {
    Objects(Vec<(String, Value)>),
    Room(Value),
}

impl Clipping {
    pub fn objects(level: &Value, ids: impl Iterator<Item = ItemId>) -> Option<Self> {
        let objects: Vec<_> = ids
            .filter_map(|id| Some((id.layer.element().to_string(), item(level, id)?.clone())))
            .collect();
        (!objects.is_empty()).then_some(Self::Objects(objects))
    }

    pub fn to_text(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    pub fn parse(text: &str) -> Option<Self> {
        serde_json::from_str(text).ok()
    }
}

/// Moves copied objects so that their top left corner is at `target`, in room pixels.
pub fn placed_at(objects: Vec<(String, Value)>, target: Vec2, grid: f32) -> Vec<(Layer, Value)> {
    let corner = objects.iter().fold(vec2(f32::MAX, f32::MAX), |corner, (_, item)| {
        corner.min(vec2(number(item, "x").unwrap_or(0.0), number(item, "y").unwrap_or(0.0)))
    });
    let snap = |v: f32| (v / grid).round() * grid;
    let offset = vec2(snap(target.x - corner.x), snap(target.y - corner.y));
    objects
        .into_iter()
        .filter_map(|(element, mut item)| {
            let layer = Layer::ALL.into_iter().find(|layer| layer.element() == element)?;
            shift_with_nodes(&mut item, offset);
            Some((layer, item))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn objects_keep_their_layout_when_pasted() {
        let level = json!({ "__children": [{ "__name": "entities", "__children": [
            { "__name": "refill", "x": 20, "y": 8 },
            { "__name": "zipMover", "x": 36, "y": 16, "__children": [{ "x": 44, "y": 16 }] },
        ]}]});
        let ids = (0..2).map(|index| ItemId { layer: Layer::Entities, index });
        let text = Clipping::objects(&level, ids).unwrap().to_text();

        let Some(Clipping::Objects(objects)) = Clipping::parse(&text) else { panic!() };
        let placed = placed_at(objects, vec2(101.0, 0.0), 8.0);
        assert_eq!(placed[0].1["x"], 100);
        assert_eq!(placed[1].1["x"], 116);
        assert_eq!(placed[1].1["__children"][0]["x"], 124);
    }

    #[test]
    fn foreign_text_is_ignored() {
        assert!(Clipping::parse("hello").is_none());
    }
}
