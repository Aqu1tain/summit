//! Dark rooms, and what gives light in them.

use eframe::egui::{vec2, Pos2, Rect, Vec2};
use serde_json::Value;

use crate::map::document::{child, children, number};
use crate::map::items::position;

/// Darkness the game gives to rooms marked as dark.
const DARK_ROOM: f32 = 0.75;
const USUAL: f32 = 0.05;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Light {
    pub at: Pos2,
    pub strength: f32,
    /// Fully lit up to the first distance, and not at all past the second.
    pub reach: [f32; 2],
}

/// What the player carries.
pub fn of_player(at: Pos2) -> Light {
    Light { at: at - vec2(0.0, 8.0), strength: 1.0, reach: [32.0, 64.0] }
}

/// How dark a room is in the game, from 0 to 1.
pub fn darkness(level: &Value, map: &Value) -> f32 {
    if level["dark"] == true {
        return DARK_ROOM;
    }
    child(map, "meta").and_then(|meta| number(meta, "DarknessAlpha")).unwrap_or(USUAL).clamp(0.0, 1.0)
}

/// Objects that shine on their own, as set in the code of the game.
pub fn lights(level: &Value, corner: Pos2) -> Vec<Light> {
    let light = |entity: &Value| {
        let (offset, strength, reach) = match entity["__name"].as_str()? {
            "torch" => (Vec2::ZERO, 1.0, [48.0, 64.0]),
            "templeMirrorPortal" => (Vec2::ZERO, 1.0, [32.0, 128.0]),
            "bonfire" => (vec2(0.0, -6.0), 1.0, [32.0, 64.0]),
            "hanginglamp" => (vec2(4.0, number(entity, "height")?.max(16.0) - 4.0), 1.0, [24.0, 48.0]),
            "lamp" => (vec2(0.0, -66.0), 1.0, [16.0, 48.0]),
            "resortLantern" => (Vec2::ZERO, 0.95, [32.0, 64.0]),
            "refill" | "infiniteStar" => (Vec2::ZERO, 1.0, [16.0, 48.0]),
            "booster" | "bigSpinner" => (Vec2::ZERO, 1.0, [16.0, 32.0]),
            "touchSwitch" => (Vec2::ZERO, 0.8, [16.0, 32.0]),
            "strawberry" | "goldenBerry" => (Vec2::ZERO, 1.0, [16.0, 24.0]),
            "key" => (Vec2::ZERO, 1.0, [32.0, 48.0]),
            "blackGem" | "fakeHeart" | "dreamHeart" | "theoCrystal" | "seeker" => {
                (Vec2::ZERO, 1.0, [32.0, 64.0])
            }
            "cassette" => (Vec2::ZERO, 0.4, [32.0, 64.0]),
            "towerviewer" => (vec2(-1.0, -11.0), 0.8, [16.0, 24.0]),
            "payphone" => (vec2(-6.0, -45.0), 1.0, [8.0, 96.0]),
            _ => return None,
        };
        Some(Light { at: corner + position(entity) + offset, strength, reach })
    };
    children(child(level, "entities")).iter().filter_map(light).collect()
}

/// Darkness left at a point once every light has done its part.
pub fn darkness_at(p: Pos2, darkness: f32, lights: &[Light]) -> f32 {
    let lit: f32 = lights
        .iter()
        .map(|light| {
            let [near, far] = light.reach;
            let left = 1.0 - ((p.distance(light.at) - near) / (far - near)).clamp(0.0, 1.0);
            light.strength * left * left * (3.0 - 2.0 * left)
        })
        .sum();
    darkness * (1.0 - lit.min(1.0))
}

/// Lights that reach a part of the map.
pub fn reaching(lights: Vec<Light>, area: Rect) -> Vec<Light> {
    lights.into_iter().filter(|light| area.expand(light.reach[1]).contains(light.at)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;
    use serde_json::json;

    #[test]
    fn torches_light_dark_rooms() {
        let level = json!({ "dark": true, "__children": [{ "__name": "entities", "__children": [
            { "__name": "torch", "x": 40, "y": 40 }, { "__name": "spinner", "x": 0, "y": 0 },
        ]}]});
        let map = json!({});
        let darkness = darkness(&level, &map);
        let lights = lights(&level, pos2(100.0, 0.0));
        assert_eq!(lights.len(), 1);
        assert_eq!(darkness_at(pos2(140.0, 40.0), darkness, &lights), 0.0);
        assert_eq!(darkness_at(pos2(300.0, 40.0), darkness, &lights), 0.75);
        let halfway = darkness_at(pos2(196.0, 40.0), darkness, &lights);
        assert!(halfway > 0.2 && halfway < 0.6, "{halfway}");
        assert!(reaching(lights, Rect::from_min_size(pos2(900.0, 0.0), vec2(10.0, 10.0))).is_empty());
    }
}
