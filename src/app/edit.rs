//! Changes to the map asked for by the interface.

use eframe::egui::{vec2, Rect, Vec2};
use serde_json::Value;

use crate::app::catalog::Shape;
use crate::app::favorites::Favorite;
use crate::app::{CelesteMapEditor, Placing};
use crate::map::document::{children, number, Document};
use crate::map::items::{self, ItemId, Layer, Part};
use crate::map::rooms;
use crate::plugins::LuaArgument;
use crate::ui::tools::{transformed_decal, Tool};

impl CelesteMapEditor {
    pub fn edit<R>(&mut self, label: &str, change: impl FnOnce(&mut Document) -> R) -> Option<R> {
        if self.read_only() {
            return None;
        }
        let map = self.map.as_mut()?;
        Some(map.edit(label, self.assets.as_ref(), change))
    }

    /// Changes the room holding the selection.
    pub fn edit_selection<R>(
        &mut self,
        label: &str,
        change: impl FnOnce(&mut Value, &[Part]) -> R,
    ) -> Option<R> {
        if self.selection.is_empty() {
            return None;
        }
        let (room, parts) = (self.selection.room, self.selection.parts.clone());
        self.edit(label, |document| Some(change(document.level_mut(room)?, &parts)))?
    }

    pub fn commit(&mut self) {
        if let Some(map) = &mut self.map {
            map.commit(self.assets.as_ref());
        }
    }

    pub fn cancel_gesture(&mut self) {
        self.gesture = None;
        if let Some(map) = &mut self.map {
            map.cancel(self.assets.as_ref());
        }
    }

    pub fn undo(&mut self) {
        if self.read_only() {
            return;
        }
        if let Some(map) = &mut self.map {
            map.undo(self.assets.as_ref());
        }
        self.forget_missing();
    }

    pub fn redo(&mut self) {
        if self.read_only() {
            return;
        }
        if let Some(map) = &mut self.map {
            map.redo(self.assets.as_ref());
        }
        self.forget_missing();
    }

    /// Drops what no longer exists from the selection.
    pub fn forget_missing(&mut self) {
        let room_count = self.map.as_ref().map_or(0, |map| map.rooms.len());
        self.current_room = self.current_room.min(room_count.saturating_sub(1));
        let room = self.selection.room;
        let mut parts = std::mem::take(&mut self.selection.parts);
        parts.retain(|part| {
            let item = self.item(room, part.item);
            item.is_some_and(|item| part.node.is_none_or(|n| n < children(Some(item)).len()))
        });
        self.selection.parts = parts;
    }

    pub fn level(&self, room: usize) -> Option<&Value> {
        self.map.as_ref()?.document().levels.get(room).map(|level| &**level)
    }

    /// The room as it was when the gesture going on started.
    pub fn level_before_gesture(&self, room: usize) -> Option<Value> {
        Some((**self.map.as_ref()?.history.before()?.levels.get(room)?).clone())
    }

    pub fn item(&self, room: usize, id: ItemId) -> Option<&Value> {
        items::item(self.level(room)?, id)
    }

    pub fn selected_items(&self) -> Vec<(ItemId, &Value)> {
        let room = self.selection.room;
        self.selection.items().filter_map(|id| Some((id, self.item(room, id)?))).collect()
    }

    pub fn selected_objects(&self) -> Option<Vec<(Layer, Value)>> {
        let items = self.selected_items();
        let copies: Vec<_> = items.into_iter().map(|(id, v)| (id.layer, v.clone())).collect();
        (!copies.is_empty()).then_some(copies)
    }

    pub fn selected_item_rect(&self, part: Part) -> Option<(&Value, Rect)> {
        let room = self.selection.room;
        let rect = self.map.as_ref()?.rooms.get(room)?.part_rect(part, self.assets.as_ref())?;
        part.node.is_none().then_some((self.item(room, part.item)?, rect))
    }

