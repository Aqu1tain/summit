//! Tries to go from a place to another the way a player would: walking, jumping, dashing,
//! climbing and using what is in the room. What only moves with time is left out.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};
use std::rc::Rc;

use eframe::egui::{pos2, vec2, Rect, Vec2};
use serde_json::Value;

use crate::map::document::{child, children, number};
use crate::map::ground::{overlap, Ground};
use crate::map::items::{position, Layer};
use crate::map::physics::{End, Flight, State, DASH_TIME, DIRECTIONS};
use crate::map::room::Room;

/// Frames between two decisions.
const DECIDES: usize = 4;
/// How high she climbs before getting tired, by steps of four pixels.
const STAMINA: u8 = 27;
/// Decisions left with a feather, two seconds in all.
const FEATHER: u8 = 30;
const MOST_TRIES: usize = 400_000;
/// How far from a wall a dash up still jumps off it.
const WALL_BOUNCE: i32 = 5;
/// What goes away with time, or once it was dealt with.
const AWAY: [&str; 9] = [
    "trackSpinner", "rotateSpinner", "fireBall", "templeCrackedBlock", "crumbleWallOnRumble", "introCrusher",
    "redBlocks", "greenBlocks", "yellowBlocks",
];

/// Something that changes the room once it is used: a bit is set for good.
enum Once {
    /// A block that carries her, with the way it goes.
    Ride(usize, Vec2),
    /// A block that a dash breaks.
    Breaks(usize, Rect),
    Touch(Rect),
    DashSwitch(Rect),
    Key(Rect),
}

enum Helps {
    Throws { rect: Rect, at: Vec2, speed: Vec2, forced: f32 },
    Refill(Rect, u8),
    Bubble(Rect, Vec2, bool),
    Feather(Rect),
    Cloud(Rect),
    NoRefill(Rect),
}

pub struct Solver<'a> {
    room: &'a Room,
    entities: &'a [Value],
    once: Vec<Once>,
    helps: Vec<Helps>,
    worlds: HashMap<u16, Rc<Ground>>,
    /// Whether she knows how to jump out of a dash.
    pub tricks: bool,
}

#[derive(Clone, Copy)]
struct Player {
    flight: Flight,
    grounded: bool,
    dashes: u8,
    stamina: u8,
    /// The side of the wall she holds, or zero.
    holds: i8,
    feather: u8,
    /// The bubble she is in, before choosing a direction.
    bubble: Option<bool>,
    used: u16,
}

