//! What stops, holds or kills Madeline in a room, before anything in it has moved.

use eframe::egui::{pos2, vec2, Pos2, Rect, Vec2};
use serde_json::Value;

use crate::data::tile_xml::EMPTY_TILE;
use crate::map::document::{child, children, number};
use crate::map::items::{position, Layer};
use crate::map::physics::{hitboxes, End, Hitbox};
use crate::map::room::{Room, TILE_PX};

const BODY: Vec2 = vec2(8.0, 11.0);
const CROUCHED: f32 = 6.0;
/// Her feet are not hurt by what is beside them.
const FEET: f32 = 2.0;

/// Objects as hard as tiles.
const SOLID: [&str; 27] = [
    "fallingBlock", "zipMover", "swapBlock", "moveBlock", "dashBlock", "switchGate", "templeGate",
    "blockField", "crushBlock", "bounceBlock", "crumbleBlock", "floatySpaceBlock", "invisibleBarrier",
    "negaBlock", "iceBlock", "introCrusher", "exitBlock", "conditionBlock", "starJumpBlock",
    "finalBossFallingBlock", "finalBossMovingBlock", "goldenBlock", "glassBlock", "templeCrackedBlock",
    "redBlocks", "greenBlocks", "yellowBlocks",
];
const PLATFORMS: [&str; 4] = ["jumpThru", "movingPlatform", "sinkingPlatform", "cloud"];

pub struct Ground {
    size: Vec2,
    solid_tiles: Vec<Vec<bool>>,
    solids: Vec<Rect>,
    dreams: Vec<Rect>,
    /// Tops that hold from above only: left end, height and right end.
    platforms: Vec<[f32; 3]>,
    circles: Vec<(Pos2, f32)>,
    /// Spikes, with the way they point.
    spikes: Vec<(Rect, Vec2)>,
    /// What kills from any side, such as lightning.
    deadly: Vec<Rect>,
}

impl Ground {
    pub fn empty(size: Vec2) -> Self {
        Self {
            size,
            solid_tiles: Vec::new(),
            solids: Vec::new(),
            dreams: Vec::new(),
            platforms: Vec::new(),
            circles: Vec::new(),
            spikes: Vec::new(),
            deadly: Vec::new(),
        }
    }

    pub fn of(room: &Room) -> Self {
        Self::with(room, |_, _| true)
    }

    /// The ground with only some of the entities, by their place in the room.
    pub fn with(room: &Room, keeps: impl Fn(usize, &Value) -> bool) -> Self {
        let mut ground = Self::empty(room.bounds.size());
        let (columns, rows) = room.fg.size();
        let solid = |y: usize| (0..columns).map(|x| room.fg.get((x, y)) != EMPTY_TILE).collect();
        ground.solid_tiles = (0..rows).map(solid).collect();
        for (index, entity) in children(child(&room.level, Layer::Entities.element())).iter().enumerate() {
            if keeps(index, entity) {
                ground.add(entity);
            }
        }
        ground
    }

    pub fn add_solid(&mut self, rect: Rect) {
        self.solids.push(rect);
    }

    pub fn add(&mut self, entity: &Value) {
        let name = entity["__name"].as_str().unwrap_or_default();
        let at = position(entity).to_pos2();
        let size = |key, usual| number(entity, key).unwrap_or(usual);
        let (width, height) = (size("width", 8.0), size("height", 8.0));
        // Gates that close behind her are open until then.
        if name == "templeGate" && entity["type"].as_str().is_some_and(|kind| kind.starts_with("CloseBehind")) {
            return;
        }
        if ["lightning", "killbox"].contains(&name) {
            return self.deadly.push(Rect::from_min_size(at, vec2(width, height)).shrink(1.0));
        }
        if name == "lockBlock" {
            return self.add_solid(Rect::from_min_size(at, Vec2::splat(32.0)));
        }
        if SOLID.contains(&name) {
            return self.add_solid(Rect::from_min_size(at, vec2(width, height)));
        }
        if name == "dreamBlock" {
            return self.dreams.push(Rect::from_min_size(at, vec2(width, height)));
        }
        if PLATFORMS.contains(&name) {
            let left = if name == "cloud" { at.x - 16.0 } else { at.x };
            let width = if name == "cloud" { 32.0 } else { width };
            return self.platforms.push([left, at.y, left + width]);
        }
        let points = match name {
            "spikesUp" => vec2(0.0, -1.0),
            "spikesDown" => vec2(0.0, 1.0),
            "spikesLeft" => vec2(-1.0, 0.0),
            "spikesRight" => vec2(1.0, 0.0),
            "spinner" | "trackSpinner" | "rotateSpinner" | "fireBall" => Vec2::ZERO,
            _ => return,
        };
        for hitbox in hitboxes(name, width, height) {
            match hitbox {
                Hitbox::Circle { center, radius } => self.circles.push((at + center, radius)),
                Hitbox::Box { min, size } => self.spikes.push((Rect::from_min_size(at + min, size), points)),
            }
        }
    }

    pub fn body(at: Vec2) -> Rect {
        Self::body_of(at, false)
    }

    pub fn body_of(at: Vec2, crouched: bool) -> Rect {
        let height = if crouched { CROUCHED } else { BODY.y };
        Rect::from_min_size(pos2(at.x - BODY.x / 2.0, at.y - height), vec2(BODY.x, height))
    }

