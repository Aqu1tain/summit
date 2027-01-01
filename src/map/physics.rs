//! How Madeline moves, to show where she can land.

use eframe::egui::{vec2, Vec2};

const STEP: f32 = 1.0 / 60.0;
const GRAVITY: f32 = 900.0;
const HALF_GRAVITY_BELOW: f32 = 40.0;
const MAX_FALL: f32 = 160.0;
const MAX_RUN: f32 = 90.0;
const AIR_ACCELERATION: f32 = 650.0;
const AIR_REDUCTION: f32 = 260.0;
const JUMP_HOLD: f32 = 0.2;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Launch {
    pub speed: Vec2,
    /// Seconds during which the direction held does nothing.
    pub forced: f32,
}

/// What a launcher does to the player, from its name in the map.
pub fn launch_of(name: &str) -> Option<Launch> {
    let (speed, forced) = match name {
        "spring" => (vec2(0.0, -185.0), 0.0),
        "wallSpringLeft" => (vec2(240.0, -140.0), 0.3),
        "wallSpringRight" => (vec2(-240.0, -140.0), 0.3),
        "player" => (vec2(0.0, -105.0), 0.0),
        _ => return None,
    };
    Some(Launch { speed, forced })
}

/// Path of the player's feet from the launch, holding jump and a direction (-1, 0 or 1).
pub fn path(launch: Launch, direction: f32, seconds: f32) -> Vec<Vec2> {
    let mut position = Vec2::ZERO;
    let mut speed = launch.speed;
    if launch.forced == 0.0 && launch.speed.y == -105.0 {
        speed.x += direction * 40.0 + direction * MAX_RUN;
    }
    let mut points = vec![position];
    for frame in 0..(seconds / STEP) as usize {
        let time = frame as f32 * STEP;
        let toward = if time < launch.forced { speed.x.signum() } else { direction };
        let wanted = toward * MAX_RUN;
        let too_fast = speed.x.abs() > MAX_RUN && speed.x.signum() == toward;
        let change = if too_fast { AIR_REDUCTION } else { AIR_ACCELERATION };
        speed.x = approach(speed.x, wanted, change * STEP);

        let gravity = if speed.y.abs() < HALF_GRAVITY_BELOW { GRAVITY * 0.5 } else { GRAVITY };
        speed.y = approach(speed.y, MAX_FALL, gravity * STEP);
        if time < JUMP_HOLD {
            speed.y = speed.y.min(launch.speed.y);
        }
        position += speed * STEP;
        points.push(position);
    }
    points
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

    fn height(name: &str) -> f32 {
        let path = path(launch_of(name).unwrap(), 0.0, 2.0);
        -path.iter().map(|p| p.y).fold(0.0, f32::min)
    }

    #[test]
    fn a_held_jump_clears_three_tiles_but_not_four() {
        assert!((24.0..32.0).contains(&height("player")), "{}", height("player"));
    }

    #[test]
    fn springs_go_higher_than_jumps() {
        assert!(height("spring") > height("player") * 1.8);
    }

    #[test]
    fn wall_springs_push_away_from_the_wall() {
        let pushed = path(launch_of("wallSpringLeft").unwrap(), -1.0, 0.25);
        assert!(pushed.last().unwrap().x > 40.0, "the direction held is ignored at first");
    }

    #[test]
    fn falls_are_limited() {
        let fall = path(launch_of("player").unwrap(), 0.0, 3.0);
        let last = fall[fall.len() - 1].y - fall[fall.len() - 2].y;
        assert!((last - MAX_FALL * STEP).abs() < 0.001);
    }
}
