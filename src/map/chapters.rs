use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::map::document::{child, child_mut, children, child_or_insert, number, Document};

/// A chapter of the base game, with one map per side.
#[derive(Debug, PartialEq)]
pub struct Chapter {
    pub name: String,
    pub sides: Vec<(Side, PathBuf)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Side {
    A,
    B,
    C,
}

pub fn list_chapters(maps_dir: &Path) -> Vec<Chapter> {
    let paths = fs::read_dir(maps_dir)
        .into_iter()
        .flatten()
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.extension().is_some_and(|extension| extension == "bin"));
    group_by_chapter(paths)
}

fn group_by_chapter(paths: impl Iterator<Item = PathBuf>) -> Vec<Chapter> {
    let mut maps: Vec<_> = paths
        .filter_map(|path| {
            let (number, side, name) = parse_stem(path.file_stem()?.to_str()?);
            Some((number, name, side, path))
        })
        .collect();
    maps.sort();

    let mut chapters: Vec<Chapter> = Vec::new();
    for (_, name, side, path) in maps {
        match chapters.last_mut().filter(|chapter| chapter.name == name) {
            Some(chapter) => chapter.sides.push((side, path)),
            None => chapters.push(Chapter { name, sides: vec![(side, path)] }),
        }
    }
    chapters
}

/// How the screen goes black in each chapter.
const WIPES: [&str; 11] = [
    "Curtain", "Angled", "Dream", "KeyDoor", "Wind", "Drop", "Fall", "Mountain", "Curtain", "Heart", "Starfield",
];

/// Writes in a copy of a chapter what the game only sets for the original, such as
/// the lack of a dash in the prologue. Settings already in the map win.
pub fn keep_rules(document: &mut Document, stem: &str) {
    let (number, side, name) = parse_stem(stem);
    let number = if name == "Lost Levels" { 10 } else { number };
    let Some((inventory, settings)) = rules(number, side) else { return };
    let meta = child_or_insert(document.root_mut(), "meta");
    for (key, value) in settings.as_object().into_iter().flatten() {
        set_if_missing(meta, key, value);
    }
    set_if_missing(meta, "Wipe", &format!("Celeste.{}Wipe", WIPES[number as usize]).into());
    set_if_missing(child_or_insert(meta, "mode"), "Inventory", &inventory.into());
    for room in 0..document.levels.len() {
        document.level_mut(room).map(mark_default_spawn);
    }
}

/// Whether players start with a dash.
pub fn has_dash(map: &Value, chapter: Option<&str>) -> bool {
    let mode = child(map, "meta").and_then(|meta| child(meta, "mode"));
    let of_map = mode.and_then(|mode| mode["Inventory"].as_str());
    let of_chapter = chapter.map(parse_stem).and_then(|(number, side, _)| Some(rules(number, side)?.0));
    of_map.or(of_chapter) != Some("Prologue")
}

/// A number the map sets for its looks, or the one of its chapter in maps of the game.
pub fn look(map: &Value, chapter: Option<&str>, key: &str) -> Option<f32> {
    let of_map = child(map, "meta").and_then(|meta| number(meta, key));
    of_map.or_else(|| {
        let (number_of, side, name) = parse_stem(chapter?);
        let number_of = if name == "Lost Levels" { 10 } else { number_of };
        number(&rules(number_of, side)?.1, key)
    })
}

/// Where players appear in the first room: the spawn closest to the bottom left in chapters,
/// the one marked or else the first of the list in mods.
pub fn starting_spawn(level: &Value, of_game: bool) -> Option<usize> {
    let bottom = number(level, "height").unwrap_or_default();
    let entities = children(child(level, "entities")).iter().enumerate();
    let mut spawns = entities.filter(|(_, entity)| entity["__name"] == "player");
    if of_game {
        let away = |spawn: &Value| distance(spawn, bottom);
        return spawns.min_by(|(_, a), (_, b)| away(a).total_cmp(&away(b))).map(|(index, _)| index);
    }
    let first = spawns.clone().next();
    spawns.find(|(_, spawn)| spawn["isDefaultSpawn"] == true).or(first).map(|(index, _)| index)
}

fn distance(spawn: &Value, bottom: f32) -> f32 {
    let at = |key: &str| number(spawn, key).unwrap_or_default();
    at("x").hypot(at("y") - bottom)
}

/// Keeps players where the chapter puts them, as mods choose another way.
fn mark_default_spawn(level: &mut Value) {
    let Some(start) = starting_spawn(level, true) else { return };
    let chosen = starting_spawn(level, false);
    let Some(entities) = child_mut(level, "entities") else { return };
    let Some(entities) = entities.get_mut("__children").and_then(Value::as_array_mut) else { return };
    let marked = entities.iter().any(|entity| entity["isDefaultSpawn"] == true);
    if !marked && chosen != Some(start) {
        entities[start]["isDefaultSpawn"] = true.into();
    }
}

fn set_if_missing(element: &mut Value, key: &str, value: &Value) {
    if element[key].is_null() || element[key] == "" {
        element[key] = value.clone();
    }
}