impl<'a> Solver<'a> {
    pub fn new(room: &'a Room) -> Self {
        let list = |layer: Layer| children(child(&room.level, layer.element()));
        let entities = list(Layer::Entities);
        let (mut once, mut helps) = (Vec::new(), Vec::new());
        for (index, entity) in entities.iter().enumerate() {
            let at = position(entity);
            let size = |side: &str| number(entity, side).unwrap_or(8.0);
            let rect = Rect::from_min_size(at.to_pos2(), vec2(size("width"), size("height")));
            let around = |x: f32, y: f32, w: f32, h: f32| Rect::from_min_size(pos2(at.x + x, at.y + y), vec2(w, h));
            let node = children(Some(entity)).first().map(|node| position(node) - at);
            match entity["__name"].as_str().unwrap_or_default() {
                "zipMover" | "swapBlock" | "movingPlatform" => once.extend(node.map(|by| Once::Ride(index, by))),
                "moveBlock" => once.push(Once::Ride(index, way_of_block(room, entity, rect))),
                "dashBlock" => once.push(Once::Breaks(index, rect)),
                "touchSwitch" => once.push(Once::Touch(around(-8.0, -8.0, 16.0, 16.0))),
                "dashSwitchH" => once.push(Once::DashSwitch(around(0.0, 0.0, 8.0, 16.0))),
                "dashSwitchV" => once.push(Once::DashSwitch(around(0.0, 0.0, 16.0, 8.0))),
                "key" => once.push(Once::Key(around(-6.0, -6.0, 12.0, 12.0))),
                "spring" => helps.push(Helps::Throws {
                    rect: around(-8.0, -6.0, 16.0, 6.0),
                    at: at - vec2(0.0, 6.0),
                    speed: vec2(0.0, -185.0),
                    forced: 0.0,
                }),
                name @ ("wallSpringLeft" | "wallSpringRight") => {
                    let side = if name == "wallSpringLeft" { 1.0 } else { -1.0 };
                    helps.push(Helps::Throws {
                        rect: if side > 0.0 { around(0.0, -8.0, 6.0, 16.0) } else { around(-6.0, -8.0, 6.0, 16.0) },
                        at: at + vec2(side * 10.0, 5.0),
                        speed: vec2(side * 240.0, -140.0),
                        forced: 0.3,
                    });
                }
                "refill" => {
                    let dashes = if entity["twoDash"] == true { 2 } else { 1 };
                    helps.push(Helps::Refill(around(-8.0, -8.0, 16.0, 16.0), dashes));
                }
                "booster" => {
                    helps.push(Helps::Bubble(around(-10.0, -8.0, 20.0, 20.0), at + vec2(0.0, 6.0), entity["red"] == true));
                }
                "infiniteStar" => helps.push(Helps::Feather(around(-10.0, -10.0, 20.0, 20.0))),
                "cloud" => helps.push(Helps::Cloud(around(-16.0, -2.0, 32.0, 6.0))),
                _ => {}
            }
        }
        for trigger in list(Layer::Triggers).iter().filter(|trigger| trigger["__name"] == "noRefillTrigger") {
            let size = vec2(number(trigger, "width").unwrap_or(8.0), number(trigger, "height").unwrap_or(8.0));
            helps.push(Helps::NoRefill(Rect::from_min_size(position(trigger).to_pos2(), size)));
        }
        Self { room, entities, once, helps, worlds: HashMap::new(), tricks: true }
    }

    /// Whether everything of a kind was used, if there is any.
    fn all_used(&self, used: u16, kind: impl Fn(&Once) -> bool) -> bool {
        let mut wanted = self.once.iter().enumerate().filter(|(_, once)| kind(once)).map(|(bit, _)| bit).peekable();
        wanted.peek().is_some() && wanted.all(|bit| used & (1 << bit) != 0)
    }

    fn world(&mut self, used: u16) -> Rc<Ground> {
        if let Some(world) = self.worlds.get(&used) {
            return world.clone();
        }
        let gates = self.all_used(used, |once| matches!(once, Once::Touch(_)));
        let pressed = self.all_used(used, |once| matches!(once, Once::DashSwitch(_)));
        let unlocked = self.all_used(used, |once| matches!(once, Once::Key(_)));
        let moved = |index: usize| {
            self.once.iter().enumerate().any(|(bit, once)| match once {
                Once::Ride(of, _) | Once::Breaks(of, _) => *of == index && used & (1 << bit) != 0,
                _ => false,
            })
        };
        let has = |name: &str| self.entities.iter().any(|entity| entity["__name"] == name);
        let (struck, switched) = (has("lightningBlock"), has("coreModeToggle"));
        let mut world = Ground::with(self.room, |index, entity| match entity["__name"].as_str() {
            Some(name) if AWAY.contains(&name) => false,
            Some("lightning") => !struck,
            Some("iceBlock") => !switched,
            Some("switchGate") => !gates,
            Some("templeGate") => !(pressed && entity["type"] == "NearestSwitch" || gates && entity["type"] == "TouchSwitches"),
            Some("lockBlock") => !unlocked,
            // She starts in it, and it is only there once she has left.
            Some("exitBlock") => false,
            _ => !moved(index),
        });
        let mut put = |index: usize, by: Vec2| {
            let mut entity = self.entities[index].clone();
            let at = position(&entity) + by;
            (entity["x"], entity["y"]) = (at.x.into(), at.y.into());
            world.add(&entity);
        };
        for (bit, once) in self.once.iter().enumerate() {
            if let (Once::Ride(index, by), true) = (once, used & (1 << bit) != 0) {
                put(*index, *by);
            }
        }
        for (index, entity) in self.entities.iter().enumerate().filter(|(_, entity)| gates && entity["__name"] == "switchGate") {
            if let Some(node) = children(Some(entity)).first() {
                put(index, position(node) - position(entity));
            }
        }
        // In time with the music, each of them is there when she needs it.
        for block in self.entities.iter().filter(|entity| entity["__name"] == "cassetteBlock") {
            let size = vec2(number(block, "width").unwrap_or(8.0), number(block, "height").unwrap_or(8.0));
            world.add_solid(Rect::from_min_size(position(block).to_pos2(), size));
        }
        let world = Rc::new(world);
        self.worlds.insert(used, world.clone());
        world
    }

