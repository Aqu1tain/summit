//! How Madeline moves, to show where she can go. Numbers come from the code of Celeste 1.4.

use std::collections::BTreeSet;

use eframe::egui::{vec2, Rect, Vec2};
use serde_json::Value;

use crate::map::ground::Ground;

const STEP: f32 = 1.0 / 60.0;
const GRAVITY: f32 = 900.0;
const HALF_GRAVITY_BELOW: f32 = 40.0;
const MAX_FALL: f32 = 160.0;
const MAX_RUN: f32 = 90.0;
const AIR_ACCELERATION: f32 = 650.0;
const AIR_REDUCTION: f32 = 260.0;
const JUMP_HOLD: f32 = 0.2;
const DASH_SPEED: f32 = 240.0;
pub(super) const DASH_TIME: f32 = 0.15;
const AFTER_DASH: f32 = 160.0;
/// What landing out of a dash that goes down does to her speed.
const ULTRA: f32 = 1.2;
/// Seconds during which the speed lost against a wall comes back once it is passed.
const KEPT: f32 = 0.06;
/// How far she is moved aside rather than bump into a corner.
const CORNER: i32 = 4;

/// Two seconds and a half.
const FRAMES: usize = 150;
/// Frames between two moments at which a dash is tried.
const DASH_EVERY: usize = 4;
const DIAGONAL: f32 = std::f32::consts::FRAC_1_SQRT_2;
pub(super) const DIRECTIONS: [Vec2; 8] = [
    vec2(1.0, 0.0),
    vec2(DIAGONAL, -DIAGONAL),
    vec2(0.0, -1.0),
    vec2(-DIAGONAL, -DIAGONAL),
    vec2(-1.0, 0.0),
    vec2(-DIAGONAL, DIAGONAL),
    vec2(0.0, 1.0),
    vec2(DIAGONAL, DIAGONAL),
];

/// Side of the squares that tell where she can be.
pub const REACH_CELL: f32 = 4.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum State {
    Normal,
    /// Seconds left, or none for the bubble that only stops at walls.
    Dash { left: Option<f32>, toward: Vec2 },
    /// Thrown by a bumper.
    Launched,
}

/// Madeline in the air, by the middle of her feet.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Flight {
    pub(super) at: Vec2,
    pub(super) speed: Vec2,
    pub(super) state: State,
    /// Seconds during which the direction held does nothing.
    pub(super) forced: f32,
    /// Speed kept while jump is held, and for how long.
    pub(super) rising: (f32, f32),
    /// Speed she had before a wall, and for how long it can come back.
    pub(super) kept: (f32, f32),
    /// Her last dash went down and aside, and she has not landed since.
    pub(super) dives: bool,
    pub(super) crouched: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    Landed,
    Died,
    LeftRoom,
    StillFlying,
}

/// Which buttons are held.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    Left,
    Straight,
    Right,
    Dash,
}

pub struct Path {
    pub way: Way,
    pub points: Vec<Vec2>,
    pub end: End,
}

/// A flight about to start.
#[derive(Debug, Clone, Copy)]
pub struct Launch {
    pub way: Way,
    flight: Flight,
    /// Direction held, from left to right.
    held: f32,
    /// Whether a dash is left for the rest of the flight.
    can_dash: bool,
}

