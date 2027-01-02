//! Plans laid over the map, and the passages ready to be planned.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;

use eframe::egui::{pos2, vec2, Pos2, Rect};
use serde_json::Value;

use crate::app::catalog::{is_one_typo_away, simplify};
use crate::app::CelesteMapEditor;
use crate::data::assets::CelesteAssets;
use crate::language::{self, t};
use crate::map::areas::{alone, Cells, Piece};
use crate::map::blueprints::{self, Blueprint};
use crate::map::items::TileLayer;
use crate::map::plans;
use crate::map::room::{Room, TILE_PX};

/// What dragging on the map draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sketch {
    #[default]
    Ground,
    Note,
}

pub struct Plans {
    pub library: Rc<Vec<Blueprint>>,
    /// The one that the next click puts on the map.
    pub held: Option<Held>,
    /// A room, and the place of the plan in it.
    pub chosen: Option<(usize, usize)>,
    pub sketch: Sketch,
    pub search: String,
    /// The next frame lets one type the name of the chosen plan.
    pub naming: bool,
    pictures: RefCell<BTreeMap<usize, Rc<Room>>>,
    pages: RefCell<BTreeMap<usize, Page>>,
    /// What was last looked for, and what came of it.
    /// The last search, and the language it was made in.
    found: RefCell<(String, &'static str, Rc<Vec<usize>>)>,
}

impl Default for Plans {
    fn default() -> Self {
        Self {
            library: Rc::new(blueprints::all()),
            held: None,
            chosen: None,
            sketch: Sketch::default(),
            search: String::new(),
            naming: false,
            pictures: RefCell::default(),
            pages: RefCell::default(),
            found: RefCell::default(),
        }
    }
}

pub struct Held {
    pub plan: Value,
    pub room: Rc<Room>,
    /// Place in the library.
    pub index: usize,
    pub flipped: bool,
}

/// The plans of a room, as drawn.
struct Page {
    level: Arc<Value>,
    rooms: Vec<Rc<Room>>,
}

impl Plans {
    /// Once images have changed.
    pub fn forget_pictures(&mut self) {
        self.pictures = RefCell::default();
        self.pages = RefCell::default();
        self.found = RefCell::default();
    }

    pub fn known_picture(&self, index: usize) -> Option<Rc<Room>> {
        self.pictures.borrow().get(&index).cloned()
    }
}

/// A plan alone, from the corner of the map.
fn drawn(plan: &Value, assets: Option<&CelesteAssets>) -> Rc<Room> {
    let mut plan = plan.clone();
    plans::put_at(&mut plan, (0, 0));
    Rc::new(Room::parse(Arc::new(plan), assets))
}

impl CelesteMapEditor {
    fn piece_of(&self, blueprint: &Blueprint, flipped: bool) -> Piece {
        let ground = self.tile_of(TileLayer::Foreground);
        blueprint.piece(ground, flipped, |id| {
            let entry = self.catalog.usual(id)?;
            Some((entry.layer, entry.item.clone()))
        })
    }

    pub fn picture_of_blueprint(&self, index: usize) -> Rc<Room> {
        let draw = || {
            let level = alone(&self.piece_of(&self.plans.library[index], false));
            Rc::new(Room::parse(Arc::new(level), self.assets.as_ref()))
        };
        if let Some(known) = self.plans.known_picture(index) {
            return known;
        }
        let room = draw();
        self.plans.pictures.borrow_mut().insert(index, room.clone());
        room
    }

    /// Passages that match, those with that name first. Nicknames, names of objects and typos count.
    pub fn found_blueprints(&self, query: &str) -> Rc<Vec<usize>> {
        let mut last = self.plans.found.borrow_mut();
        let language = language::current().id;
        if (last.0.as_str(), last.1) != (query, language) {
            *last = (query.to_string(), language, Rc::new(self.look_for(query)));
        }
        last.2.clone()
    }

    fn look_for(&self, query: &str) -> Vec<usize> {
        let query = simplify(query);
        let together = query.replace(' ', "");
        let score = |plan: &Blueprint| {
            let (name, also) = (simplify(plan.name), simplify(plan.also));
            let shown = simplify(t(plan.name));
            let called = |text: &str| text.contains(&query) || text.replace(' ', "").contains(&together);
            if name.starts_with(&query) || shown.starts_with(&query) {
                return Some(0);
            }
            if called(&name) || called(&shown) {
                return Some(1);
            }
            if called(&also) {
                return Some(2);
            }
            let objects: String = plan.ids().map(|id| self.catalog.words_for(id) + " ").collect();
            let said = [plan.help, plan.category].map(|text| simplify(&format!("{text} {}", t(text)))).join(" ");
            let known = [name, shown, also, said, objects].join(" ");
            let known: Vec<&str> = known.split(' ').collect();
            let has = |word: &str| known.iter().any(|other| other.starts_with(word));
            let close = |word: &str| word.len() > 3 && known.iter().any(|other| is_one_typo_away(word, other));
            if query.split(' ').all(has) {
                return Some(3);
            }
            query.split(' ').all(|word| has(word) || close(word)).then_some(4)
        };
        let all = self.plans.library.iter().enumerate();
        let mut found: Vec<(u8, usize)> = all.filter_map(|(index, plan)| Some((score(plan)?, index))).collect();
        found.sort_unstable();
        found.into_iter().map(|(_, index)| index).collect()
    }

