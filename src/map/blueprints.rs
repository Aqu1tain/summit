//! Ready made passages, one or more for each thing that the game lets players do. They are
//! drawn with letters in `assets/blueprints.txt`.

use std::collections::BTreeMap;

use eframe::egui::{vec2, Vec2};
use serde_json::{json, Value};

use crate::data::tile_xml::EMPTY_TILE;
use crate::map::areas::Piece;
use crate::map::document::children_mut;
use crate::map::items::Layer;
use crate::map::room::TILE_PX;

const SOURCE: &str = include_str!("../../assets/blueprints.txt");

/// Letters that are the same in all of them.
const USUAL: [(char, &str); 7] = [
    ('^', "spikesUp"),
    ('v', "spikesDown"),
    ('<', "spikesLeft"),
    ('>', "spikesRight"),
    ('=', "jumpThru"),
    ('*', "spinner"),
    ('o', "refill"),
];
/// Objects placed by the middle of their feet, or by their corner. Others are by their middle.
const BY_FEET: [&str; 14] = [
    "spring", "player", "glider", "theoCrystal", "towerviewer", "summitcheckpoint", "checkpoint", "torch", "bonfire",
    "picoconsole", "door", "payphone", "oshirodoor", "bird",
];
const BY_CORNER: [&str; 12] = [
    "lockBlock", "dashSwitchH", "dashSwitchV", "templeGate", "colorSwitch", "clutterDoor", "heartGemDoor", "ridgeGate",
    "trapdoor", "lightningBlock", "whiteblock", "birdForsakenCityGem",
];

#[derive(Debug, Clone, PartialEq)]
pub struct Blueprint {
    pub category: &'static str,
    pub name: &'static str,
    pub help: &'static str,
    /// Settings that the whole room needs for it, such as wind.
    pub room: Vec<(&'static str, Value)>,
    /// Why nothing could check that it can be done, if so.
    pub unchecked: bool,
    /// The moves that it teaches, as the solver reads them.
    pub path: Option<&'static str>,
    /// The skill without which nobody gets to the end.
    pub needs: Option<&'static str>,
    /// Other words that it can be searched with.
    pub also: &'static str,
    pub width: i32,
    pub height: i32,
    rows: Vec<Vec<char>>,
    legend: BTreeMap<char, Kind>,
}

#[derive(Debug, Clone, PartialEq)]
struct Kind {
    id: &'static str,
    settings: Vec<(&'static str, Value)>,
    /// Letters that mark its nodes.
    nodes: Vec<char>,
}

type Cell = (i32, i32);

pub fn all() -> Vec<Blueprint> {
    read_all(SOURCE)
}

pub fn read_all(source: &'static str) -> Vec<Blueprint> {
    let (mut category, mut found) = ("", Vec::new());
    for block in source.split("\n\n").map(str::trim).filter(|block| !block.is_empty()) {
        let mut lines = block.lines().filter(|line| !line.starts_with("//")).peekable();
        if let Some(name) = lines.peek().and_then(|line| line.strip_prefix('[')) {
            category = name.trim_end_matches(']');
            lines.next();
        }
        found.extend(read(category, lines));
    }
    found
}

fn read(category: &'static str, mut lines: impl Iterator<Item = &'static str>) -> Option<Blueprint> {
    let name = lines.next()?.strip_prefix("= ")?;
    let help = lines.next()?;
    let (mut legend, mut room, mut rows) = (BTreeMap::new(), Vec::new(), Vec::new());
    let (mut unchecked, mut path, mut needs, mut also) = (false, None, None, "");
    for (letter, id) in USUAL {
        // The plainest spinner for the catalog is one made of dust.
        let settings = if id == "spinner" { vec![("dust", false.into())] } else { Vec::new() };
        legend.insert(letter, Kind { id, settings, nodes: Vec::new() });
    }
    for line in lines {
        match line.split_once(": ") {
            Some(("room", settings)) => room = settings.split(' ').filter_map(setting).collect(),
            Some(("unchecked", _)) => unchecked = true,
            Some(("path", moves)) => path = Some(moves),
            Some(("needs", skill)) => needs = Some(skill),
            Some(("also", words)) => also = words,
            Some((letter, kind)) => {
                let mut words = kind.split(' ');
                let id = words.next()?;
                let (nodes, settings): (Vec<&str>, Vec<&str>) = words.partition(|word| word.starts_with('>'));
                let nodes = nodes.iter().flat_map(|nodes| nodes.chars().skip(1)).collect();
                let settings = settings.into_iter().filter_map(setting).collect();
                legend.insert(letter.chars().next()?, Kind { id, settings, nodes });
            }
            None => rows.push(line.chars().collect::<Vec<char>>()),
        }
    }
    let (width, height) = (rows.iter().map(Vec::len).max()? as i32, rows.len() as i32);
    Some(Blueprint { category, name, help, room, unchecked, path, needs, also, width, height, rows, legend })
}

fn setting(text: &'static str) -> Option<(&'static str, Value)> {
    let (key, value) = text.split_once('=')?;
    let typed = match value {
        "true" => true.into(),
        "false" => false.into(),
        _ => value.parse::<i64>().map(Value::from).or_else(|_| value.parse::<f64>().map(Value::from)).unwrap_or(value.into()),
    };
    Some((key, typed))
}

impl Blueprint {
    fn at(&self, (x, y): Cell) -> char {
        let row = usize::try_from(y).ok().and_then(|y| self.rows.get(y));
        row.and_then(|row| row.get(usize::try_from(x).ok()?)).copied().unwrap_or('.')
    }