    /// Number of decisions it took to go from a place to another, by the middle of the feet.
    pub fn solve(&mut self, from: Vec2, to: Vec2, dashes: u8) -> Option<usize> {
        let start = Player {
            flight: Flight::thrown(from, Vec2::ZERO, 0.0),
            grounded: true,
            dashes,
            stamina: STAMINA,
            holds: 0,
            feather: 0,
            bubble: None,
            used: 0,
        };
        let (mut seen, mut next) = (HashSet::new(), BinaryHeap::new());
        let mut players = vec![(start, 0_usize)];
        next.push((Reverse(0), 0_usize));
        while let Some((_, index)) = next.pop() {
            let (player, depth) = players[index];
            let away = player.flight.at - to;
            if player.grounded && away.x.abs() <= 12.0 && away.y.abs() <= 6.0 {
                return Some(depth);
            }
            if players.len() > MOST_TRIES {
                return None;
            }
            for other in self.decisions(player, dashes) {
                if seen.insert(key(&other)) {
                    let far = (other.flight.at - to).length() as usize;
                    players.push((other, depth + 1));
                    next.push((Reverse(far + depth), players.len() - 1));
                }
            }
        }
        None
    }

    fn decisions(&mut self, player: Player, most: u8) -> Vec<Player> {
        let world = self.world(player.used);
        let mut found = Vec::new();
        if let Some(red) = player.bubble {
            for toward in DIRECTIONS {
                let flight = player.flight.dashing(toward, (!red).then_some(DASH_TIME));
                let out = Player { flight, bubble: None, grounded: false, dashes: most, ..player };
                found.extend(self.fly(out, toward.x, &world, most));
            }
            return found;
        }
        if player.feather > 0 {
            for toward in DIRECTIONS {
                let mut flight = player.flight.dashing(toward, None);
                flight.speed = toward * 140.0;
                let left = player.feather - 1;
                let out = Player { flight, feather: left, grounded: false, ..player };
                found.extend(self.fly(out, toward.x, &world, most).map(|mut after| {
                    if after.feather == 0 && matches!(after.flight.state, State::Dash { left: None, .. }) {
                        after.flight = Flight::thrown(after.flight.at, after.flight.speed * 0.5, 0.0);
                    }
                    after
                }));
            }
            return found;
        }
        let at = player.flight.at;
        let free = !matches!(player.flight.state, State::Dash { left: Some(_), .. });
        if player.dashes > 0 && free {
            for toward in DIRECTIONS {
                let flight = player.flight.dashing(toward, Some(DASH_TIME));
                let out = Player { flight, dashes: player.dashes - 1, grounded: false, holds: 0, ..player };
                found.extend(self.fly(out, toward.x, &world, most));
            }
        }
        found.extend(out_of_dash(&player, &world).filter(|_| self.tricks).and_then(|out| self.fly(out, out.flight.speed.x.signum(), &world, most)));
        for side in [-1_i8, 1] {
            let away = f32::from(-side);
            if (1..=3).any(|i| world.blocks(at + vec2(f32::from(side) * i as f32, 0.0), false)) && !player.grounded && free {
                let flight = Flight::thrown(at, vec2(away * 130.0, -105.0), 0.16);
                found.extend(self.fly(Player { flight, holds: 0, ..player }, away, &world, most));
            }
        }
        if player.holds != 0 {
            found.extend(climb(&player, &world));
            return found;
        }
        if player.grounded {
            for held in [-1.0, 0.0, 1.0] {
                let jump = Player { flight: Flight::jump(at, held), grounded: false, ..player };
                found.extend(self.fly(jump, held, &world, most));
            }
            for by in [-4.0, 4.0] {
                let there = at + vec2(by, 0.0);
                if world.blocks(there, false) || world.kills(there, vec2(by, 0.0)) {
                    continue;
                }
                let stands = world.holds(there);
                let mut flight = Flight::thrown(there, Vec2::ZERO, 0.0);
                if !stands {
                    flight = Flight::thrown(there, vec2(by.signum() * 90.0, 0.0), 0.0);
                }
                found.push(self.touched(Player { flight, grounded: stands, ..player }, &world, most, false));
            }
            found.extend(self.rides(&player));
            found.extend([-1_i8, 1].into_iter().filter_map(|side| grabs(&player, side, &world)));
            return found;
        }
        for held in [-1.0, 0.0, 1.0] {
            found.extend(self.fly(player, held, &world, most));
        }
        if free {
            found.extend([-1_i8, 1].into_iter().filter_map(|side| grabs(&player, side, &world)));
        }
        found
    }

