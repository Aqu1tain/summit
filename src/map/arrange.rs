//! Lines objects up, or spreads them out.

use eframe::egui::{vec2, Rect, Vec2};

use crate::language::t;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arrangement {
    Left,
    Center,
    Right,
    Top,
    Middle,
    Bottom,
    SpreadAcross,
    SpreadDown,
}

impl Arrangement {
    pub const ALL: [Self; 8] = [
        Self::Left,
        Self::Center,
        Self::Right,
        Self::Top,
        Self::Middle,
        Self::Bottom,
        Self::SpreadAcross,
        Self::SpreadDown,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Left => t("Align left"),
            Self::Center => t("Align centers"),
            Self::Right => t("Align right"),
            Self::Top => t("Align top"),
            Self::Middle => t("Align middles"),
            Self::Bottom => t("Align bottom"),
            Self::SpreadAcross => t("Same gaps across"),
            Self::SpreadDown => t("Same gaps down"),
        }
    }
}

/// How far each object has to move, in whole pixels.
pub fn moves(objects: &[Rect], arrangement: Arrangement) -> Vec<Vec2> {
    let Some(all) = objects.iter().copied().reduce(Rect::union) else { return Vec::new() };
    let across = |to: fn(&Rect) -> f32| {
        objects.iter().map(|rect| vec2((to(&all) - to(rect)).round(), 0.0)).collect()
    };
    let down = |to: fn(&Rect) -> f32| {
        objects.iter().map(|rect| vec2(0.0, (to(&all) - to(rect)).round())).collect()
    };
    match arrangement {
        Arrangement::Left => across(|rect| rect.min.x),
        Arrangement::Center => across(|rect| rect.center().x),
        Arrangement::Right => across(|rect| rect.max.x),
        Arrangement::Top => down(|rect| rect.min.y),
        Arrangement::Middle => down(|rect| rect.center().y),
        Arrangement::Bottom => down(|rect| rect.max.y),
        Arrangement::SpreadAcross => {
            let sides = objects.iter().map(|rect| [rect.min.x, rect.max.x]).collect();
            spread(sides).into_iter().map(|x| vec2(x, 0.0)).collect()
        }
        Arrangement::SpreadDown => {
            let sides = objects.iter().map(|rect| [rect.min.y, rect.max.y]).collect();
            spread(sides).into_iter().map(|y| vec2(0.0, y)).collect()
        }
    }
}

/// Keeps the first and the last in place, with the same gap between all.
fn spread(sides: Vec<[f32; 2]>) -> Vec<f32> {
    let mut order: Vec<usize> = (0..sides.len()).collect();
    order.sort_by(|&a, &b| sides[a][0].total_cmp(&sides[b][0]));
    let mut moves = vec![0.0; sides.len()];
    if sides.len() < 3 {
        return moves;
    }
    let (first, last) = (order[0], order[sides.len() - 1]);
    let used: f32 = sides.iter().map(|[start, end]| end - start).sum();
    let gap = (sides[last][1] - sides[first][0] - used) / (sides.len() - 1) as f32;
    let mut at = sides[first][0];
    for &i in &order {
        moves[i] = (at - sides[i][0]).round();
        at += sides[i][1] - sides[i][0] + gap;
    }
    moves
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;

    fn square(x: f32, y: f32, side: f32) -> Rect {
        Rect::from_min_size(pos2(x, y), Vec2::splat(side))
    }

    #[test]
    fn sides_line_up() {
        let objects = [square(0.0, 0.0, 8.0), square(20.0, 16.0, 16.0)];
        assert_eq!(moves(&objects, Arrangement::Right), [vec2(28.0, 0.0), Vec2::ZERO]);
        assert_eq!(moves(&objects, Arrangement::Top), [Vec2::ZERO, vec2(0.0, -16.0)]);
    }

    #[test]
    fn gaps_become_equal_whatever_the_order() {
        let objects = [square(100.0, 0.0, 8.0), square(0.0, 0.0, 8.0), square(10.0, 0.0, 8.0)];
        let moved = moves(&objects, Arrangement::SpreadAcross);
        assert_eq!(moved, [Vec2::ZERO, Vec2::ZERO, vec2(40.0, 0.0)]);
    }
}