/// What starts from an object.
pub fn launches(item: &Value, at: Vec2, dashes: bool) -> Vec<Launch> {
    let held = [(Way::Left, -1.0), (Way::Straight, 0.0), (Way::Right, 1.0)];
    let thrown = |offset: Vec2, speed: Vec2, forced: f32| {
        let launch = |(way, held)| {
            Launch { way, flight: Flight::thrown(at + offset, speed, forced), held, can_dash: dashes }
        };
        held.map(launch).to_vec()
    };
    let dashed = |offset: Vec2, lasts: Option<f32>, can_dash: bool| {
        let dash = |toward: Vec2| {
            let flight = Flight::thrown(at + offset, Vec2::ZERO, 0.0).dashing(toward, lasts);
            Launch { way: Way::Dash, flight, held: sign(toward.x), can_dash }
        };
        DIRECTIONS.map(dash).to_vec()
    };
    match item["__name"].as_str().unwrap_or_default() {
        "spring" => thrown(vec2(0.0, -6.0), vec2(0.0, -185.0), 0.0),
        "wallSpringLeft" => thrown(vec2(10.0, 5.0), vec2(240.0, -140.0), 0.3),
        "wallSpringRight" => thrown(vec2(-10.0, 5.0), vec2(-240.0, -140.0), 0.3),
        "player" => {
            let jumps = held.map(|(way, x)| Launch { way, flight: Flight::jump(at, x), held: x, can_dash: dashes });
            let dash = if dashes { dashed(Vec2::ZERO, Some(DASH_TIME), false) } else { Vec::new() };
            jumps.into_iter().chain(dash).collect()
        }
        "booster" => dashed(vec2(0.0, 6.0), (item["red"] != true).then_some(DASH_TIME), dashes),
        "refill" if dashes => dashed(vec2(0.0, 6.0), Some(DASH_TIME), item["twoDash"] == true),
        "bigSpinner" => held
            .map(|(way, x)| Launch { way, flight: Flight::bumped(at, x), held: x, can_dash: dashes })
            .to_vec(),
        _ => Vec::new(),
    }
}

fn sign(value: f32) -> f32 {
    if value.abs() < 0.01 { 0.0 } else { value.signum() }
}

impl Launch {
    pub fn follow(self, ground: &Ground) -> Path {
        let Launch { way, mut flight, held, .. } = self;
        let mut points = vec![flight.at];
        for _ in 0..FRAMES {
            let end = flight.step(held, ground);
            points.push(flight.at);
            if let Some(end) = end {
                return Path { way, points, end };
            }
        }
        Path { way, points, end: End::StillFlying }
    }
}

impl Flight {
    pub(super) fn thrown(at: Vec2, speed: Vec2, forced: f32) -> Self {
        Self {
            at,
            speed,
            state: State::Normal,
            forced,
            rising: (speed.y, JUMP_HOLD),
            kept: (0.0, 0.0),
            dives: false,
            crouched: false,
        }
    }

    pub(super) fn jump(at: Vec2, direction: f32) -> Self {
        Self::thrown(at, vec2(direction * (MAX_RUN + 40.0), -105.0), 0.0)
    }

    fn bumped(at: Vec2, direction: f32) -> Self {
        let toward = if direction == 0.0 { vec2(0.0, -1.0) } else { vec2(direction, 0.0) };
        let mut flight = Self::thrown(at + toward * 16.0 + vec2(0.0, 5.0), toward * 280.0, 0.0);
        flight.speed = vec2(flight.speed.x * 1.2, flight.speed.y.min(-150.0));
        flight.rising = (0.0, 0.0);
        flight.state = State::Launched;
        flight
    }

    pub(super) fn dashing(mut self, toward: Vec2, left: Option<f32>) -> Self {
        let kept = self.speed.x;
        self.speed = toward * DASH_SPEED;
        if kept.signum() == self.speed.x.signum() && kept.abs() > self.speed.x.abs() && toward.x != 0.0 {
            self.speed.x = kept;
        }
        self.state = State::Dash { left, toward };
        self.forced = 0.0;
        self.rising = (0.0, 0.0);
        self.dives = toward.x != 0.0 && toward.y > 0.0;
        self
    }