/// Abilities and settings of each chapter, as found in the code of Celeste 1.4.
fn rules(chapter: u32, side: Side) -> Option<(&'static str, Value)> {
    Some(match chapter {
        0 => ("Prologue", json!({ "IntroType": "WalkInRight" })),
        1 => ("Default", json!({ "IntroType": "Jump" })),
        2 => (
            if side == Side::A { "OldSite" } else { "Default" },
            json!({
                "IntroType": "WakeUp", "Dreaming": true, "ColorGrade": "oldsite",
                "DarknessAlpha": 0.15, "BloomBase": 0.5,
            }),
        ),
        3 => ("Default", json!({ "IntroType": "WalkInRight", "DarknessAlpha": 0.15 })),
        4 => (
            "Default",
            json!({
                "IntroType": "WalkInRight", "DarknessAlpha": 0.1, "BloomBase": 0.25,
                "Jumpthru": "cliffside",
            }),
        ),
        5 => (
            "Default",
            json!({ "IntroType": "WakeUp", "DarknessAlpha": 0.15, "Jumpthru": "temple" }),
        ),
        6 => (
            "Default",
            json!({
                "IntroType": "None", "ColorGrade": "reflection", "DarknessAlpha": 0.2,
                "BloomBase": 0.2, "Jumpthru": "reflection",
            }),
        ),
        7 => ("TheSummit", json!({ "IntroType": "None", "BloomBase": 0.2, "Jumpthru": "temple" })),
        8 => ("TheSummit", json!({ "IntroType": "WalkInLeft" })),
        9 => ("Core", json!({ "IntroType": "WalkInRight", "CoreMode": "Hot", "Jumpthru": "core" })),
        10 => ("Farewell", json!({ "IntroType": "ThinkForABit", "BloomBase": 0.5 })),
        _ => return None,
    })
}

/// `1H-ForsakenCity` is the B-side of chapter 1, `1X-ForsakenCity` its C-side.
fn parse_stem(stem: &str) -> (u32, Side, String) {
    let (prefix, name) = stem.split_once('-').unwrap_or(("", stem));
    let side = match prefix.chars().last() {
        Some('H') => Side::B,
        Some('X') => Side::C,
        _ => Side::A,
    };
    let number = prefix.trim_end_matches(['H', 'X']).parse().unwrap_or(u32::MAX);
    (number, side, split_words(name))
}

fn split_words(name: &str) -> String {
    let mut words = String::new();
    for c in name.chars() {
        if c.is_uppercase() && !words.is_empty() {
            words.push(' ');
        }
        words.push(c);
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::document::child;

    fn inventory(document: &Document) -> Value {
        let mode = child(&document.root, "meta").and_then(|meta| child(meta, "mode"));
        mode.map_or(Value::Null, |mode| mode["Inventory"].clone())
    }

    #[test]
    fn copies_of_chapters_keep_their_abilities() {
        let kept = |stem: &str| {
            let mut document = Document::empty(stem);
            keep_rules(&mut document, stem);
            inventory(&document)
        };
        assert_eq!(kept("0-Intro"), "Prologue");
        assert_eq!(kept("2-OldSite"), "OldSite");
        assert_eq!(kept("2H-OldSite"), "Default");
        assert_eq!(kept("7X-Summit"), "TheSummit");
        assert_eq!(kept("LostLevels"), "Farewell");
    }

    #[test]
    fn players_appear_where_the_chapter_puts_them() {
        let spawn = |x: i32, y: i32| json!({ "__name": "player", "x": x, "y": y });
        let marked = |spawns: Vec<Value>| {
            let entities = json!({ "__name": "entities", "__children": spawns });
            let mut level = json!({ "height": 184, "__children": [entities] });
            mark_default_spawn(&mut level);
            let spawns = level["__children"][0]["__children"].as_array().unwrap().clone();
            spawns.iter().position(|spawn| spawn["isDefaultSpawn"] == true)
        };
        assert_eq!(marked(vec![spawn(440, 152), spawn(16, 136), spawn(192, 56)]), Some(1));
        assert_eq!(marked(vec![spawn(16, 136), spawn(440, 152)]), None);
    }

    #[test]
    fn mods_start_at_the_marked_spawn_or_the_first() {
        let spawn = |x: i32, marked: bool| json!({ "__name": "player", "x": x, "y": 0, "isDefaultSpawn": marked });
        let level = |spawns: Vec<Value>| {
            json!({ "height": 184, "__children": [{ "__name": "entities", "__children": spawns }] })
        };
        let plain = level(vec![json!({ "__name": "spring" }), spawn(90, false), spawn(8, false)]);
        assert_eq!(starting_spawn(&plain, false), Some(1));
        assert_eq!(starting_spawn(&plain, true), Some(2));
        assert_eq!(starting_spawn(&level(vec![spawn(8, false), spawn(90, true)]), false), Some(1));
        assert_eq!(starting_spawn(&level(Vec::new()), false), None);
    }

    #[test]
    fn settings_of_the_map_win_over_those_of_the_chapter() {
        let mut document = Document::empty("0-Intro");
        let meta = child_or_insert(document.root_mut(), "meta");
        child_or_insert(meta, "mode")["Inventory"] = json!("Core");
        keep_rules(&mut document, "0-Intro");
        assert_eq!(inventory(&document), "Core");
    }

    #[test]
    fn sides_are_grouped_in_game_order() {
        let stems = ["LostLevels", "2-OldSite", "1X-ForsakenCity", "1-ForsakenCity", "1H-ForsakenCity"];
        let chapters = group_by_chapter(stems.iter().map(|s| PathBuf::from(format!("{s}.bin"))));
        let names: Vec<&str> = chapters.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["Forsaken City", "Old Site", "Lost Levels"]);
        let sides: Vec<Side> = chapters[0].sides.iter().map(|(side, _)| *side).collect();
        assert_eq!(sides, [Side::A, Side::B, Side::C]);
    }
}