    /// Goes on in the air until the next decision.
    fn fly(&self, mut player: Player, held: f32, world: &Ground, most: u8) -> Option<Player> {
        for _ in 0..DECIDES {
            let dashed = matches!(player.flight.state, State::Dash { .. });
            let end = player.flight.step(held, world);
            if matches!(end, Some(End::Died | End::LeftRoom)) {
                return None;
            }
            let before = player;
            player = self.touched(player, world, most, dashed);
            if player.bubble.is_some() || player.feather > before.feather || player.used != before.used {
                return Some(player);
            }
            if end == Some(End::Landed) && player.flight == before.flight {
                player.grounded = true;
                player.feather = 0;
                player.stamina = STAMINA;
                let body = Ground::body(player.flight.at);
                let keeps = self.helps.iter().any(|help| matches!(help, Helps::NoRefill(area) if overlap(area, &body)));
                if !keeps {
                    player.dashes = player.dashes.max(most);
                }
                return Some(player);
            }
        }
        Some(player)
    }

    /// What the objects that she touches do to her.
    fn touched(&self, mut player: Player, world: &Ground, most: u8, dashed: bool) -> Player {
        let body = Ground::body(player.flight.at);
        let falls = player.flight.speed.y >= 0.0;
        for help in &self.helps {
            match help {
                Helps::Throws { rect, at, speed, forced } if overlap(rect, &body) && (speed.x != 0.0 || falls) => {
                    let to = vec2(if speed.x == 0.0 { player.flight.at.x } else { at.x }, at.y);
                    if !world.blocks(to, false) {
                        player.flight = Flight::thrown(to, *speed, *forced);
                        (player.grounded, player.holds, player.feather) = (false, 0, 0);
                        (player.dashes, player.stamina) = (player.dashes.max(most), STAMINA);
                    }
                }
                Helps::Refill(rect, dashes) if overlap(rect, &body) && player.dashes < *dashes => player.dashes = *dashes,
                Helps::Bubble(rect, at, red) if overlap(rect, &body) && !dashed => {
                    player.flight = Flight::thrown(*at, Vec2::ZERO, 0.0);
                    (player.bubble, player.grounded, player.holds) = (Some(*red), false, 0);
                }
                Helps::Feather(rect) if overlap(rect, &body) && player.feather == 0 => player.feather = FEATHER,
                Helps::Cloud(rect) if overlap(rect, &body) && falls && !dashed => {
                    player.flight = Flight::thrown(player.flight.at, vec2(player.flight.speed.x, -200.0), 0.0);
                    (player.grounded, player.dashes) = (false, player.dashes.max(most));
                }
                _ => {}
            }
        }
        for (bit, once) in self.once.iter().enumerate() {
            let done = match once {
                Once::Touch(rect) | Once::Key(rect) => overlap(rect, &body),
                Once::Breaks(_, rect) | Once::DashSwitch(rect) => dashed && overlap(&rect.expand(2.0), &body),
                Once::Ride(..) => false,
            };
            if done {
                player.used |= 1 << bit;
            }
        }
        player
    }