    pub fn hold_blueprint(&mut self, index: usize, flipped: bool) {
        let blueprint = &self.plans.library[index];
        let plan = plans::of_piece(t(blueprint.name), &self.piece_of(blueprint, flipped), &blueprint.room);
        let room = drawn(&plan, self.assets.as_ref());
        self.plans.held = Some(Held { plan, room, index, flipped });
        self.plans.chosen = None;
    }

    pub fn flip_held_plan(&mut self) {
        if let Some((index, flipped)) = self.plans.held.as_ref().map(|held| (held.index, held.flipped)) {
            self.hold_blueprint(index, !flipped);
        }
    }

    /// Plans of a room, drawn from the corner of the map. Only those that changed are drawn again.
    pub fn drawn_plans(&self, room: usize) -> Vec<Rc<Room>> {
        let Some(level) = self.map.as_ref().and_then(|map| map.document().levels.get(room)) else {
            return Vec::new();
        };
        let all = plans::plans(level);
        if all.is_empty() {
            return Vec::new();
        }
        let mut pages = self.plans.pages.borrow_mut();
        let old = pages.remove(&room);
        if let Some(page) = old.as_ref().filter(|page| Arc::ptr_eq(&page.level, level)) {
            let rooms = page.rooms.clone();
            pages.extend(old.map(|page| (room, page)));
            return rooms;
        }
        let before = old.map(|page| page.rooms).unwrap_or_default();
        let same = |plan: &Value, room: &Room| {
            ["__children", "width", "height"].iter().all(|key| plan[*key] == room.level[*key])
        };
        let rooms: Vec<Rc<Room>> = all
            .iter()
            .map(|plan| before.iter().find(|room| same(plan, room)).cloned().unwrap_or_else(|| drawn(plan, self.assets.as_ref())))
            .collect();
        pages.insert(room, Page { level: level.clone(), rooms: rooms.clone() });
        rooms
    }

    pub fn plan(&self, (room, index): (usize, usize)) -> Option<&Value> {
        plans::plans(self.level(room)?).get(index)
    }

    pub fn chosen_plan(&self) -> Option<&Value> {
        self.plan(self.plans.chosen?)
    }

    /// Where a plan is on the map.
    pub fn plan_rect(&self, room: usize, plan: &Value) -> Option<Rect> {
        let corner = self.map.as_ref()?.rooms.get(room)?.bounds.min;
        let Cells { x, y, width, height } = plans::cells(plan);
        let size = vec2(width as f32, height as f32) * TILE_PX;
        Some(Rect::from_min_size(corner + vec2(x as f32, y as f32) * TILE_PX, size))
    }

    /// The plan under a point, those on top first.
    pub fn plan_at(&self, p: Pos2) -> Option<(usize, usize)> {
        let rooms = self.map.as_ref()?.rooms.len();
        let shown = (0..rooms).filter(|room| self.view.all_rooms || *room == self.current_room);
        let mut all = shown.flat_map(|room| {
            let plans = self.level(room).map(plans::plans).unwrap_or_default();
            plans.iter().enumerate().rev().map(move |(index, plan)| (room, index, plan))
        });
        let found = all.find(|(room, _, plan)| self.plan_rect(*room, plan).is_some_and(|rect| rect.contains(p)));
        found.map(|(room, index, _)| (room, index))
    }

    pub fn add_plan(&mut self, room: usize, mut plan: Value, cell: (i32, i32)) {
        plans::put_at(&mut plan, cell);
        let added = self.edit("Add plan", |document| Some(plans::add(document.level_mut(room)?, plan)));
        self.plans.chosen = added.flatten().map(|index| (room, index));
    }

    /// Where the plan in hand would go: its middle is under the cursor.
    pub fn spot_of_held(&self) -> Option<(usize, (i32, i32))> {
        let (held, p) = self.plans.held.as_ref().zip(self.pointer)?;
        let map = self.map.as_ref()?;
        let room = if self.view.all_rooms { map.room_at(p)? } else { self.current_room };
        let (x, y) = map.rooms.get(room)?.fg.unbounded_cell_at(p);
        let Cells { width, height, .. } = plans::cells(&held.plan);
        Some((room, (x - width / 2, y - height / 2)))
    }

    pub fn change_plan(&mut self, label: &str, chosen: (usize, usize), change: impl FnOnce(&mut Value)) {
        self.edit(label, |document| {
            plans::get_mut(document.level_mut(chosen.0)?, chosen.1).map(change)
        });
    }

    pub fn name_plan(&mut self, name: &str) {
        let Some(chosen) = self.plans.chosen else { return };
        if let Some(map) = &mut self.map {
            map.begin("Name plan");
            map.history.merge_with_previous();
        }
        self.change_plan("Name plan", chosen, |plan| plan["name"] = name.into());
        self.commit();
    }