    pub fn selectable_layers(&self) -> Vec<Layer> {
        let view = &self.view;
        [
            (Layer::Entities, view.entities),
            (Layer::Triggers, view.triggers),
            (Layer::FgDecals, view.fg_decals),
            (Layer::BgDecals, view.bg_decals),
        ]
        .into_iter()
        .filter_map(|(layer, visible)| visible.then_some(layer))
        .collect()
    }

    pub fn resizable_sides(&self, id: ItemId, item: &Value) -> [bool; 2] {
        let sized = [item["width"].is_number(), item["height"].is_number()];
        let plugins = self.assets.as_ref().and_then(|a| a.plugins.as_ref());
        match plugins.zip(id.layer.kind()) {
            Some((plugins, kind)) => {
                let allowed = plugins.resizable(kind, item);
                [sized[0] && allowed[0], sized[1] && allowed[1]]
            }
            None => sized,
        }
    }

    pub fn minimum_size(&self, id: ItemId, item: &Value) -> Vec2 {
        let plugins = self.assets.as_ref().and_then(|a| a.plugins.as_ref());
        let size = plugins.zip(id.layer.kind()).map(|(p, kind)| p.minimum_size(kind, item));
        size.map_or(Vec2::splat(8.0), |[width, height]| vec2(width, height))
    }

    pub fn replace_item(&mut self, label: &str, id: ItemId, new: Value) {
        if self.item(self.selection.room, id) == Some(&new) {
            return;
        }
        self.edit_selection(label, |level, _| {
            if let Some(item) = items::item_mut(level, id) {
                *item = new;
            }
        });
    }

    /// Sets an attribute on every selected object that has it. Typing counts as one step.
    pub fn set_attribute(&mut self, key: &str, value: Value) {
        let ids: Vec<ItemId> = self.selection.items().collect();
        let label = format!("Change {key}");
        if let Some(map) = &mut self.map {
            map.begin(&label);
            map.history.merge_with_previous();
        }
        self.edit_selection(&label, |level, _| {
            for id in ids {
                if let Some(item) = items::item_mut(level, id) {
                    item[key] = value.clone();
                }
            }
        });
        self.commit();
    }

    pub fn transformed(&self, id: ItemId, action: &str, argument: f64) -> Option<Value> {
        let item = self.item(self.selection.room, id)?;
        let Some(kind) = id.layer.kind() else {
            return Some(transformed_decal(item, action, argument));
        };
        let plugins = self.assets.as_ref()?.plugins.as_ref()?;
        let room = self.map.as_ref()?.rooms.get(self.selection.room)?;
        let room = room.objects(self.assets.as_ref()).plugin_room.as_ref()?;
        let arguments = match action {
            "flip" => [LuaArgument::Flag(argument == 0.0), LuaArgument::Flag(argument == 1.0)],
            _ => [LuaArgument::Number(argument), LuaArgument::Number(0.0)],
        };
        plugins.edit(room, kind, item, action, arguments)
    }

    /// Adds objects and selects them.
    pub fn add_objects(&mut self, label: &str, room: usize, objects: Vec<(Layer, Value)>) {
        let added = self.edit(label, |document| {
            let Some(level) = document.level_mut(room) else { return Vec::new() };
            objects.into_iter().map(|(layer, item)| items::add(level, layer, item)).collect()
        });
        let parts = added.unwrap_or_default().into_iter().map(|item| Part { item, node: None });
        self.selection.set(room, parts.collect());
        self.go_to_room(room);
        self.tool = Tool::Select;
    }

    /// Gets ready to place objects like this one, with its settings.
    pub fn place_copy_of(&mut self, layer: Layer, item: Value) {
        let shape = match (item["width"].is_number() || item["height"].is_number(), layer.kind()) {
            (true, Some(_)) => Shape::Rectangle,
            _ => Shape::Point,
        };
        let nodes = children(Some(&item)).len();
        let mut template = item;
        if let Some(fields) = template.as_object_mut() {
            fields.retain(|key, _| !["__children", "id", "originX", "originY"].contains(&&**key));
        }
        self.placing = Some(Placing {
            name: self.catalog.name_of(layer, &template),
            layer,
            shape: if nodes == 1 && shape == Shape::Point { Shape::Line } else { shape },
            nodes,
            item: template,
        });
        self.library_layer = layer;
        self.tool = Tool::Place;
    }