    /// Standing on a block that moves, or holding it, until it gets there.
    fn rides(&mut self, player: &Player) -> Option<Player> {
        let feet = player.flight.at;
        let (bit, by) = self.once.iter().enumerate().find_map(|(bit, once)| {
            let Once::Ride(index, by) = once else { return None };
            let entity = &self.entities[*index];
            let (at, width) = (position(entity), number(entity, "width").unwrap_or(8.0));
            let on = (feet.y - at.y).abs() <= 1.0 && feet.x + 4.0 > at.x && feet.x - 4.0 < at.x + width;
            (on && player.used & (1 << bit) == 0).then_some((bit, *by))
        })?;
        let used = player.used | 1 << bit;
        let there = feet + by;
        let after = self.world(used);
        let fits = !after.blocks(there, false) && after.holds(there);
        let flight = Flight::thrown(there, Vec2::ZERO, 0.0);
        fits.then_some(Player { flight, used, ..*player })
    }
}

/// Jumping in the middle of a dash keeps its speed: along the ground, or up a wall.
fn out_of_dash(player: &Player, world: &Ground) -> Option<Player> {
    let State::Dash { left: Some(_), toward } = player.flight.state else { return None };
    let at = player.flight.at;
    let wall = |side: f32| (1..=WALL_BOUNCE).any(|i| world.blocks(at + vec2(side * i as f32, 0.0), false));
    let speed = if toward.x != 0.0 && toward.y >= 0.0 && world.holds(at) {
        let (along, up) = if toward.y > 0.0 { (325.0, -52.5) } else { (260.0, -105.0) };
        vec2(toward.x.signum() * along, up)
    } else if toward.x == 0.0 && toward.y < 0.0 {
        let side = [-1.0, 1.0].into_iter().find(|side| wall(*side))?;
        vec2(-side * 170.0, -160.0)
    } else {
        return None;
    };
    Some(Player { flight: Flight::thrown(at, speed, 0.0), grounded: false, holds: 0, ..*player })
}

fn grabs(player: &Player, side: i8, world: &Ground) -> Option<Player> {
    let at = player.flight.at;
    let gap = (1..=2).find(|i| world.blocks(at + vec2(f32::from(side) * *i as f32, 0.0), false))?;
    let at = at + vec2(f32::from(side) * (gap - 1) as f32, 0.0);
    let flight = Flight::thrown(at, Vec2::ZERO, 0.0);
    (player.stamina > 0).then_some(Player { flight, holds: side, grounded: false, ..*player })
}

/// A step up the wall, or over its top.
fn climb(player: &Player, world: &Ground) -> Option<Player> {
    let at = player.flight.at - vec2(0.0, 4.0);
    if player.stamina == 0 || world.blocks(at, false) || world.kills(at, vec2(0.0, -45.0)) {
        return None;
    }
    let side = f32::from(player.holds);
    let over = at + vec2(side * 6.0, 0.0);
    if !world.blocks(at + vec2(side * 2.0, 0.0), false) && !world.blocks(over, false) {
        let flight = Flight::thrown(over, Vec2::ZERO, 0.0);
        let safe = !world.kills(over, vec2(side, 0.0));
        return safe.then_some(Player { flight, holds: 0, grounded: world.holds(over), ..*player });
    }
    let flight = Flight::thrown(at, Vec2::ZERO, 0.0);
    Some(Player { flight, stamina: player.stamina - 1, ..*player })
}

