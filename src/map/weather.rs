//! Effects behind and in front of rooms, moved the way the game does. Numbers come
//! from the code of Celeste 1.4, and chance is the same each time a map is shown.

use std::f32::consts::{FRAC_PI_2, TAU};

use eframe::egui::{pos2, vec2, Color32, Pos2, Rect, Vec2};
use serde_json::Value;

use crate::data::celeste_atlas::{Atlas, Image, Sprite};
use crate::map::document::number;
use crate::map::room::color_of;

const PETAL: Color32 = Color32::from_rgb(255, 58, 163);
const TEAL: Color32 = Color32::from_rgb(0, 128, 128);
const SNOW_IN_FRONT: [Color32; 2] = [Color32::WHITE, Color32::from_rgb(100, 149, 237)];
const SNOW_BEHIND: [Color32; 2] = [Color32::from_rgb(51, 51, 51), Color32::from_rgb(26, 51, 128)];
const STARDUST: [Color32; 3] =
    [Color32::from_rgb(76, 204, 239), Color32::from_rgb(242, 67, 189), Color32::from_rgb(66, 241, 221)];
const CORE: [Color32; 2] = [Color32::WHITE, Color32::from_rgb(216, 186, 248)];
const HEAT: [Color32; 2] = [Color32::RED, Color32::from_rgb(255, 165, 0)];
const REFLECTION: Color32 = Color32::from_rgb(245, 43, 99);
const BOSS: [Color32; 4] = [
    Color32::from_rgb(3, 12, 27),
    Color32::from_rgb(11, 3, 27),
    Color32::from_rgb(27, 3, 25),
    Color32::from_rgb(15, 3, 1),
];
const AURORA: [Color32; 4] = [
    Color32::from_rgb(45, 224, 121),
    Color32::from_rgb(98, 244, 246),
    Color32::from_rgb(69, 188, 46),
    Color32::from_rgb(56, 86, 240),
];
const AURORA_SKY: [Color32; 2] = [Color32::from_rgb(2, 8, 37), Color32::from_rgb(23, 12, 47)];
const HOLE: Color32 = Color32::from_rgb(81, 42, 139);

/// An image whose corners can have colors of their own.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quad {
    pub image: Image,
    pub colors: [Color32; 4],
}

impl From<Image> for Quad {
    fn from(image: Image) -> Self {
        Self { image, colors: [image.tint; 4] }
    }
}

/// What the effect is drawn with: the game's camera, the time and the wind of the room.
pub struct Scene<'a> {
    pub view: Rect,
    pub time: f32,
    pub wind: f32,
    /// Where the player would be.
    pub player: Pos2,
    pub atlas: &'a Atlas,
}

pub fn quads(style: &Value, scene: &Scene) -> Vec<Quad> {
    match style["__name"].as_str().unwrap_or_default() {
        "petals" => scene.petals(),
        "snowFg" => scene.snow(SNOW_IN_FRONT, [120.0, 300.0]),
        "snowBg" => scene.snow(SNOW_BEHIND, [40.0, 100.0]),
        "windsnow" => scene.wind_snow(),
        "rain" => scene.rain(),
        "stars" => scene.stars(),
        "dreamstars" => scene.dream_stars(),
        "stardust" => scene.fireflies(&STARDUST, [4.0, 14.0]),
        "corestarsfg" => scene.fireflies(&CORE, [2.0, 5.0]),
        "mirrorfg" => scene.fireflies(&[Color32::RED], [4.0, 14.0]),
        "reflectionfg" => scene.fireflies(&[REFLECTION], [4.0, 14.0]),
        "heatwave" => scene.fireflies(&HEAT, [4.0, 14.0]),
        "planets" => scene.planets(style),
        "starfield" => scene.starfield(style),
        "northernlights" => scene.northern_lights(),
        "godrays" => scene.god_rays(),
        "bossStarField" => scene.boss_stars(),
        "blackhole" => scene.black_hole(),
        "tentacles" => scene.tentacles(style),
        _ => Vec::new(),
    }
}

/// Always the same number between two bounds for a particle and one of its traits.
pub fn chance(particle: u32, what: u32, [min, max]: [f32; 2]) -> f32 {
    let mut seed = particle.wrapping_mul(0x9E37_79B9) ^ what.wrapping_mul(0x85EB_CA6B);
    seed = (seed ^ (seed >> 15)).wrapping_mul(0x2C1B_3C6D);
    seed = (seed ^ (seed >> 12)).wrapping_mul(0x297A_2D39);
    min + (max - min) * ((seed ^ (seed >> 15)) as f32 / u32::MAX as f32)
}