    fn accelerate(&mut self, held: f32, in_dream: bool) {
        match &mut self.state {
            State::Normal => {
                let toward = if self.forced > 0.0 { sign(self.speed.x) } else { held };
                let too_fast = self.speed.x.abs() > MAX_RUN && self.speed.x.signum() == toward;
                let change = if too_fast { AIR_REDUCTION } else { AIR_ACCELERATION };
                self.speed.x = approach(self.speed.x, toward * MAX_RUN, change * STEP);
                let light = self.speed.y.abs() < HALF_GRAVITY_BELOW;
                let gravity = if light { GRAVITY * 0.5 } else { GRAVITY };
                self.speed.y = approach(self.speed.y, MAX_FALL, gravity * STEP);
                if self.rising.1 > 0.0 {
                    self.speed.y = self.speed.y.min(self.rising.0);
                }
            }
            State::Dash { left: Some(left), toward } if !in_dream => {
                *left -= STEP;
                if *left <= 0.0 {
                    if toward.y <= 0.01 {
                        self.speed = *toward * AFTER_DASH;
                        self.speed.y *= 0.75;
                    }
                    self.state = State::Normal;
                }
            }
            State::Dash { .. } => {}
            State::Launched => {
                let gravity = if self.speed.y < 0.0 { GRAVITY * 0.5 } else { GRAVITY * 0.25 };
                self.speed.y = approach(self.speed.y, MAX_FALL, gravity * STEP);
                self.speed.x = approach(self.speed.x, 0.0, 200.0 * STEP);
                if self.speed.length() < 220.0 {
                    self.state = State::Normal;
                }
            }
        }
        self.forced -= STEP;
        self.rising.1 -= STEP;
    }

    /// Goes on for a frame.
    pub(super) fn step(&mut self, held: f32, ground: &Ground) -> Option<End> {
        let dashes = matches!(self.state, State::Dash { .. });
        let in_dream = dashes && ground.in_dream(self.at);
        self.recover(ground);
        self.accelerate(held, in_dream);
        let red = matches!(self.state, State::Dash { left: None, .. });
        let blocked = self.slide(ground, dashes);
        if blocked && red {
            self.state = State::Normal;
        }
        if in_dream && !ground.in_dream(self.at) {
            self.state = State::Normal;
        }
        if ground.hurts(self.body(self.at), self.speed) {
            return Some(End::Died);
        }
        ground.beyond(self.at).or_else(|| self.stands(ground, dashes).then_some(End::Landed))
    }

    pub(super) fn body(&self, at: Vec2) -> Rect {
        Ground::body_of(at, self.crouched)
    }

    /// Gives back the speed lost against a wall that is no longer there.
    fn recover(&mut self, ground: &Ground) {
        let (speed, left) = self.kept;
        if left <= 0.0 {
            return;
        }
        let blocked = ground.hits(self.body(self.at + vec2(speed.signum(), 0.0)), false);
        let turned = sign(self.speed.x) == -speed.signum();
        if !blocked && !turned {
            self.speed.x = speed;
        }
        self.kept.1 = if blocked && !turned { left - STEP } else { 0.0 };
    }

    fn stands(&self, ground: &Ground, dashes: bool) -> bool {
        let falls = self.speed.y >= 0.0 && !dashes;
        falls && ground.holds(self.at)
    }

    fn land(&mut self) {
        if !std::mem::take(&mut self.dives) {
            return;
        }
        self.speed.x *= ULTRA;
        self.crouched = true;
        if let State::Dash { toward, .. } = &mut self.state {
            *toward = vec2(toward.x.signum(), 0.0);
        }
    }

    /// Moves pixel by pixel, one axis after the other. Tells whether something was in the way.
    fn slide(&mut self, ground: &Ground, dashes: bool) -> bool {
        let mut blocked = false;
        let mut left = self.speed.x * STEP;
        while left != 0.0 {
            let by = left.clamp(-1.0, 1.0);
            let next = self.at + vec2(by, 0.0);
            if !ground.hits(self.body(next), dashes) {
                self.at = next;
                left -= by;
                continue;
            }
            let beside = (1..=CORNER).flat_map(|i| [-i, i]).map(|y| next + vec2(0.0, y as f32));
            let free = beside.into_iter().find(|place| !ground.hits(self.body(*place), dashes));
            match free.filter(|_| dashes && self.speed.y == 0.0) {
                Some(place) => self.at = place,
                None => {
                    if self.kept.1 <= 0.0 {
                        self.kept = (self.speed.x, KEPT);
                    }
                    self.speed.x = 0.0;
                    blocked = true;
                    break;
                }
            }
            left -= by;
        }
        let mut left = self.speed.y * STEP;
        while left != 0.0 {
            let by = left.clamp(-1.0, 1.0);
            let next = self.at + vec2(0.0, by);
            if by > 0.0 && ground.platform_between(self.at, next) {
                self.land();
                break;
            }
            if !ground.hits(self.body(next), dashes) {
                self.at = next;
                left -= by;
                continue;
            }
            let side = self.speed.x;
            let beside = (1..=CORNER).flat_map(|i| [-i, i]).filter(|i| *i as f32 * side >= 0.0);
            let free = beside.map(|x| next + vec2(x as f32, 0.0)).find(|place| !ground.hits(self.body(*place), dashes));
            match free.filter(|_| by < 0.0) {
                Some(place) => self.at = place,
                None => {
                    if by > 0.0 {
                        self.land();
                    }
                    self.speed.y = self.speed.y.max(0.0);
                    self.rising.1 = 0.0;
                    blocked = true;
                    break;
                }
            }
            left -= by;
        }
        blocked
    }
}