    fn cells(&self) -> impl Iterator<Item = (Cell, char)> + '_ {
        (0..self.height).flat_map(move |y| (0..self.width).map(move |x| ((x, y), self.at((x, y)))))
    }

    /// Where one starts and where one should end up, by the middle of the feet.
    pub fn ends(&self) -> Option<[Vec2; 2]> {
        let feet = |letter: char| {
            let ((x, y), _) = self.cells().find(|(_, other)| *other == letter)?;
            Some(vec2(x as f32 + 0.5, y as f32 + 1.0) * TILE_PX)
        };
        Some([feet('P')?, feet('E')?])
    }

    pub fn ids(&self) -> impl Iterator<Item = &'static str> + '_ {
        let used = self.legend.iter().filter(|(letter, _)| self.cells().any(|(_, other)| other == **letter));
        used.map(|(_, kind)| kind.id)
    }

    /// What it is made of, with a tile for the ground. `template` gives the usual settings of an object.
    pub fn piece(&self, tile: char, flipped: bool, template: impl Fn(&str) -> Option<(Layer, Value)>) -> Piece {
        let plan = if flipped { self.flipped() } else { self.clone() };
        let ground = |x: i32, y: i32| if plan.at((x, y)) == '#' { tile } else { EMPTY_TILE };
        let front = (0..plan.height).map(|y| (0..plan.width).map(|x| ground(x, y)).collect()).collect();
        let mut objects = Vec::new();
        for (letter, kind) in &plan.legend {
            let Some((layer, usual)) = template(kind.id) else { continue };
            for cells in plan.shapes(*letter) {
                let mut item = plan.item(kind, &usual, &cells);
                // Blocks look like the ground around them.
                for key in ["tiletype", "tileType"] {
                    if item[key].is_string() {
                        item[key] = tile.to_string().into();
                    }
                }
                objects.push((layer.element().to_string(), item));
            }
        }
        Piece::new(plan.width, plan.height, [front, Vec::new()], objects)
    }

    fn item(&self, kind: &Kind, usual: &Value, cells: &[Cell]) -> Value {
        let mut item = usual.clone();
        let corner = vec2(least(cells, |c| c.0), least(cells, |c| c.1)) * TILE_PX;
        let end = vec2(-least(cells, |c| -c.0) + 1.0, -least(cells, |c| -c.1) + 1.0) * TILE_PX;
        let size = end - corner;
        let sized = ["width", "height"].map(|side| item[side].is_number());
        let at = match kind.id {
            "spikesUp" | "triggerSpikesUp" | "triggerSpikesOriginalUp" => vec2(corner.x, end.y),
            "spikesLeft" | "triggerSpikesLeft" | "triggerSpikesOriginalLeft" => vec2(end.x, corner.y),
            "wallSpringLeft" => vec2(corner.x, (corner.y + end.y) / 2.0),
            "wallSpringRight" => vec2(end.x, (corner.y + end.y) / 2.0),
            "everest/customBirdTutorial" => vec2((corner.x + end.x) / 2.0, end.y),
            "cloud" => vec2((corner.x + end.x) / 2.0, corner.y),
            id if BY_CORNER.contains(&id) || sized != [false; 2] => corner,
            id if BY_FEET.contains(&id) => vec2((corner.x + end.x) / 2.0, end.y),
            _ => (corner + end) / 2.0,
        };
        for (key, value) in &kind.settings {
            item[*key] = value.clone();
        }
        for (side, length) in [("width", size.x), ("height", size.y)] {
            if item[side].is_number() && !kind.settings.iter().any(|(key, _)| *key == side) {
                item[side] = (length as i64).into();
            }
        }
        item["x"] = (at.x as i64).into();
        item["y"] = (at.y as i64).into();
        for letter in &kind.nodes {
            let Some(target) = self.cells().find(|(_, other)| other == letter).map(|((x, y), _)| vec2(x as f32, y as f32)) else {
                continue;
            };
            // Nodes of boxes are their corner, those of the rest their middle.
            let inside = at - corner;
            let inside = if sized == [false; 2] { Vec2::splat(TILE_PX / 2.0) } else { inside };
            let node = target * TILE_PX + inside;
            children_mut(&mut item).push(json!({ "__name": "node", "x": node.x as i64, "y": node.y as i64 }));
        }
        item
    }