    pub fn place_entry(&mut self, index: usize) {
        let entry = &self.catalog.entries[index];
        let plugins = self.assets.as_ref().and_then(|a| a.plugins.as_ref());
        let nodes = plugins
            .zip(entry.layer.kind())
            .map_or(0, |(p, kind)| p.node_limits(kind, &entry.item).0.max(0) as usize);
        self.placing = Some(Placing {
            name: entry.name.clone(),
            layer: entry.layer,
            shape: entry.shape,
            nodes,
            item: entry.item.clone(),
        });
        self.tool = Tool::Place;
    }

    pub fn use_favorite(&mut self, slot: usize) {
        let Some(favorite) = self.favorites.get(slot).cloned() else { return };
        let layer = Layer::ALL.into_iter().find(|layer| layer.element() == favorite.layer);
        if let Some(layer) = layer {
            self.place_copy_of(layer, favorite.item);
        }
    }

    pub fn keep_favorite(&mut self, slot: usize) {
        let favorite = self.placing.as_ref().map(|placing| Favorite {
            name: placing.name.clone(),
            layer: placing.layer.element().to_string(),
            item: placing.item.clone(),
        });
        let saved = self.favorites.set(slot, favorite);
        self.report("Favorite not saved", saved);
    }

    pub fn add_room(&mut self, bounds: Rect) {
        let name = self.current_room().map(|room| room.name.clone()).unwrap_or_default();
        let added = self.edit("New room", |document| rooms::add(document, &name, bounds));
        self.show_room(added);
    }

    /// A copy next to the original, to try something else without losing it.
    pub fn duplicate_room(&mut self) {
        let room = self.current_room;
        let added = self.edit("Duplicate room", |document| {
            let mut copy = (**document.levels.get(room)?).clone();
            items::shift(&mut copy, rooms::spot_beside(document, room)?);
            Some(rooms::insert(document, copy))
        });
        self.show_room(added.flatten());
    }

    pub fn paste_room(&mut self, mut level: Value) {
        let Some(p) = self.pointer.or(self.last_pointer) else { return };
        let bounds = rooms::bounds(&level);
        let spot = rooms::snapped(Rect::from_min_size(p, bounds.size()));
        items::shift(&mut level, spot.min - bounds.min);
        let added = self.edit("Paste room", |document| rooms::insert(document, level));
        self.show_room(added);
    }

    fn show_room(&mut self, room: Option<usize>) {
        if let Some(room) = room {
            self.selection.clear();
            self.go_to_room(room);
            self.reveal_requested = true;
        }
    }

    pub fn delete_room(&mut self) {
        let room = self.current_room;
        self.edit("Delete room", |document| {
            if room < document.levels.len() {
                document.levels.remove(room);
            }
        });
        self.selection.clear();
        self.forget_missing();
    }

    pub fn set_room_attribute(&mut self, key: &str, value: Value) {
        let room = self.current_room;
        let label = format!("Change room {key}");
        if let Some(map) = &mut self.map {
            map.begin(&label);
            map.history.merge_with_previous();
        }
        self.edit(&label, |document| {
            let Some(level) = document.level_mut(room) else { return };
            let mut bounds = rooms::bounds(level);
            let length = value.as_f64().unwrap_or_default() as f32;
            match key {
                "width" | "height" => {
                    let size = match key {
                        "width" => vec2(length, bounds.height()),
                        _ => vec2(bounds.width(), length),
                    };
                    bounds.set_width(size.x.max(rooms::MINIMUM_SIZE.x));
                    bounds.set_height(size.y.max(rooms::MINIMUM_SIZE.y));
                    bounds = Rect::from_min_size(
                        vec2(number(level, "x").unwrap_or(0.0), number(level, "y").unwrap_or(0.0))
                            .to_pos2(),
                        bounds.size(),
                    );
                    rooms::set_bounds(level, bounds);
                }
                _ => level[key] = value,
            }
        });
        self.commit();
    }
}