/// A jump to the right until she is as low as she was, with some of the usual gravity.
pub fn arc(gravity: f32) -> Vec<Vec2> {
    let (mut at, mut speed, mut rising) = (Vec2::ZERO, vec2(MAX_RUN + 40.0, -105.0), JUMP_HOLD);
    let mut points = vec![at];
    while at.y <= 0.0 && points.len() < FRAMES * 2 {
        let light = if speed.y.abs() < HALF_GRAVITY_BELOW { 0.5 } else { 1.0 };
        speed.x = approach(speed.x, MAX_RUN, AIR_REDUCTION * STEP);
        speed.y = approach(speed.y, MAX_FALL * gravity, GRAVITY * light * gravity * STEP);
        if rising > 0.0 {
            speed.y = speed.y.min(-105.0);
        }
        rising -= STEP;
        at += speed * STEP;
        points.push(at);
    }
    points
}

/// Everywhere she can be with these flights and a dash at any time, by cells of the room.
pub fn reach(launches: &[Launch], ground: &Ground) -> BTreeSet<(i32, i32)> {
    let mut reached = BTreeSet::new();
    let mut visit = |at: Vec2| {
        let middle = at - vec2(0.0, 5.0);
        reached.insert(((middle.y / REACH_CELL).floor() as i32, (middle.x / REACH_CELL).floor() as i32));
    };
    for &Launch { mut flight, held, can_dash, .. } in launches {
        for frame in 0..FRAMES {
            let busy = matches!(flight.state, State::Dash { left: Some(_), .. });
            if can_dash && !busy && frame % DASH_EVERY == 0 {
                for toward in DIRECTIONS {
                    for after in [-1.0, 0.0, 1.0] {
                        let mut dash = flight.dashing(toward, Some(DASH_TIME));
                        for _ in frame..FRAMES {
                            let end = dash.step(after, ground);
                            if end == Some(End::Died) {
                                break;
                            }
                            visit(dash.at);
                            if end.is_some() {
                                break;
                            }
                        }
                    }
                }
            }
            let end = flight.step(held, ground);
            if end == Some(End::Died) {
                break;
            }
            visit(flight.at);
            if end.is_some() {
                break;
            }
        }
    }
    reached
}