    pub fn blocks(&self, at: Vec2, dashes: bool) -> bool {
        self.hits(Self::body(at), dashes)
    }

    pub fn hits(&self, body: Rect, dashes: bool) -> bool {
        let cell = |side: f32| (side / TILE_PX).floor().max(0.0) as usize;
        let last = |side: f32| ((side / TILE_PX).ceil().max(0.0) as usize).max(1);
        let rows = self.solid_tiles.iter().take(last(body.max.y)).skip(cell(body.min.y));
        let (from, to) = (cell(body.min.x), last(body.max.x));
        let tiles = body.max.y > 0.0
            && body.max.x > 0.0
            && rows.into_iter().any(|row| row.iter().take(to).skip(from).any(|solid| *solid));
        tiles
            || self.solids.iter().any(|solid| overlap(solid, &body))
            || (!dashes && self.dreams.iter().any(|dream| overlap(dream, &body)))
    }

    pub fn in_dream(&self, at: Vec2) -> bool {
        let body = Self::body(at);
        self.dreams.iter().any(|dream| overlap(dream, &body))
    }

    /// Whether going down from a point to another lands on a platform.
    pub fn platform_between(&self, from: Vec2, to: Vec2) -> bool {
        let over = |[left, _, right]: &[f32; 3]| from.x + BODY.x / 2.0 > *left && from.x - BODY.x / 2.0 < *right;
        self.platforms.iter().any(|platform| over(platform) && from.y <= platform[1] && to.y > platform[1])
    }

    pub fn holds(&self, at: Vec2) -> bool {
        let below = at + vec2(0.0, 1.0);
        // What is over her head does not hold her.
        self.hits(Self::body_of(below, true), false) || self.platform_between(at, below)
    }

    /// Spikes only hurt those who go against them.
    pub fn kills(&self, at: Vec2, speed: Vec2) -> bool {
        self.hurts(Self::body(at), speed)
    }

    pub fn hurts(&self, body: Rect, speed: Vec2) -> bool {
        let frail = Rect::from_min_max(body.min, body.max - vec2(0.0, FEET));
        let burns = self.circles.iter().any(|(center, radius)| {
            let nearest = center.clamp(frail.min, frail.max);
            nearest.distance(*center) < *radius
        });
        let touches = |rect: &Rect, points: &Vec2| {
            let side = if points.y < 0.0 { &body } else { &frail };
            overlap(rect, side) && speed.dot(*points) <= 0.0
        };
        let hit = self.deadly.iter().any(|rect| overlap(rect, &body));
        burns || hit || self.spikes.iter().any(|(rect, points)| touches(rect, points))
    }

    pub fn beyond(&self, at: Vec2) -> Option<End> {
        if at.y - BODY.y > self.size.y {
            return Some(End::Died);
        }
        (at.x < 0.0 || at.x > self.size.x).then_some(End::LeftRoom)
    }
}

/// Unlike for egui, things side by side do not touch.
pub fn overlap(a: &Rect, b: &Rect) -> bool {
    a.min.x < b.max.x && b.min.x < a.max.x && a.min.y < b.max.y && b.min.y < a.max.y
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::physics::{launches, Way};
    use serde_json::json;
    use std::sync::Arc;

    fn room(entities: Value) -> Room {
        let empty = "0".repeat(40);
        let rows: Vec<String> = (0..23).map(|y| if y < 20 { empty.clone() } else { "3".repeat(40) }).collect();
        let level = json!({ "__name": "level", "name": "a", "width": 320, "height": 184, "__children": [
            { "__name": "solids", "innerText": rows.join("\n") },
            { "__name": "entities", "__children": entities },
        ] });
        Room::parse(Arc::new(level), None)
    }

    fn jump(room: &Room, way: Way) -> (Vec2, End) {
        let all = launches(&json!({ "__name": "player" }), vec2(100.0, 160.0), true);
        let path = all.into_iter().find(|launch| launch.way == way).unwrap().follow(&Ground::of(room));
        (*path.points.last().unwrap(), path.end)
    }

    #[test]
    fn jumps_land_on_tiles() {
        let (at, end) = jump(&room(json!([])), Way::Right);
        assert_eq!((at.y.round(), end), (160.0, End::Landed));
        assert!(at.x > 130.0);
    }

    #[test]
    fn platforms_hold_from_above_only() {
        let platform = json!([{ "__name": "jumpThru", "x": 80, "y": 140, "width": 40 }]);
        let (at, end) = jump(&room(platform), Way::Straight);
        assert_eq!((at.y.round(), end), (140.0, End::Landed));
    }

    #[test]
    fn walls_stop_and_spikes_kill() {
        let wall = json!([{ "__name": "invisibleBarrier", "x": 120, "y": 0, "width": 8, "height": 160 }]);
        let (at, end) = jump(&room(wall), Way::Right);
        assert_eq!((at.x.round(), end), (116.0, End::Landed));
        let spikes = json!([{ "__name": "spikesUp", "x": 120, "y": 160, "width": 80 }]);
        assert_eq!(jump(&room(spikes), Way::Right).1, End::Died);
    }

    #[test]
    fn dashes_go_through_dream_blocks() {
        let dream = json!([{ "__name": "dreamBlock", "x": 120, "y": 100, "width": 120, "height": 60 }]);
        let (at, _) = jump(&room(dream), Way::Dash);
        assert!(at.x > 240.0, "{at:?}");
    }
}