    pub fn nudge_plan(&mut self, by: (i32, i32)) {
        let Some((chosen, plan)) = self.plans.chosen.zip(self.chosen_plan()) else { return };
        let Cells { x, y, .. } = plans::cells(plan);
        self.change_plan("Move plan", chosen, |plan| plans::put_at(plan, (x + by.0, y + by.1)));
    }

    pub fn duplicate_plan(&mut self) {
        let Some(((room, _), plan)) = self.plans.chosen.zip(self.chosen_plan().cloned()) else { return };
        let Cells { x, y, width, .. } = plans::cells(&plan);
        self.add_plan(room, plan, (x + width, y));
    }

    pub fn remove_plan(&mut self) {
        let Some((room, index)) = self.plans.chosen.take() else { return };
        self.edit("Remove plan", |document| plans::remove(document.level_mut(room)?, index));
    }

    /// A plan dropped over another room belongs to it, where it is on the map.
    pub fn give_plan_to_room_below(&mut self) {
        let Some(((room, index), plan)) = self.plans.chosen.zip(self.chosen_plan()) else { return };
        let Some(rect) = self.plan_rect(room, plan) else { return };
        let Some(map) = self.map.as_ref().filter(|_| self.view.all_rooms) else { return };
        let Some(target) = map.room_at(rect.center()).filter(|target| *target != room) else { return };
        let at = (rect.min - map.rooms[target].bounds.min) / TILE_PX;
        let moved = self.edit("Move plan", |document| {
            let mut plan = plans::remove(document.level_mut(room)?, index)?;
            plans::put_at(&mut plan, (at.x.round() as i32, at.y.round() as i32));
            Some(plans::add(document.level_mut(target)?, plan))
        });
        self.plans.chosen = moved.flatten().map(|index| (target, index));
        self.go_to_room(target);
    }

    pub fn build_plan(&mut self) {
        let Some(((room, index), plan)) = self.plans.chosen.zip(self.chosen_plan()) else { return };
        if plans::is_note(plan) {
            return;
        }
        self.plans.chosen = None;
        self.build("Build plan", vec![(room, index)]);
    }

    /// Plans with something to build, with their room.
    pub fn plans_to_build(&self) -> Vec<(usize, usize)> {
        let rooms = self.map.as_ref().map_or(0, |map| map.rooms.len());
        let of_room = |room: usize| {
            let plans = self.level(room).map(plans::plans).unwrap_or_default().iter().enumerate();
            plans.filter(|(_, plan)| !plans::is_note(plan)).map(move |(index, _)| (room, index))
        };
        (0..rooms).flat_map(of_room).collect()
    }

    pub fn build_all_plans(&mut self) {
        self.plans.chosen = None;
        self.build("Build plans", self.plans_to_build());
    }

    fn build(&mut self, label: &str, chosen: Vec<(usize, usize)>) {
        let Some(map) = &self.map else { return };
        let sizes: Vec<_> = map.rooms.iter().map(|room| room.fg.size()).collect();
        self.edit(label, |document| {
            // Those on top are built last. Each one built leaves its place to the next.
            let mut built = vec![0; sizes.len()];
            for (room, index) in chosen {
                if let Some(level) = document.level_mut(room) {
                    plans::build(level, index - built[room], sizes[room]);
                    built[room] += 1;
                }
            }
        });
    }

    /// Draws a plan with the corners of a drag.
    pub fn sketch_plan(&mut self, room: usize, cells: Cells) {
        let Cells { x, y, width, height } = cells;
        let plan = match self.plans.sketch {
            Sketch::Ground => plans::solid(width, height, self.tile_of(TileLayer::Foreground)),
            Sketch::Note => plans::note("", width, height),
        };
        self.add_plan(room, plan, (x, y));
        self.plans.naming = self.plans.sketch == Sketch::Note;
    }
}

/// The corner of a cell of a room, on the map.
pub fn corner_of(room: &Room, (x, y): (i32, i32)) -> Pos2 {
    room.bounds.min + pos2(x as f32, y as f32).to_vec2() * TILE_PX
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passages_are_found_by_what_players_call_them() {
        let editor = CelesteMapEditor::default();
        let first = |query: &str| {
            let found = editor.found_blueprints(query);
            found.first().map(|index| editor.plans.library[*index].name)
        };
        for (query, name) in [
            ("ult", "Ultra"),
            ("Ultra Dash", "Ultra"),
            ("wave dash", "Wavedash"),
            ("demo dash", "Demodash"),
            ("bhop", "Bunny hop"),
            ("cornerkick", "Corner kick"),
            ("gultra", "Grounded ultra"),
            ("moonboost", "Moon block boost"),
            ("théo regrab", "Theo again"),
            ("méduse", "Jellyfish again"),
            ("saut de lapin", "Bunny hop"),
        ] {
            assert_eq!(first(query), Some(name), "{query}");
        }
        let typo = editor.found_blueprints("demodahs");
        assert!(typo.iter().any(|index| editor.plans.library[*index].name == "Demodash"));
        assert!(editor.found_blueprints("qwerty").is_empty());
    }
}
