//! Icons drawn pixel by pixel, like the sprites of the game.

use eframe::egui::{vec2, Color32, Mesh, Painter, Pos2, Rect, Shape, Vec2};

pub type Icon = [&'static str; 12];

const PIXEL: f32 = 2.0;

/// `#` is the line of the drawing, `o` a softer tone.
pub fn paint(painter: &Painter, icon: Icon, center: Pos2, color: Color32) {
    paint_scaled(painter, icon, center, color, PIXEL);
}

pub fn paint_scaled(painter: &Painter, icon: Icon, center: Pos2, color: Color32, pixel: f32) {
    let corner = (center - Vec2::splat(icon.len() as f32 * pixel / 2.0)).round();
    let mut mesh = Mesh::default();
    for (y, row) in icon.iter().enumerate() {
        for (x, symbol) in row.chars().enumerate() {
            let color = match symbol {
                '#' => color,
                'o' => color.linear_multiply(0.45),
                _ => continue,
            };
            let at = corner + vec2(x as f32, y as f32) * pixel;
            mesh.add_colored_rect(Rect::from_min_size(at, Vec2::splat(pixel)), color);
        }
    }
    painter.add(Shape::mesh(mesh));
}

pub const SHOWN: Icon = [
    "............",
    "............",
    "............",
    "...######...",
    ".##......##.",
    "#....##....#",
    "#....##....#",
    ".##......##.",
    "...######...",
    "............",
    "............",
    "............",
];

pub const HIDDEN: Icon = [
    "............",
    "............",
    "............",
    "............",
    "............",
    "#..........#",
    ".##......##.",
    "...######...",
    "..#..##..#..",
    "............",
    "............",
    "............",
];
