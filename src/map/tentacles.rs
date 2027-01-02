//! The hair that blocks the way in Reflection, as it waits for the player. Numbers come
//! from the code of Celeste 1.4.

use eframe::egui::{vec2, Color32, Pos2, Rect, Vec2};
use serde_json::Value;

use crate::data::celeste_atlas::{Atlas, Image, Sprite};
use crate::map::document::{child, children, number};
use crate::map::items::position;
use crate::map::weather::{chance, pick};

/// Depth, color and distance to the nodes of each layer, from front to back.
const LAYERS: [(f32, Color32, f32); 4] = [
    (-1_000_000.0, Color32::from_rgb(63, 42, 79), 110.0),
    (8990.0, Color32::from_rgb(123, 53, 85), 80.0),
    (10010.0, Color32::from_rgb(102, 40, 71), 50.0),
    (10011.0, Color32::from_rgb(73, 38, 50), 20.0),
];
const WIDTH: f32 = 440.0;
const JOINTS: u32 = 10;

#[derive(Default)]
pub struct Hair {
    /// Depth and images of each layer.
    pub layers: Vec<(f32, Vec<Image>)>,
    /// Entities shown this way rather than with an icon.
    pub entities: Vec<usize>,
}

/// What of the hair of a room shows in `view`.
pub fn in_room(level: &Value, corner: Pos2, player: Pos2, view: Rect, time: f32, atlas: &Atlas) -> Hair {
    let (arms, fillers) = (atlas.frames("scenery/tentacles/arms"), atlas.frames("scenery/tentacles/filler"));
    if arms.is_empty() || fillers.is_empty() {
        return Hair::default();
    }
    let mut hair = Hair::default();
    let entities = children(child(level, "entities")).iter().enumerate();
    for (index, entity) in entities.filter(|(_, entity)| entity["__name"] == "tentacles") {
        hair.entities.push(index);
        let nodes = children(Some(entity)).iter().filter(|child| child["__name"] == "node");
        let nodes: Vec<Pos2> =
            std::iter::once(entity).chain(nodes).map(|node| corner + position(node)).collect();
        let Some((at, outwards)) = waiting_at(entity, &nodes, player) else { continue };
        for (layer, (depth, color, back)) in LAYERS.into_iter().enumerate().rev() {
            let seed = index as u32 * 1000 + layer as u32 * 200;
            let strands = Strands { at: at - outwards * back, outwards, player, time, color, seed };
            let mut images = strands.images(&arms, &fillers);
            images.retain(|image| Rect::from_points(&image.corners).intersects(view));
            hair.layers.push((depth, images));
        }
    }
    hair
}

/// Where the hair stands and which way it points: it goes from node to node as the player
/// comes close, and is gone past the last one.
fn waiting_at(entity: &Value, nodes: &[Pos2], player: Pos2) -> Option<(Pos2, Vec2)> {
    let fear = match entity["fear_distance"].as_str() {
        Some("close") => 16.0,
        Some("medium") => 40.0,
        Some("far") => 80.0,
        _ => 0.0,
    };
    let slides = number(entity, "slide_until").unwrap_or_default() as usize;
    let mut outwards = (*nodes.first()? - *nodes.get(1)?).normalized();
    let mut reached = 0;
    while reached + 1 < nodes.len() {
        let ahead = (player - nodes[reached]).dot(outwards);
        let close = if reached < slides { ahead.abs() < 32.0 } else { ahead.max(0.0) < fear };
        if !close {
            break;
        }
        reached += 1;
        outwards = (nodes[reached - 1] - nodes[reached]).normalized();
    }
    if reached + 1 == nodes.len() {
        return None;
    }
    if reached < slides {
        let ahead = (player - nodes[reached]).dot(outwards);
        return Some((nodes[reached] + outwards * (ahead - 190.0), outwards));
    }
    Some((nodes[reached], outwards))
}

struct Strands {
    at: Pos2,
    outwards: Vec2,
    player: Pos2,
    time: f32,
    color: Color32,
    seed: u32,
}

impl Strands {
    fn images(&self, arms: &[Sprite], fillers: &[Sprite]) -> Vec<Image> {
        let across = vec2(-self.outwards.y, self.outwards.x);
        let facing = self.at + across * (self.player - self.at).dot(across).clamp(-200.0, 200.0);
        let (mut drawn, mut covered) = (Vec::new(), 0.0);
        for i in (0..100).map(|i| self.seed + i) {
            if covered >= WIDTH {
                break;
            }
            let wide = chance(i, 0, [4.0, 20.0]);
            let root = self.at + across * (wide * 0.5 + covered - WIDTH / 2.0);
            let root = root + self.outwards * (root - facing).length() * 0.6;
            let half = -across * (wide * 0.5 + 2.0);
            let behind = self.outwards * 240.0;
            let filler = pick(i, 1, fillers);
            let corners = [root + half, root + half * 1.5 - behind, root - half * 1.5 - behind, root - half];
            drawn.push(self.piece(&filler, Rect::from_min_size(Pos2::ZERO, filler.size), corners));
            self.strand(i, root, half, &pick(i, 2, arms), &mut drawn);
            covered += wide;
        }
        drawn
    }

    fn strand(&self, i: u32, root: Pos2, half: Vec2, arm: &Sprite, drawn: &mut Vec<Image>) {
        let (joint, phase) = (chance(i, 3, [3.2, 9.6]), chance(i, 4, [0.0, 1.0]));
        let wide = (arm.size.x / JOINTS as f32).floor();
        let (mut from, mut side) = (root, half);
        for n in 1..=JOINTS {
            let along = n as f32 / JOINTS as f32;
            let wave = self.time * phase * 1.1_f32.powi(n as i32) * 2.0 + phase * 3.0 + n as f32 * 0.05;
            let sway = half.normalized() * wave.sin() * (2.0 + 4.0 * along);
            let to = from + self.outwards * joint + sway;
            let thinner = half * (1.0 - along);
            let part = Rect::from_min_size(
                Pos2::new(wide * (JOINTS - n) as f32, 0.0),
                vec2(wide, arm.size.y),
            );
            drawn.push(self.piece(arm, part, [to - thinner, from - side, from + side, to + thinner]));
            (from, side) = (to, thinner);
        }
    }

    fn piece(&self, sprite: &Sprite, part: Rect, corners: [Pos2; 4]) -> Image {
        Image { corners, ..sprite.region_image(part, part).tinted(self.color) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;
    use serde_json::json;

    #[test]
    fn hair_backs_away_from_the_player_until_it_is_gone() {
        let nodes = [pos2(0.0, 0.0), pos2(-100.0, 0.0), pos2(-200.0, 0.0)];
        let hair = json!({ "fear_distance": "medium" });
        let at = |x: f32| waiting_at(&hair, &nodes, pos2(x, 5.0)).map(|(at, _)| at.x);
        assert_eq!(at(90.0), Some(0.0));
        assert_eq!(at(20.0), Some(-100.0));
        assert_eq!(at(-90.0), None);
    }
}