/// How far a block goes before it meets something.
fn way_of_block(room: &Room, entity: &Value, rect: Rect) -> Vec2 {
    let toward = match entity["direction"].as_str().unwrap_or("Right") {
        "Left" => vec2(-1.0, 0.0),
        "Up" => vec2(0.0, -1.0),
        "Down" => vec2(0.0, 1.0),
        _ => vec2(1.0, 0.0),
    };
    let world = Ground::with(room, |_, other| other != entity);
    let tiles = |area: Rect| {
        let (from, to) = (area.min, area.max);
        let xs = (from.x as i32 + 4..to.x as i32).step_by(8);
        let ys = (from.y as i32 + 11..=to.y as i32).step_by(8);
        xs.flat_map(move |x| ys.clone().map(move |y| vec2(x as f32, y as f32))).collect::<Vec<_>>()
    };
    let steps = (1..60).take_while(|i| {
        let there = rect.translate(toward * 8.0 * *i as f32);
        let inside = there.min.x >= 0.0 && there.max.x <= room.bounds.width();
        inside && tiles(there).into_iter().all(|at| !world.blocks(at, false))
    });
    toward * 8.0 * steps.count() as f32
}

type Key = (i16, i16, i8, i8, u8, u16);

/// Players that are almost the same are not both worth trying.
fn key(player: &Player) -> Key {
    let Flight { at, speed, state, .. } = player.flight;
    let kind = match state {
        State::Normal => 0,
        State::Dash { left: Some(_), .. } => 1,
        State::Dash { left: None, .. } => 2,
        State::Launched => 3,
    };
    let kind = kind
        + 4 * player.dashes
        + 16 * u8::from(player.grounded)
        + 32 * u8::from(player.holds != 0)
        + 64 * u8::from(player.feather > 0)
        + 128 * u8::from(player.bubble.is_some());
    let side = |value: f32, step: f32| (value / step).round();
    let used = player.used | u16::from(player.stamina / 7) << 12;
    (side(at.x, 3.0) as i16, side(at.y, 3.0) as i16, side(speed.x, 45.0) as i8, side(speed.y, 45.0) as i8, kind, used)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::areas::alone;
    use crate::map::blueprints::{all, Blueprint};
    use std::sync::Arc;

    fn room(plan: &Blueprint) -> Room {
        let template = |id: &str| {
            let layer = if id.ends_with("Trigger") { Layer::Triggers } else { Layer::Entities };
            let sized = ["dreamBlock", "zipMover"].contains(&id);
            let mut item = serde_json::json!({ "__name": id });
            if sized || id.starts_with("spikes") || id == "jumpThru" {
                (item["width"], item["height"]) = (8.into(), 8.into());
            }
            Some((layer, item))
        };
        Room::parse(Arc::new(alone(&plan.piece('3', false, template))), None)
    }

    fn solves(name: &str, dashes: u8) -> bool {
        let plans = all();
        let plan = plans.iter().find(|plan| plan.name == name).unwrap();
        let [from, to] = plan.ends().unwrap();
        Solver::new(&room(plan)).solve(from, to, dashes).is_some()
    }

    #[test]
    fn gaps_are_crossed_with_what_they_need() {
        assert!(solves("Jump a gap", 0));
        assert!(solves("Dash a gap", 1));
        assert!(!solves("Dash a gap", 0));
        assert!(solves("Dash up", 1));
    }

    #[test]
    fn walls_are_climbed() {
        assert!(solves("Climb", 0));
    }
}
