//! Effects made of particles, moved the way the game does.

use std::f32::consts::{FRAC_PI_2, TAU};

use eframe::egui::{vec2, Color32, Rect, Vec2};

use crate::data::celeste_atlas::{Atlas, Image};

const PETAL: Color32 = Color32::from_rgb(255, 58, 163);
const SNOW_IN_FRONT: [Color32; 2] = [Color32::WHITE, Color32::from_rgb(100, 149, 237)];
const SNOW_BEHIND: [Color32; 2] = [Color32::from_rgb(51, 51, 51), Color32::from_rgb(26, 51, 128)];

/// What an effect shows through the game's camera, for those that are known.
pub fn images(effect: &str, view: Rect, time: f32, atlas: &Atlas) -> Vec<Image> {
    match effect {
        "petals" => petals(view, time, atlas),
        "snowFg" => snow(view, time, atlas, SNOW_IN_FRONT, [120.0, 300.0]),
        "snowBg" => snow(view, time, atlas, SNOW_BEHIND, [40.0, 100.0]),
        _ => Vec::new(),
    }
}

/// Always the same number between two bounds for a particle and one of its traits.
fn chance(particle: u32, what: u32, [min, max]: [f32; 2]) -> f32 {
    let mut seed = particle.wrapping_mul(0x9E37_79B9) ^ what.wrapping_mul(0x85EB_CA6B);
    seed = (seed ^ (seed >> 15)).wrapping_mul(0x2C1B_3C6D);
    seed = (seed ^ (seed >> 12)).wrapping_mul(0x297A_2D39);
    min + (max - min) * ((seed ^ (seed >> 15)) as f32 / u32::MAX as f32)
}

/// Particles leaving one side of the view come back from the other.
fn wrapped(position: Vec2, view: Rect, size: Vec2) -> Vec2 {
    let p = position - view.min.to_vec2();
    vec2(p.x.rem_euclid(size.x), p.y.rem_euclid(size.y))
}

fn petals(view: Rect, time: f32, atlas: &Atlas) -> Vec<Image> {
    const AREA: Vec2 = Vec2::new(352.0, 212.0);
    let Some(petal) = atlas.sprite("particles/petal") else { return Vec::new() };
    let image = |i: u32| {
        let fallen = chance(i, 2, [6.0, 16.0]) * time;
        let start = vec2(chance(i, 0, [0.0, AREA.x]), chance(i, 1, [0.0, AREA.y]));
        let turned = chance(i, 3, [0.0, TAU]) + chance(i, 4, [8.0, 12.0]) * 0.2 * time;
        let sway = chance(i, 5, [0.3, 0.6]) * FRAC_PI_2;
        let angle = FRAC_PI_2 + (turned * sway).sin();
        let at = wrapped(start + vec2(0.0, fallen), view, AREA) - Vec2::splat(16.0);
        let at = view.min + at + Vec2::angled(angle) * 4.0;
        petal.centered_image(at, Vec2::splat(1.0), angle - 0.8).tinted(PETAL)
    };
    (0..40).map(image).collect()
}

fn snow(
    view: Rect,
    time: f32,
    atlas: &Atlas,
    colors: [Color32; 2],
    speeds: [f32; 2],
) -> Vec<Image> {
    let image = |i: u32| {
        let speed = chance(i, 2, speeds);
        let phase = chance(i, 3, [0.0, TAU]);
        let start = vec2(chance(i, 0, [0.0, view.width()]), chance(i, 1, [0.0, view.height()]));
        let moved = vec2(-speed * time, speed * 0.2 * (phase.cos() - (phase + time).cos()));
        let at = view.min + wrapped(start + moved, view, view.size());
        let flake = Rect::from_center_size(at, Vec2::splat(1.0));
        atlas.white().fitted(flake).tinted(colors[i as usize % 2])
    };
    (0..60).map(image).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;

    #[test]
    fn particles_stay_in_view() {
        let view = Rect::from_min_size(pos2(-500.0, 40.0), vec2(320.0, 180.0));
        for i in 0..200 {
            let position = vec2(chance(i, 0, [-900.0, 900.0]), chance(i, 1, [-900.0, 900.0]));
            let p = wrapped(position, view, view.size());
            assert!(Rect::from_min_size(pos2(0.0, 0.0), view.size()).contains(p.to_pos2()));
        }
    }
}