pub fn pick<T: Copy>(particle: u32, what: u32, among: &[T]) -> T {
    let index = chance(particle, what, [0.0, among.len() as f32]) as usize;
    among[index.min(among.len() - 1)]
}

/// Dims a color as the game does, transparency included.
fn faded(color: Color32, strength: f32) -> Color32 {
    let scale = |channel: u8| (f32::from(channel) * strength.clamp(0.0, 1.0)).round() as u8;
    let [r, g, b, a] = color.to_array().map(scale);
    Color32::from_rgba_premultiplied(r, g, b, a)
}

fn mixed(from: Color32, to: Color32, amount: f32) -> Color32 {
    let mix = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * amount).round() as u8;
    let (a, b) = (from.to_array(), to.to_array());
    Color32::from_rgba_premultiplied(mix(a[0], b[0]), mix(a[1], b[1]), mix(a[2], b[2]), mix(a[3], b[3]))
}

impl Scene<'_> {
    /// Where a particle is on screen: leaving one side brings it back from the other.
    fn wrapped(&self, position: Vec2, scroll: Vec2, size: Vec2, margin: Vec2) -> Pos2 {
        let p = position - self.view.min.to_vec2() * scroll;
        self.view.min + vec2(p.x.rem_euclid(size.x), p.y.rem_euclid(size.y)) - margin
    }

    fn somewhere(&self, i: u32, size: Vec2) -> Vec2 {
        vec2(chance(i, 0, [0.0, size.x]), chance(i, 1, [0.0, size.y]))
    }

    fn dot(&self, center: Pos2, size: Vec2, color: Color32) -> Quad {
        self.atlas.white().fitted(Rect::from_center_size(center, size)).tinted(color).into()
    }

    /// Four corners in turn, each with its color.
    fn shape(&self, corners: [Pos2; 4], colors: [Color32; 4]) -> Quad {
        let image = Image { corners, ..self.atlas.white().fitted(self.view) };
        Quad { image, colors }
    }

    fn ground(&self, colors: [Color32; 4]) -> Quad {
        let view = self.view;
        let corners = [view.left_top(), view.right_top(), view.right_bottom(), view.left_bottom()];
        self.shape(corners, colors)
    }

    fn petals(&self) -> Vec<Quad> {
        const AREA: Vec2 = Vec2::new(352.0, 212.0);
        let Some(petal) = self.atlas.sprite("particles/petal") else { return Vec::new() };
        let image = |i: u32| {
            let fallen = vec2(0.0, chance(i, 2, [6.0, 16.0]) * self.time);
            let turned = chance(i, 3, [0.0, TAU]) + chance(i, 4, [8.0, 12.0]) * 0.2 * self.time;
            let angle = FRAC_PI_2 + (turned * chance(i, 5, [0.3, 0.6]) * FRAC_PI_2).sin();
            let at = self.wrapped(self.somewhere(i, AREA) + fallen, Vec2::splat(1.0), AREA, Vec2::splat(16.0));
            let at = at + Vec2::angled(angle) * 4.0;
            petal.centered_image(at, Vec2::splat(1.0), angle - 0.8).tinted(PETAL).into()
        };
        (0..40).map(image).collect()
    }

    fn snow(&self, colors: [Color32; 2], speeds: [f32; 2]) -> Vec<Quad> {
        let size = self.view.size();
        let flake = |i: u32| {
            let speed = chance(i, 2, speeds);
            let phase = chance(i, 3, [0.0, TAU]);
            let sway = speed * 0.2 * (phase.cos() - (phase + self.time).cos());
            let moved = vec2(-speed * self.time, sway);
            let at = self.wrapped(self.somewhere(i, size) + moved, Vec2::splat(1.0), size, Vec2::ZERO);
            self.dot(at, Vec2::splat(1.0), colors[i as usize % 2])
        };
        (0..60).map(flake).collect()
    }

    fn wind_snow(&self) -> Vec<Quad> {
        const LOOP: Vec2 = Vec2::new(640.0, 360.0);
        let Some(flake) = self.atlas.sprite("particles/snow") else { return Vec::new() };
        let scale = vec2((self.wind.abs() / 100.0).max(1.0), 1.0);
        let image = |i: u32| {
            let phase = chance(i % 16, 7, [0.0, TAU]);
            let sway = 10.0 * (phase + self.time * chance(i % 16, 8, [0.8, 1.2]) * TAU).sin();
            let moved = vec2(self.wind * self.time + sway, 20.0 * self.time);
            let at = self.wrapped(self.somewhere(i, LOOP) + moved, Vec2::splat(1.0), LOOP, Vec2::ZERO);
            flake.centered_image(at, scale, 0.0).into()
        };
        (0..144).map(image).collect()
    }

    fn rain(&self) -> Vec<Quad> {
        const AREA: Vec2 = Vec2::new(384.0, 244.0);
        let color = faded(Color32::from_rgb(22, 25, 51), 0.5);
        let drop = |i: u32| {
            let angle = FRAC_PI_2 + chance(i, 3, [-0.05, 0.05]);
            let speed = chance(i, 2, [200.0, 600.0]);
            let moved = Vec2::angled(angle) * speed * self.time;
            let at = self.wrapped(self.somewhere(i, AREA) + moved, Vec2::splat(1.0), AREA, Vec2::splat(32.0));
            let along = Vec2::angled(angle) * (4.0 + (speed - 200.0) / 400.0 * 12.0) * 0.5;
            let side = along.normalized().rot90() * 0.5;
            let corners = [at - along - side, at + along - side, at + along + side, at - along + side];
            self.shape(corners, [color; 4])
        };
        (0..240).map(drop).collect()
    }

    fn stars(&self) -> Vec<Quad> {
        let sets = ["a", "b", "c"].map(|set| self.atlas.frames(&format!("bgs/02/stars/{set}")));
        let mut drawn = vec![self.ground([Color32::BLACK; 4])];
        drawn.extend((0..100).filter_map(|i| {
            let frames = pick(i, 2, &[0, 1, 2]);
            let frames: &Vec<Sprite> = &sets[frames];
            let phase = chance(i, 3, [0.0, TAU]) + chance(i, 4, [2.0, 4.0]) * self.time;
            let frame = ((phase.sin() + 1.0) / 2.0 * frames.len() as f32) as usize;
            let star = frames.get(frame.min(frames.len().checked_sub(1)?))?;
            let at = self.view.min + self.somewhere(i, self.view.size());
            Some(Quad::from(star.centered_image(at, Vec2::splat(1.0), 0.0)))
        }));
        drawn
    }

    fn dream_stars(&self) -> Vec<Quad> {
        let size = self.view.size();
        let toward = vec2(-2.0, -7.0).normalized();
        let star = |i: u32| {
            let moved = toward * chance(i, 2, [24.0, 48.0]) * self.time;
            let at = self.wrapped(self.somewhere(i, size) + moved, Vec2::splat(0.5), size, Vec2::ZERO);
            let side = chance(i, 3, [2.0, 8.0]).round();
            let edge = |x: f32, y: f32, w: f32, h: f32| {
                self.dot(at + vec2(x + w / 2.0, y + h / 2.0), vec2(w, h), TEAL)
            };
            [
                edge(0.0, 0.0, side, 1.0),
                edge(0.0, side - 1.0, side, 1.0),
                edge(0.0, 1.0, 1.0, side - 2.0),
                edge(side - 1.0, 1.0, 1.0, side - 2.0),
            ]
        };
        (0..50).flat_map(star).collect()
    }

    /// Dots that turn around for a few seconds, then appear somewhere else.
    fn fireflies(&self, colors: &[Color32], speeds: [f32; 2]) -> Vec<Quad> {
        let size = self.view.size();
        let dot = |i: u32| {
            let lasts = chance(i, 9, [1.0, 4.0]);
            let lived = self.time / lasts + chance(i, 10, [0.0, 1.0]);
            let life = i + 50 * (lived as u32);
            let (percent, age) = (lived.fract(), lived.fract() * lasts);
            let (spin, angle) = (chance(life, 3, [0.25, TAU * 3.0]), chance(life, 4, [0.0, TAU]));
            let turned = angle + spin * age;
            let moved = vec2(turned.sin() - angle.sin(), angle.cos() - turned.cos())
                * (chance(life, 2, speeds) / spin);
            let at = self.wrapped(self.somewhere(life, size) + moved, Vec2::splat(1.0), size, Vec2::ZERO);
            let strength = (percent / 0.3).min((1.0 - percent) / 0.3).clamp(0.0, 1.0);
            self.dot(at, Vec2::splat(1.0), faded(pick(life, 5, colors), strength))
        };
        (0..50).map(dot).collect()
    }

    fn planets(&self, style: &Value) -> Vec<Quad> {
        const AREA: Vec2 = Vec2::new(640.0, 360.0);
        let textures = self.atlas.frames(&format!("bgs/10/{}", style["size"].as_str().unwrap_or("small")));
        if textures.is_empty() {
            return Vec::new();
        }
        let planet = |i: u32| {
            let at = self.wrapped(self.somewhere(i, AREA), scroll(style), AREA, Vec2::splat(32.0));
            let image = pick(i, 2, &textures).centered_image(at, Vec2::splat(1.0), 0.0);
            image.tinted(tint(style)).into()
        };
        (0..number(style, "count").unwrap_or(32.0) as u32).map(planet).collect()
    }

    fn starfield(&self, style: &Value) -> Vec<Quad> {
        const AREA: Vec2 = Vec2::new(448.0, 212.0);
        const NODES: usize = 14;
        let textures = self.atlas.frames("particles/starfield/");
        if textures.is_empty() {
            return Vec::new();
        }
        let speed = number(style, "speed").unwrap_or(1.0);
        let height = |node: usize| {
            let node = (node % NODES) as f32 / NODES as f32 * TAU;
            90.0 + 40.0 * node.sin() + 18.0 * (node * 3.0 + 1.0).sin()
        };
        let star = |i: u32| {
            let far = chance(i, 0, [0.0, 1.0]);
            let along = chance(i, 1, [0.0, NODES as f32]) - self.time * speed * (0.25 + 0.25 * (1.0 - far));
            let along = along.rem_euclid(NODES as f32);
            let (node, rest) = (along as usize, along.fract());
            let y = height(node) + (height(node + 1) - height(node)) * rest;
            let away = (chance(i, 2, [0.0, TAU]) + self.time * 0.5).sin() * (4.0 + far * 20.0);
            let at = vec2(along * 32.0, y + away);
            let at = self.wrapped(at, scroll(style), AREA, vec2(64.0, 16.0));
            let near = ((1.0 - far).powi(3) * textures.len() as f32) as usize;
            let image = textures[near.min(textures.len() - 1)].centered_image(at, Vec2::splat(1.0), 0.0);
            image.tinted(faded(tint(style), 1.0 - far * 0.5)).into()
        };
        (0..128).map(star).collect()
    }

    fn northern_lights(&self) -> Vec<Quad> {
        let [top, bottom] = AURORA_SKY;
        let mut drawn = vec![self.ground([top, top, bottom, bottom])];
        let Some(veil) = self.atlas.sprite("northernlights") else { return drawn };
        for strand in 0..3 {
            let lasts = chance(strand, 20, [12.0, 32.0]);
            let lived = self.time / lasts + chance(strand, 21, [0.0, 1.0]);
            let seed = 1000 + strand * 97 + 7919 * lived as u32;
            let (percent, age) = (lived.fract(), lived.fract() * lasts);
            let strength = age.min((1.0 - percent) * lasts).clamp(0.0, 1.0);
            self.strand(seed, strength, &veil, &mut drawn);
        }
        for i in 0..50 {
            let moved = vec2(0.0, chance(i, 2, [4.0, 14.0]) * self.time);
            let size = self.view.size();
            let at = self.wrapped(self.somewhere(i, size) + moved, Vec2::splat(0.2), size, Vec2::ZERO);
            drawn.push(self.dot(at, Vec2::splat(1.0), pick(i, 3, &AURORA)));
        }
        drawn
    }

    /// A curtain of light: nodes side by side, each with its height and color.
    fn strand(&self, seed: u32, strength: f32, veil: &Sprite, drawn: &mut Vec<Quad>) {
        struct Node {
            at: Vec2,
            texture: f32,
            height: f32,
            colors: [Color32; 2],
        }
        let base = pick(seed, 0, &AURORA);
        let mut at = vec2(chance(seed, 1, [-40.0, 60.0]), chance(seed, 2, [40.0, 90.0]));
        let mut texture = chance(seed, 3, [0.0, 1.0]);
        let mut nodes = Vec::new();
        for n in 0..40_u32 {
            let i = seed.wrapping_add(n.wrapping_mul(131)).wrapping_add(17);
            let color = mixed(base, pick(i, 4, &AURORA), chance(i, 5, [0.0, 0.3]));
            let wave = (chance(i, 6, [0.0, TAU]) + self.time).sin() * 3.0;
            let end = (n as f32 / 4.0).min((39 - n) as f32 / 4.0).min(1.0);
            nodes.push(Node {
                at: at + vec2(0.0, wave),
                texture,
                height: chance(i, 7, [10.0, 80.0]),
                colors: [chance(i, 8, [0.3, 0.8]), chance(i, 9, [0.5, 1.0])]
                    .map(|alpha| faded(color, alpha * end * strength)),
            });
            texture += chance(i, 10, [0.02, 0.2]);
            at += vec2(chance(i, 11, [4.0, 20.0]), chance(i, 12, [-15.0, 15.0]));
        }
        let size = veil.size;
        for pair in nodes.windows(2) {
            let (a, b) = (&pair[0], &pair[1]);
            let from = a.texture.fract();
            let to = (from + b.texture - a.texture).min(1.0);
            let region = Rect::from_min_max(pos2(from * size.x, 0.05 * size.y), pos2(to * size.x, size.y));
            let up = |node: &Node| self.view.min + node.at - vec2(0.0, node.height);
            let down = |node: &Node| self.view.min + node.at;
            let image = Image {
                corners: [up(a), up(b), down(b), down(a)],
                ..veil.region_image(region, self.view)
            };
            drawn.push(Quad { image, colors: [a.colors[0], b.colors[0], b.colors[1], a.colors[1]] });
        }
    }

    fn god_rays(&self) -> Vec<Quad> {
        const AREA: Vec2 = Vec2::new(384.0, 244.0);
        let along = Vec2::angled(-1.671);
        let side = vec2(-along.y, along.x);
        let ray = |i: u32| {
            let lasts = chance(i, 9, [4.0, 12.0]);
            let lived = self.time / lasts + chance(i, 10, [0.0, 1.0]);
            let life = i + 6 * (lived as u32);
            let percent = lived.fract();
            let moved = vec2(0.0, 8.0 * percent * lasts);
            let at = self.wrapped(self.somewhere(life, AREA) + moved, Vec2::splat(0.9), AREA, Vec2::splat(32.0));
            let shine = (1.0 - (percent - 0.5).abs() * 2.0).clamp(0.0, 1.0);
            let shine = if shine < 0.5 { 4.0 * shine.powi(3) } else { 1.0 - (2.0 - 2.0 * shine).powi(3) / 2.0 };
            let color = faded(REFLECTION, 0.5 * shine);
            let (wide, long) = (side * chance(life, 2, [8.0, 16.0]), along * chance(life, 3, [20.0, 40.0]));
            self.shape([at + wide + long, at - wide + long, at - wide - long, at + wide - long], [color; 4])
        };
        (0..6).map(ray).collect()
    }

    fn boss_stars(&self) -> Vec<Quad> {
        const AREA: Vec2 = Vec2::new(384.0, 244.0);
        let mut drawn = vec![self.ground([Color32::BLACK; 4])];
        drawn.extend((0..200).map(|i| {
            let speed = chance(i, 2, [500.0, 1200.0]);
            let moved = vec2(-speed * self.time, 0.0);
            let at = self.wrapped(self.somewhere(i, AREA) + moved, Vec2::splat(0.9), AREA, Vec2::splat(32.0));
            let size = vec2(1.0 + speed / 1200.0 * 63.0, 3.0 - speed / 1200.0 * 2.4);
            self.dot(at, size, pick(i, 3, &BOSS))
        }));
        drawn
    }

    /// Arms side by side along an edge of the screen, which back away from the player.
    fn tentacles(&self, style: &Value) -> Vec<Quad> {
        let (view, player) = (self.view.size(), self.player - self.view.min);
        let (outwards, origin, retreat) = match style["side"].as_str().unwrap_or("Right") {
            "Left" => (vec2(1.0, 0.0), vec2(0.0, view.y / 2.0), 0.0),
            "Top" => (vec2(0.0, 1.0), vec2(view.x / 2.0, 0.0), 0.0),
            "Bottom" => (vec2(0.0, -1.0), vec2(view.x / 2.0, view.y), -player.y),
            _ => (vec2(-1.0, 0.0), vec2(view.x, view.y / 2.0), view.x / 2.0 - player.x),
        };
        let retreat = retreat + number(style, "offset").unwrap_or_default();
        let along = vec2(outwards.y, -outwards.x);
        let width = (along * view).length();
        let color = color_of(&style["color"]).unwrap_or(Color32::WHITE);

        let mut drawn = Vec::new();
        let mut place = origin - along * (width / 2.0 + 2.0);
        let mut covered = 0.0;
        for i in 0..100 {
            if covered >= width + 40.0 {
                break;
            }
            let wide = chance(i, 0, [6.0, 26.0]);
            covered += wide;
            place += along * wide * 0.5;
            self.tentacle(i, [place, outwards, along * wide * 0.5], origin, retreat, |corners| {
                let corners = corners.map(|corner| self.view.min + corner);
                drawn.push(self.shape(corners, [color; 4]));
            });
            place += along * wide * 0.5;
        }
        drawn
    }

    fn tentacle(
        &self,
        i: u32,
        [root, outwards, half]: [Vec2; 3],
        origin: Vec2,
        retreat: f32,
        mut draw: impl FnMut([Vec2; 4]),
    ) {
        const JOINTS: u32 = 10;
        let [length, offset, step] = [1, 2, 3].map(|what| chance(i, what, [0.0, 1.0]));
        let length = 2.0 + length * 8.0;
        let reach = retreat + (self.time + offset * 4.0).sin() * 8.0 + (origin - root).length() * 0.7;
        let (mut from, mut side) = (root + outwards * reach, half);
        draw([root + side, root - side, from - side, from + side]);
        for joint in 1..JOINTS {
            let n = joint as f32;
            let wave = self.time * offset * 1.1_f32.powf(n) * 2.0
                + offset * 3.0
                + n * (0.1 + step * 0.2)
                + length * n * 0.1;
            let sway = half.normalized() * wave.sin() * (2.0 + 4.0 * n / JOINTS as f32);
            let to = from + outwards * length + sway;
            let back = (from - to).normalized();
            let thinner = vec2(-back.y, back.x) * half.length() * (1.0 - n / JOINTS as f32);
            draw([from + side, from - side, to - thinner, to + thinner]);
            (from, side) = (to, thinner);
        }
    }

    fn black_hole(&self) -> Vec<Quad> {
        const RINGS: u32 = 20;
        let mut drawn = vec![self.ground([Color32::BLACK; 4])];
        let Some(ring) = self.atlas.sprite("objects/temple/portal/portal") else { return drawn };
        drawn.extend((0..RINGS).map(|i| {
            let percent = (1.0 - self.time.fract()) * 0.05 + i as f32 / RINGS as f32;
            let color = mixed(Color32::BLACK, HOLE, (percent * FRAC_PI_2).sin().clamp(0.0, 1.0));
            let scale = Vec2::splat(0.1 + percent * 3.9);
            Quad::from(ring.centered_image(self.view.center(), scale, TAU * percent).tinted(color))
        }));
        drawn
    }
}

