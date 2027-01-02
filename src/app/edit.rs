//! Changes to the map asked for by the interface.

use eframe::egui::{vec2, Rect, Vec2};
use serde_json::{json, Value};

use crate::language::say;
use crate::app::families::Family;
use crate::app::catalog::Shape;
use crate::app::favorites::Favorite;
use crate::app::groups;
use crate::app::{CelesteMapEditor, Placing};
use crate::data::assets::CelesteAssets;
use crate::map::document::{children, number, Document};
use crate::map::file::MapFile;
use crate::map::items::{self, ItemId, Layer, Part, TileLayer};
use crate::map::room::TILE_PX;
use crate::map::rooms;
use crate::plugins::LuaArgument;
use crate::ui::tools::{transformed_decal, Tool};

/// Objects remembered as used lately, for both layers.
const KEPT_PLACED: usize = 24;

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
        self.travel(MapFile::undo);
    }

    pub fn redo(&mut self) {
        self.travel(MapFile::redo);
    }

    /// Goes back or forward to when this many changes had been made.
    pub fn go_to_step(&mut self, step: usize) {
        self.travel(|map, assets| map.go_to(step, assets));
    }

    fn travel(&mut self, travel: impl FnOnce(&mut MapFile, Option<&CelesteAssets>)) {
        if self.read_only() {
            return;
        }
        let tiles = |editor: &Self| {
            let settings = editor.map_settings();
            ["ForegroundTiles", "BackgroundTiles"].map(|key| settings[key].clone())
        };
        let tiles_before = tiles(self);
        let Some(map) = &mut self.map else { return };
        let before = map.document().levels.clone();
        travel(map, self.assets.as_ref());
        if tiles(self) != tiles_before {
            self.reload_tilesets();
        }
        self.forget_missing();
        self.show_changes(&before);
    }

    /// Drops what no longer exists from the selection.
    pub fn forget_missing(&mut self) {
        let room_count = self.map.as_ref().map_or(0, |map| map.rooms.len());
        self.current_room = self.current_room.min(room_count.saturating_sub(1));
        let room = self.selection.room;
        let mut parts = std::mem::take(&mut self.selection.parts);
        let hidden = self.groups.hidden.clone();
        self.chosen_rooms.retain(|room| *room < room_count);
        parts.retain(|part| {
            let item = self.item(room, part.item).filter(|item| !hidden.contains(&groups::of(item)));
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
        let label = say("Change {}", &[&key]);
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
        let assets = self.assets.as_ref()?;
        let plugins = assets.plugins.as_ref()?;
        let room = self.map.as_ref()?.rooms.get(self.selection.room)?.for_plugins(assets)?;
        let arguments = match action {
            "flip" => [LuaArgument::Flag(argument == 0.0), LuaArgument::Flag(argument == 1.0)],
            _ => [LuaArgument::Number(argument), LuaArgument::Number(0.0)],
        };
        plugins.edit(room, kind, item, action, arguments)
    }

    /// Adds objects and selects them.
    pub fn add_objects(&mut self, label: &str, room: usize, objects: Vec<(Layer, Value)>) {
        let group = self.groups.active;
        let objects = objects.into_iter().map(|(layer, mut item)| {
            if let Some(group) = group {
                groups::put(&mut item, group);
            }
            (layer, item)
        });
        let added = self.edit(label, |document| {
            let Some(level) = document.level_mut(room) else { return Vec::new() };
            objects.map(|(layer, item)| items::add(level, layer, item)).collect()
        });
        let parts = added.unwrap_or_default().into_iter().map(|item| Part { item, node: None });
        self.selection.set(room, parts.collect());
        self.go_to_room(room);
        self.tool = Tool::Select;
    }

    /// Where the selected objects are on the map, when they are whole.
    pub fn selection_rect(&self) -> Option<Rect> {
        let room = self.map.as_ref()?.rooms.get(self.selection.room)?;
        let parts = &self.selection.parts;
        if parts.iter().any(|part| part.node.is_some()) {
            return None;
        }
        parts.iter().filter_map(|part| room.part_rect(*part, self.assets.as_ref())).reduce(Rect::union)
    }

    /// The room the selected objects are over, when it is not their own.
    pub fn room_under_selection(&self) -> Option<usize> {
        let center = self.selection_rect()?.center();
        let rooms = &self.map.as_ref()?.rooms;
        let hidden = self.read_only() || !self.view.all_rooms;
        if hidden || rooms.get(self.selection.room)?.contains(center) {
            return None;
        }
        rooms.iter().position(|room| room.contains(center))
    }

    /// Gives the selected objects to another room, without moving them on the map.
    pub fn move_to_room(&mut self, target: usize) {
        let origin = |room: usize| Some(self.map.as_ref()?.rooms.get(room)?.bounds.min);
        let source = self.selection.room;
        let Some((from, to)) = origin(source).zip(origin(target)) else { return };
        let Some(mut objects) = self.selected_objects() else { return };
        objects.iter_mut().for_each(|(_, item)| items::shift_with_nodes(item, from - to));
        let parts = self.selection.parts.clone();
        let added = self.edit("Change room", |document| {
            items::remove(document.level_mut(source)?, &parts);
            let level = document.level_mut(target)?;
            Some(objects.into_iter().map(|(layer, item)| items::add(level, layer, item)).collect::<Vec<_>>())
        });
        let parts = added.flatten().unwrap_or_default().into_iter().map(|item| Part { item, node: None });
        self.selection.set(target, parts.collect());
        self.go_to_room(target);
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

    pub fn is_placing(&self, index: usize) -> bool {
        let entry = &self.catalog.entries[index];
        self.placing.as_ref().is_some_and(|placing| {
            placing.layer == entry.layer && placing.name == entry.name
        })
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

    /// Changes the direction or the look of what is being placed. What was set by hand is kept.
    pub fn place_variant(&mut self, index: usize) {
        let usual = self.placing_entry().map(|entry| self.catalog.entries[entry].item.clone());
        let before = self.placing.take().zip(usual);
        self.place_entry(index);
        let Some(((old, usual), placing)) = before.zip(self.placing.as_mut()) else { return };
        for (key, value) in old.item.as_object().into_iter().flatten() {
            if usual[key] != *value && !placing.item[key].is_null() {
                placing.item[key] = value.clone();
            }
        }
    }

    pub fn placing_entry(&self) -> Option<usize> {
        let placing = self.placing.as_ref()?;
        self.catalog.named(placing.layer, &placing.name)
    }

    pub fn placing_family(&self) -> Option<&Family> {
        self.catalog.family_of(self.placing_entry()?)
    }

    fn placed_families(&self, layer: Layer) -> impl Iterator<Item = (usize, &Family)> {
        let of_layer = self.placed.iter().filter(move |(element, _)| element == layer.element());
        let entries = of_layer.filter_map(move |(_, name)| self.catalog.named(layer, name));
        entries.filter_map(|entry| Some((entry, self.catalog.family_of(entry)?)))
    }

    pub fn recent_families(&self, layer: Layer) -> impl Iterator<Item = &Family> {
        self.placed_families(layer).map(|(_, family)| family)
    }

    /// The variant being placed, or else the last one used.
    pub fn variant_of(&self, family: &Family) -> usize {
        let placing = self.placing_entry().filter(|entry| family.entries.contains(entry));
        let used = || self.placed_families(family.layer).find(|(entry, _)| family.entries.contains(entry));
        placing.or_else(|| Some(used()?.0)).unwrap_or(family.usual)
    }

    /// Puts an object among those used lately, where it was if it is already there.
    pub fn remember_placed(&mut self) {
        let Some(placing) = &self.placing else { return };
        let now = (placing.layer.element().to_string(), placing.name.clone());
        let Some(family) = self.placing_family() else { return };
        let same = |(element, name): &(String, String)| {
            *element == now.0 && self.catalog.named(family.layer, name).is_some_and(|e| family.entries.contains(&e))
        };
        match self.placed.iter().position(same) {
            Some(at) => self.placed[at] = now,
            None => self.placed.insert(0, now),
        }
        self.placed.truncate(KEPT_PLACED);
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

    pub fn remove_favorite(&mut self, slot: usize) {
        let saved = self.favorites.set(slot, None);
        self.report("Favorite not removed", saved);
    }

    pub fn add_room(&mut self, bounds: Rect) {
        let name = self.current_room().map(|room| room.name.clone()).unwrap_or_default();
        let added = self.edit("New room", |document| rooms::add(document, &name, bounds));
        self.show_room(added);
    }

    /// Copies next to the originals, to try something else without losing them.
    pub fn duplicate_rooms(&mut self) {
        let rooms = self.selected_rooms();
        let added = self.edit("Duplicate room", |document| {
            let offset = rooms::spot_beside(document, &rooms)?;
            let copies: Vec<Value> =
                rooms.iter().filter_map(|&room| Some((**document.levels.get(room)?).clone())).collect();
            Some(insert_moved(document, copies, offset))
        });
        self.show_rooms(added.flatten().unwrap_or_default());
    }

    /// Adds rooms with the top left corner of the lot under the cursor.
    pub fn paste_rooms(&mut self, levels: Vec<Value>) {
        let Some(p) = self.pointer.or(self.last_pointer) else { return };
        let Some(all) = levels.iter().map(rooms::bounds).reduce(Rect::union) else { return };
        let spot = rooms::snapped(Rect::from_min_size(p, all.size()));
        let added =
            self.edit("Paste room", |document| insert_moved(document, levels, spot.min - all.min));
        self.show_rooms(added.unwrap_or_default());
    }

    fn show_rooms(&mut self, rooms: Vec<usize>) {
        self.show_room(rooms.first().copied());
        self.chosen_rooms = rooms;
    }

    fn show_room(&mut self, room: Option<usize>) {
        if let Some(room) = room {
            self.selection.clear();
            self.go_to_room(room);
            self.reveal_requested = true;
        }
    }

    /// A place to start from, standing in the tile under the mouse.
    pub fn add_spawn_here(&mut self) {
        let room = self.pointer.and_then(|p| Some((p, self.map.as_ref()?.room_at(p)?)));
        let Some((p, room)) = room else { return };
        let corner = self.map.as_ref().map(|map| map.rooms[room].bounds.min).unwrap_or_default();
        let cell = ((p - corner) / TILE_PX).floor();
        let usual = self.catalog.usual("player").map(|entry| entry.item.clone());
        let mut spawn = usual.unwrap_or_else(|| json!({ "__name": "player" }));
        spawn["x"] = items::tidy_number(cell.x * TILE_PX + TILE_PX / 2.0);
        spawn["y"] = items::tidy_number((cell.y + 1.0) * TILE_PX);
        self.add_objects("Add spawn", room, vec![(Layer::Entities, spawn)]);
    }

    pub fn paint_cells(&mut self, label: &str, room: usize, layer: TileLayer, cells: &[(usize, usize)], tile: char) {
        if self.read_only() {
            return;
        }
        let assets = self.assets.as_ref();
        if let Some(map) = &mut self.map {
            map.begin(label);
            map.paint_tiles(room, layer, cells, tile, assets);
            map.commit(assets);
        }
    }

    pub fn delete_rooms(&mut self) {
        let rooms = self.selected_rooms();
        self.edit("Delete room", |document| {
            for &room in rooms.iter().rev() {
                if room < document.levels.len() {
                    document.levels.remove(room);
                }
            }
        });
        self.chosen_rooms.clear();
        self.selection.clear();
        self.forget_missing();
    }

    /// Rooms that changes apply to, in the order of the map, the current one included.
    pub fn selected_rooms(&self) -> Vec<usize> {
        let mut rooms = match self.chosen_rooms.contains(&self.current_room) {
            true => self.chosen_rooms.clone(),
            false => self.current_room().map(|_| self.current_room).into_iter().collect(),
        };
        rooms.sort_unstable();
        rooms
    }

    /// Goes to a room, and only keeps the others when it was among them.
    pub fn choose_room(&mut self, room: usize) {
        if !self.chosen_rooms.contains(&room) {
            self.chosen_rooms.clear();
        }
        self.go_to_room(room);
    }

    /// Adds the room to the selected ones, or takes it out.
    pub fn toggle_room(&mut self, room: usize) {
        let mut rooms = self.selected_rooms();
        match rooms.iter().position(|chosen| *chosen == room).filter(|_| rooms.len() > 1) {
            Some(at) => drop(rooms.remove(at)),
            None if rooms.contains(&room) => {}
            None => rooms.push(room),
        }
        self.go_to_room(rooms.last().copied().unwrap_or(room));
        self.chosen_rooms = rooms;
    }

    pub fn select_rooms_in(&mut self, area: Rect, mut kept: Vec<usize>) {
        let Some(map) = &self.map else { return };
        let found = (0..map.rooms.len()).filter(|&room| map.rooms[room].bounds.intersects(area));
        kept.extend(found.filter(|room| !kept.contains(room)).collect::<Vec<_>>());
        if let Some(&last) = kept.last() {
            self.go_to_room(last);
        }
        self.chosen_rooms = kept;
    }

    /// Moves the selected decals to the other side of the room's tiles.
    pub fn swap_decals(&mut self) {
        let other = |layer: Layer| match layer {
            Layer::FgDecals => Some(Layer::BgDecals),
            Layer::BgDecals => Some(Layer::FgDecals),
            _ => None,
        };
        let parts: Vec<Part> =
            self.selection.parts.iter().filter(|part| other(part.item.layer).is_some()).copied().collect();
        if parts.is_empty() {
            return;
        }
        let moved = self.edit_selection("Change decal side", |level, _| {
            let taken: Vec<(Layer, Value)> = parts
                .iter()
                .filter_map(|part| Some((other(part.item.layer)?, items::item(level, part.item)?.clone())))
                .collect();
            items::remove(level, &parts);
            taken.into_iter().map(|(layer, item)| items::add(level, layer, item)).collect::<Vec<_>>()
        });
        let parts = moved.unwrap_or_default().into_iter().map(|item| Part { item, node: None });
        self.selection.parts = parts.collect();
    }

    pub fn set_room_attribute(&mut self, key: &str, value: Value) {
        let own = ["name", "x", "y", "width", "height"].contains(&key);
        let rooms = if own { vec![self.current_room] } else { self.selected_rooms() };
        if key == "name" {
            self.carry_name_of_checkpoint(value.as_str().unwrap_or_default());
        }
        let label = say("Change room {}", &[&key]);
        if let Some(map) = &mut self.map {
            map.begin(&label);
            map.history.merge_with_previous();
        }
        self.edit(&label, |document| rooms.iter().for_each(|&room| {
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
                _ => level[key] = value.clone(),
            }
        }));
        self.commit();
    }
}

/// Adds rooms moved by the same distance, and returns where they are in the map.
fn insert_moved(document: &mut Document, levels: Vec<Value>, offset: Vec2) -> Vec<usize> {
    let insert = |mut level: Value| {
        items::shift(&mut level, offset);
        rooms::insert(document, level)
    };
    levels.into_iter().map(insert).collect()
}