fn approach(value: f32, target: f32, step: f32) -> f32 {
    if value < target {
        (value + step).min(target)
    } else {
        (value - step).max(target)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Hitbox {
    Circle { center: Vec2, radius: f32 },
    Box { min: Vec2, size: Vec2 },
}

/// Shapes the game checks, from the position of the object. Sizes come from the object itself.
pub fn hitboxes(name: &str, width: f32, height: f32) -> Vec<Hitbox> {
    let circle = |radius, y| Hitbox::Circle { center: vec2(0.0, y), radius };
    let area = |x, y, width, height| Hitbox::Box { min: vec2(x, y), size: vec2(width, height) };
    match name {
        "spinner" => vec![circle(6.0, 0.0), area(-8.0, -3.0, 16.0, 4.0)],
        "trackSpinner" | "rotateSpinner" | "fireBall" => vec![circle(6.0, 0.0)],
        "bigSpinner" => vec![circle(12.0, 0.0)],
        "booster" => vec![circle(10.0, 2.0)],
        "refill" | "touchSwitch" => vec![area(-8.0, -8.0, 16.0, 16.0)],
        "strawberry" | "goldenBerry" => vec![area(-7.0, -7.0, 14.0, 14.0)],
        "infiniteStar" => vec![area(-10.0, -10.0, 20.0, 20.0)],
        "spring" => vec![area(-8.0, -6.0, 16.0, 6.0)],
        "wallSpringLeft" => vec![area(0.0, -8.0, 6.0, 16.0)],
        "wallSpringRight" => vec![area(-6.0, -8.0, 6.0, 16.0)],
        "spikesUp" => vec![area(0.0, -3.0, width, 3.0)],
        "spikesDown" => vec![area(0.0, 0.0, width, 3.0)],
        "spikesLeft" => vec![area(-3.0, 0.0, 3.0, height)],
        "spikesRight" => vec![area(0.0, 0.0, 3.0, height)],
        "jumpThru" => vec![area(0.0, 0.0, width, 5.0)],
        "player" => vec![area(-4.0, -11.0, 8.0, 11.0)],
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn fly(name: &str, way: Way, ground: &Ground) -> Path {
        let item = json!({ "__name": name });
        let launches = launches(&item, vec2(400.0, 400.0), true);
        launches.into_iter().find(|launch| launch.way == way).unwrap().follow(ground)
    }

    fn height(path: &Path) -> f32 {
        path.points[0].y - path.points.iter().map(|p| p.y).fold(f32::MAX, f32::min)
    }

    fn open() -> Ground {
        Ground::empty(vec2(4000.0, 4000.0))
    }

    #[test]
    fn a_held_jump_clears_three_tiles_but_not_four() {
        let height = height(&fly("player", Way::Straight, &open()));
        assert!((24.0..32.0).contains(&height), "{height}");
    }

    #[test]
    fn springs_go_higher_than_jumps() {
        let [spring, jump] = ["spring", "player"].map(|name| height(&fly(name, Way::Straight, &open())));
        assert!(spring > jump * 1.8);
    }

    #[test]
    fn wall_springs_push_away_from_the_wall() {
        let pushed = fly("wallSpringLeft", Way::Left, &open());
        assert!(pushed.points[15].x > pushed.points[0].x + 40.0, "the direction held is ignored at first");
    }

    #[test]
    fn falls_are_limited() {
        let fall = fly("player", Way::Straight, &open()).points;
        let last = fall[fall.len() - 1].y - fall[fall.len() - 2].y;
        assert!((last - MAX_FALL * STEP).abs() < 0.001);
    }

    #[test]
    fn a_dash_goes_five_tiles_then_slows_down() {
        let dash = fly("player", Way::Dash, &open());
        let along = |frame: usize| dash.points[frame].x - dash.points[0].x;
        assert!((32.0..40.0).contains(&along(9)), "{}", along(9));
        assert!(along(20) - along(19) < 3.0);
    }

    #[test]
    fn red_bubbles_only_stop_at_walls() {
        let bubble = json!({ "__name": "booster", "red": true });
        let mut ground = open();
        ground.add_solid(eframe::egui::Rect::from_min_size(eframe::egui::pos2(800.0, 0.0), vec2(8.0, 4000.0)));
        let path = launches(&bubble, vec2(400.0, 400.0), true)[0].follow(&ground);
        assert!((path.points[90].x - 760.0).abs() < 5.0, "{}", path.points[90].x);
        let farthest = path.points.iter().map(|p| p.x).fold(0.0, f32::max);
        assert!((795.0..=796.0).contains(&farthest), "{farthest}");
    }

    #[test]
    fn a_dash_reaches_further_than_a_jump() {
        let item = json!({ "__name": "player" });
        let far = |dashes| {
            let launches = launches(&item, vec2(400.0, 400.0), dashes);
            reach(&launches, &open()).into_iter().map(|(y, _)| -y).max().unwrap()
        };
        assert!(far(true) > far(false) + 8);
    }

    #[test]
    fn jumps_last_longer_in_space() {
        let far = |gravity: f32| arc(gravity).last().unwrap().x;
        assert!(far(0.6) > far(1.0) * 1.3);
    }
}
