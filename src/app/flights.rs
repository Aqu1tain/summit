//! Where the selected object can send the player, worked out once.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use eframe::egui::{pos2, Rect};
use serde_json::Value;

use crate::app::CelesteMapEditor;
use crate::map::chapters;
use crate::map::ground::Ground;
use crate::map::items::{position, ItemId, Layer};
use crate::map::physics::{launches, reach, Launch, Path, REACH_CELL};

pub struct Flights {
    pub paths: Vec<Path>,
    /// Where a dash on the way can lead, in the room, by pieces of a line.
    pub reach: Vec<Rect>,
}

/// The room is kept so that no other takes its place in memory.
type Key = (Arc<Value>, ItemId, bool);

#[derive(Default)]
pub struct Known(RefCell<Option<(Key, Rc<Flights>)>>);

impl CelesteMapEditor {
    /// Stem of the map when it is one of the game, which has rules of its own.
    pub fn chapter(&self) -> Option<String> {
        self.map.as_ref().filter(|_| self.is_game_map()).map(|map| map.name())
    }

    /// The selected object when it sends the player somewhere, with what starts from it.
    fn launches_of_selection(&self) -> Option<(ItemId, bool, Vec<Launch>)> {
        let selected = self.selected_items();
        let [(id, item)] = selected[..] else { return None };
        let map = self.map.as_ref().filter(|_| id.layer == Layer::Entities)?;
        let dashes = chapters::has_dash(&map.document().root, self.chapter().as_deref());
        let launches = launches(item, position(item), dashes);
        (!launches.is_empty()).then_some((id, dashes, launches))
    }

    pub fn selection_throws(&self) -> bool {
        self.launches_of_selection().is_some()
    }

    pub fn flights_of_selection(&self) -> Option<Rc<Flights>> {
        let (id, dashes, launches) = self.launches_of_selection()?;
        let room = self.map.as_ref()?.rooms.get(self.selection.room)?;
        let mut known = self.flights.0.borrow_mut();
        let same = |(level, of, dash): &Key| Arc::ptr_eq(level, &room.level) && (*of, *dash) == (id, dashes);
        if let Some((_, flights)) = known.as_ref().filter(|(key, _)| same(key)) {
            return Some(flights.clone());
        }
        let ground = Ground::of(room);
        let reached = reach(&launches, &ground);
        let paths = launches.into_iter().map(|launch| launch.follow(&ground));
        let flights = Rc::new(Flights { paths: paths.collect(), reach: in_lines(reached) });
        *known = Some(((room.level.clone(), id, dashes), flights.clone()));
        Some(flights)
    }
}

/// Joins cells side by side, sorted by line then column.
fn in_lines(cells: impl IntoIterator<Item = (i32, i32)>) -> Vec<Rect> {
    let mut runs: Vec<(i32, i32, i32)> = Vec::new();
    for (y, x) in cells {
        match runs.last_mut().filter(|(line, _, end)| (*line, *end) == (y, x)) {
            Some(run) => run.2 += 1,
            None => runs.push((y, x, x + 1)),
        }
    }
    let corner = |x: i32, y: i32| pos2(x as f32 * REACH_CELL, y as f32 * REACH_CELL);
    runs.into_iter().map(|(y, from, to)| Rect::from_min_max(corner(from, y), corner(to, y + 1))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cells_side_by_side_are_drawn_at_once() {
        let lines = in_lines([(0, 1), (0, 2), (0, 4), (1, 4)]);
        let rect = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(pos2(x0, y0), pos2(x1, y1));
        assert_eq!(lines, [rect(4.0, 0.0, 12.0, 4.0), rect(16.0, 0.0, 20.0, 4.0), rect(16.0, 4.0, 20.0, 8.0)]);
    }
}