    /// Cells side by side with the same letter, each being an object. Spinners are one each.
    fn shapes(&self, letter: char) -> Vec<Vec<Cell>> {
        let mut left: Vec<Cell> = self.cells().filter(|(_, other)| *other == letter).map(|(cell, _)| cell).collect();
        let mut shapes = Vec::new();
        while let Some(first) = left.first().copied() {
            let mut shape = vec![first];
            left.remove(0);
            let mut at = 0;
            while at < shape.len() && letter != '*' && letter != 'o' {
                let (x, y) = shape[at];
                let along: &[Cell] = match letter {
                    '^' | 'v' | '=' => &[(1, 0), (-1, 0)],
                    '<' | '>' => &[(0, 1), (0, -1)],
                    _ => &[(1, 0), (-1, 0), (0, 1), (0, -1)],
                };
                for (dx, dy) in along {
                    if let Some(index) = left.iter().position(|cell| *cell == (x + dx, y + dy)) {
                        shape.push(left.remove(index));
                    }
                }
                at += 1;
            }
            shapes.push(shape);
        }
        shapes
    }

    /// Seen in a mirror: what points to a side points to the other.
    fn flipped(&self) -> Self {
        let mirrored = |letter: char| match letter {
            '<' => '>',
            '>' => '<',
            other => other,
        };
        let rows = (0..self.height).map(|y| (0..self.width).rev().map(|x| mirrored(self.at((x, y)))).collect());
        let mut plan = Self { rows: rows.collect(), ..self.clone() };
        for (letter, kind) in &mut plan.legend {
            if matches!(letter, '<' | '>') {
                continue;
            }
            kind.id = match kind.id {
                "wallSpringLeft" => "wallSpringRight",
                "wallSpringRight" => "wallSpringLeft",
                "triggerSpikesLeft" => "triggerSpikesRight",
                "triggerSpikesRight" => "triggerSpikesLeft",
                other => other,
            };
            for (key, value) in &mut kind.settings {
                *value = match (*key, &*value) {
                    (_, Value::String(text)) => other_side(text).into(),
                    ("cameraX", Value::Number(offset)) => (-offset.as_f64().unwrap_or_default()).into(),
                    ("left" | "faceLeft" | "leftSide" | "right" | "flipX" | "clockwise", Value::Bool(side)) => (!side).into(),
                    _ => continue,
                };
            }
        }
        plan
    }
}

fn other_side(text: &str) -> String {
    let swapped = |part: &str| part.replace("Right", "Left");
    text.split("Left").map(swapped).collect::<Vec<_>>().join("Right")
}

fn least(cells: &[Cell], side: impl Fn(&Cell) -> i32) -> f32 {
    cells.iter().map(side).min().unwrap_or_default() as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flipped(name: &str) -> Vec<(String, Value)> {
        let plans = all();
        let plan = plans.iter().find(|plan| plan.name == name).unwrap().flipped();
        let kinds = plan.legend.values().flat_map(|kind| kind.settings.iter());
        kinds.map(|(key, value)| (key.to_string(), value.clone())).collect()
    }

    #[test]
    fn what_has_a_side_is_mirrored_too() {
        assert!(flipped("Look at a place").contains(&("positionMode".to_string(), "RightToLeft".into())));
        assert!(flipped("Look ahead").contains(&("cameraX".to_string(), (-2.0).into())));
        assert!(flipped("Head wind").contains(&("pattern".to_string(), "Right".into())));
    }

    #[test]
    fn blocks_look_like_the_ground() {
        let plans = all();
        let plan = plans.iter().find(|plan| plan.name == "Dash block").unwrap();
        let template = |id: &str| Some((Layer::Entities, json!({ "__name": id, "width": 8, "height": 8, "tiletype": "3" })));
        let level = crate::map::areas::alone(&plan.piece('a', false, template));
        let entities = crate::map::document::child(&level, "entities").unwrap();
        assert!(entities["__children"].as_array().unwrap().iter().all(|block| block["tiletype"] == "a"));
    }
}
