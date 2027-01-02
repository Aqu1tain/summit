//! Transitions made here, in the format the custom wipes of Maddie's Helping Hand read:
//! the triangles that hide the screen, image after image.

use std::f32::consts::{PI, TAU};

use eframe::egui::{pos2, vec2, Pos2, Rect, Vec2};
use serde::{Deserialize, Serialize};

pub const SCREEN: Vec2 = Vec2::new(1920.0, 1080.0);
/// Half a second at sixty images per second, which is how long the game shows it.
const IMAGES: usize = 31;
const FAR: f32 = 4000.0;

pub type Triangle = [Pos2; 3];
pub type Image = Vec<Triangle>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Motif {
    Circle,
    Diamond,
    Square,
    Triangle,
    Hexagon,
    Star,
    Heart,
}

/// Whether one shape closes on Madeline or many grow until nothing is left to see.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Style {
    Close,
    Fill,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Sweep {
    Together,
    Across,
    Down,
    Diagonal,
    Outward,
    Inward,
    Scattered,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Design {
    pub motif: Motif,
    pub style: Style,
    /// Shapes from one side of the screen to the other.
    pub columns: usize,
    pub sweep: Sweep,
    /// Degrees each shape turns by.
    pub turn: f32,
}

impl Default for Design {
    fn default() -> Self {
        Self { motif: Motif::Star, style: Style::Fill, columns: 8, sweep: Sweep::Diagonal, turn: 90.0 }
    }
}

impl Motif {
    pub const ALL: [Self; 7] = [
        Self::Circle,
        Self::Diamond,
        Self::Square,
        Self::Triangle,
        Self::Hexagon,
        Self::Star,
        Self::Heart,
    ];

    /// Its outline around the center, as seen from there in order.
    fn outline(self) -> Vec<Vec2> {
        let ring = |count: usize, start: f32| -> Vec<Vec2> {
            (0..count).map(|i| Vec2::angled(start + i as f32 / count as f32 * TAU)).collect()
        };
        match self {
            Self::Circle => ring(20, 0.0),
            Self::Diamond => ring(4, 0.0),
            Self::Square => ring(4, PI / 4.0),
            Self::Triangle => ring(3, -PI / 2.0),
            Self::Hexagon => ring(6, 0.0),
            Self::Star => {
                let points = ring(10, -PI / 2.0).into_iter().enumerate();
                points.map(|(i, point)| if i % 2 == 0 { point } else { point * 0.45 }).collect()
            }
            Self::Heart => {
                let point = |i: usize| {
                    let t = i as f32 / 28.0 * TAU;
                    let y = 13.0 * t.cos() - 5.0 * (2.0 * t).cos() - 2.0 * (3.0 * t).cos() - (4.0 * t).cos();
                    vec2(16.0 * t.sin().powi(3), -y) / 17.0
                };
                (0..28).map(point).collect()
            }
        }
    }
}

impl Sweep {
    pub const ALL: [Self; 7] = [
        Self::Together,
        Self::Across,
        Self::Down,
        Self::Diagonal,
        Self::Outward,
        Self::Inward,
        Self::Scattered,
    ];

    /// When a shape starts, from 0 for the first ones to 1 for the last.
    fn delay(self, column: usize, row: usize, size: (usize, usize)) -> f32 {
        let part = |at: usize, count: usize| at as f32 / (count.max(2) - 1) as f32;
        let (x, y) = (part(column, size.0), part(row, size.1));
        let from_center = vec2(x - 0.5, y - 0.5).length() / 0.5f32.hypot(0.5);
        match self {
            Self::Together => 0.0,
            Self::Across => x,
            Self::Down => y,
            Self::Diagonal => (x + y) / 2.0,
            Self::Outward => from_center,
            Self::Inward => 1.0 - from_center,
            Self::Scattered => ((column * 7919 + row * 104_729 + column * row * 31) % 97) as f32 / 96.0,
        }
    }
}

impl Design {
    /// The images that hide the screen. Backwards, they show it again.
    pub fn closing(&self) -> Vec<Image> {
        let last = IMAGES - 1;
        (0..IMAGES)
            .map(|i| match i {
                i if i == last => covered(),
                i => self.image(i as f32 / last as f32),
            })
            .collect()
    }

    fn image(&self, progress: f32) -> Image {
        let outline = self.motif.outline();
        let mut image = Image::new();
        if self.style == Style::Close {
            let whole = SCREEN.length() / 2.0 / reach(&outline);
            let hole = self.placed(&outline, (SCREEN / 2.0).to_pos2(), whole * (1.0 - progress).powi(2), progress);
            around(&hole, (SCREEN / 2.0).to_pos2(), &mut image);
            return image;
        }
        let columns = self.columns.max(1);
        let side = SCREEN.x / columns as f32;
        let rows = (SCREEN.y / side).ceil() as usize;
        let margin = (rows as f32 * side - SCREEN.y) / 2.0;
        let whole = side * 0.5f32.hypot(0.5) / reach(&outline);
        for (column, row) in (0..rows).flat_map(|row| (0..columns).map(move |column| (column, row))) {
            const SPREAD: f32 = 0.6;
            let spread = if self.sweep == Sweep::Together { 0.0 } else { SPREAD };
            let start = self.sweep.delay(column, row, (columns, rows)) * spread;
            let grown = ((progress - start) / (1.0 - spread)).clamp(0.0, 1.0);
            if grown == 0.0 {
                continue;
            }
            let center = pos2((column as f32 + 0.5) * side, (row as f32 + 0.5) * side - margin);
            let shape = self.placed(&outline, center, whole * grown, grown);
            for (i, point) in shape.iter().enumerate() {
                clip([center, *point, shape[(i + 1) % shape.len()]], &mut image);
            }
        }
        image
    }

    fn placed(&self, outline: &[Vec2], center: Pos2, size: f32, progress: f32) -> Vec<Pos2> {
        let (sin, cos) = (self.turn.to_radians() * (1.0 - progress)).sin_cos();
        let turned = |p: &Vec2| vec2(p.x * cos - p.y * sin, p.x * sin + p.y * cos);
        outline.iter().map(|point| center + turned(point) * size).collect()
    }
}

/// How far from its center a shape hides everything.
fn reach(outline: &[Vec2]) -> f32 {
    let next = outline.iter().cycle().skip(1);
    let sides = outline.iter().zip(next).map(|(a, b)| {
        let along = *b - *a;
        let t = (-a.dot(along) / along.length_sq().max(f32::EPSILON)).clamp(0.0, 1.0);
        (*a + along * t).length()
    });
    sides.fold(f32::INFINITY, f32::min).max(0.05)
}

/// Everything but a shape, seen from its center.
fn around(hole: &[Pos2], center: Pos2, image: &mut Image) {
    for (i, a) in hole.iter().enumerate() {
        let b = hole[(i + 1) % hole.len()];
        let far = |p: Pos2, i: usize| {
            let direction = match (p - center).length() {
                length if length > 0.01 => (p - center) / length,
                _ => Vec2::angled(i as f32 / hole.len() as f32 * TAU),
            };
            center + direction * FAR
        };
        let (far_a, far_b) = (far(*a, i), far(b, i + 1));
        clip([*a, far_a, far_b], image);
        clip([*a, far_b, b], image);
    }
}

fn covered() -> Image {
    let screen = Rect::from_min_size(Pos2::ZERO, SCREEN);
    let [a, b, c, d] = [screen.left_top(), screen.right_top(), screen.right_bottom(), screen.left_bottom()];
    vec![[a, b, c], [a, c, d]]
}

/// Keeps what is on screen, as the format has no room for the rest.
fn clip(triangle: Triangle, image: &mut Image) {
    let mut shape = triangle.to_vec();
    let sides: [fn(Pos2) -> f32; 4] = [|p| p.x, |p| SCREEN.x - p.x, |p| p.y, |p| SCREEN.y - p.y];
    for inside in sides {
        let corners = std::mem::take(&mut shape);
        for (i, &a) in corners.iter().enumerate() {
            let b = corners[(i + 1) % corners.len()];
            let (from, to) = (inside(a), inside(b));
            if from >= 0.0 {
                shape.push(a);
            }
            if (from >= 0.0) != (to >= 0.0) {
                shape.push(a + (b - a) * (from / (from - to)));
            }
        }
    }
    for i in 2..shape.len() {
        image.push([shape[0], shape[i - 1], shape[i]]);
    }
}

pub fn encode(images: &[Image]) -> Vec<u8> {
    let mut bytes = (images.len() as u16).to_le_bytes().to_vec();
    for image in images {
        bytes.extend((image.len() as u32 * 6).to_le_bytes());
        for point in image.iter().flatten() {
            for (value, most) in [(point.x, SCREEN.x), (point.y, SCREEN.y)] {
                bytes.extend((value.round().clamp(0.0, most) as u16).to_le_bytes());
            }
        }
    }
    bytes
}

pub fn decode(bytes: &[u8]) -> Option<Vec<Image>> {
    let mut rest = bytes;
    let mut take = |count: usize| {
        let (taken, after) = (rest.get(..count)?, rest.get(count..)?);
        rest = after;
        Some(taken)
    };
    let images = u16::from_le_bytes(take(2)?.try_into().ok()?);
    (0..images)
        .map(|_| {
            let values = u32::from_le_bytes(take(4)?.try_into().ok()?) as usize;
            let values = take(values.checked_mul(2)?)?.chunks_exact(2);
            let values: Vec<f32> = values.map(|v| u16::from_le_bytes([v[0], v[1]]) as f32).collect();
            let corner = |t: &[f32], i: usize| pos2(t[i * 2], t[i * 2 + 1]);
            Some(values.chunks_exact(6).map(|t| [corner(t, 0), corner(t, 1), corner(t, 2)]).collect())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hides(image: &Image, p: Pos2) -> bool {
        image.iter().any(|[a, b, c]| {
            let side = |a: Pos2, b: Pos2| (b - a).x * (p - a).y - (b - a).y * (p - a).x;
            let sides = [side(*a, *b), side(*b, *c), side(*c, *a)];
            sides.iter().all(|s| *s >= -0.5) || sides.iter().all(|s| *s <= 0.5)
        })
    }

    fn points() -> impl Iterator<Item = Pos2> {
        (0..16).flat_map(|x| (0..9).map(move |y| pos2(x as f32 * 120.0 + 31.0, y as f32 * 120.0 + 47.0)))
    }

    #[test]
    fn every_design_ends_with_nothing_to_see() {
        for motif in Motif::ALL {
            for sweep in Sweep::ALL {
                for (style, columns) in [(Style::Close, 1), (Style::Fill, 1), (Style::Fill, 7), (Style::Fill, 16)] {
                    let design = Design { motif, style, columns, sweep, turn: 45.0 };
                    let images = design.closing();
                    let hidden = |image: &Image| points().filter(|p| hides(image, *p)).count();
                    assert!(hidden(&images[1]) < 60, "{design:?} starts too dark");
                    // The image before the last one, which is black whatever the design.
                    assert!(hidden(&design.image(0.999)) > 135, "{design:?} leaves holes");
                    assert_eq!(hidden(&images[IMAGES - 1]), points().count());
                }
            }
        }
    }

    #[test]
    fn shapes_stay_on_screen_and_survive_the_file() {
        let images = Design::default().closing();
        let inside = Rect::from_min_size(Pos2::ZERO, SCREEN).expand(0.1);
        assert!(images.iter().flatten().flatten().all(|point| inside.contains(*point)));
        let read = decode(&encode(&images)).unwrap();
        assert_eq!(read.iter().map(Vec::len).collect::<Vec<_>>(), images.iter().map(Vec::len).collect::<Vec<_>>());
        assert!((read[9][3][1] - images[9][3][1]).length() < 1.0);
        assert!(decode(&encode(&images)[..50]).is_none());
    }
}