fn scroll(style: &Value) -> Vec2 {
    vec2(number(style, "scrollx").unwrap_or(1.0), number(style, "scrolly").unwrap_or(1.0))
}

fn tint(style: &Value) -> Color32 {
    let color = color_of(&style["color"]).unwrap_or(Color32::WHITE);
    faded(color, number(style, "alpha").unwrap_or(1.0))
}

/// How hard the wind blows across a room, in pixels per second.
pub fn wind(level: &Value) -> f32 {
    wind_of(level["windPattern"].as_str().unwrap_or_default()).x
}

pub fn wind_of(pattern: &str) -> Vec2 {
    match pattern {
        "Left" | "LeftOnOff" | "LeftOnOffFast" | "LeftGemsOnly" | "Alternating" => vec2(-400.0, 0.0),
        "Right" | "RightOnOff" | "RightOnOffFast" => vec2(400.0, 0.0),
        "LeftStrong" => vec2(-800.0, 0.0),
        "RightStrong" => vec2(800.0, 0.0),
        "RightCrazy" => vec2(1200.0, 0.0),
        "Up" => vec2(0.0, -400.0),
        "Down" => vec2(0.0, 300.0),
        "Space" => vec2(0.0, -600.0),
        _ => Vec2::ZERO,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chance_is_always_the_same_and_stays_in_its_bounds() {
        for i in 0..500 {
            let number = chance(i, 3, [-4.0, 9.0]);
            assert!((-4.0..=9.0).contains(&number));
            assert_eq!(number, chance(i, 3, [-4.0, 9.0]));
            assert!([1, 2, 3].contains(&pick(i, 2, &[1, 2, 3])));
        }
    }

    #[test]
    fn colors_fade_with_their_transparency() {
        assert_eq!(faded(Color32::WHITE, 0.5), Color32::from_rgba_premultiplied(128, 128, 128, 128));
        assert_eq!(mixed(Color32::BLACK, Color32::WHITE, 0.5), Color32::from_rgb(128, 128, 128));
    }
}
