//! Ready made passages: nothing is missing, and each can be done with what it teaches.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use eframe::egui::{vec2, Vec2};
use serde_json::Value;
use summit::app::categories::Category;
use summit::map::areas::alone;
use summit::map::blueprints::{all, Blueprint};
use summit::map::items::Layer;
use summit::map::room::{Room, TILE_PX};
use summit::map::solver::{Move, Skill, Solver};
use summit::plugins::{Kind, Plugins};

/// What only matters to a story, to another object, or that no map uses.
const NOT_MECHANICS: [&str; 16] = [
    "checkpoint", "checkpointBlockerTrigger", "respawnTargetTrigger", "spawnFacingTrigger", "conditionBlock", "fakeBlock", "negaBlock",
    "templeEye", "flingBirdIntro", "coverupWall", "oshirodoor", "cameraAdvanceTargetTrigger", "detachFollowersTrigger",
    "eventTrigger", "dreamHeartGem", "fakeHeart",
];
const WITHOUT_SPIKES: [&str; 5] = ["spikesUp", "spikesDown", "spikesLeft", "spikesRight", "spinner"];
/// Sorts of passages that make no sense when one can do without their object.
const NEEDED: [&str; 5] = ["Refills", "Springs", "Bubbles", "In the air", "Blocks that move"];
/// Easier with their object, or about the ground around it.
const HELPED: [&str; 4] = ["No refill on the ground", "Spring up", "Wall spring", "Springs one after the other"];

type Templates = BTreeMap<String, (Layer, Value)>;

fn templates() -> Templates {
    let plugins = Plugins::load(Default::default(), Default::default(), Default::default()).unwrap();
    let mut found = Templates::new();
    for (kind, layer) in [(Kind::Entity, Layer::Entities), (Kind::Trigger, Layer::Triggers)] {
        for placement in plugins.placements(kind) {
            let id = placement.item["__name"].as_str().unwrap_or_default().to_string();
            found.entry(id).or_insert((layer, placement.item));
        }
    }
    found
}

fn level(plan: &Blueprint, flipped: bool, templates: &Templates) -> Value {
    alone(&plan.piece('3', flipped, |id| templates.get(id).cloned()))
}

/// Runs a check on every passage at once, and returns the names of those that fail.
fn failing(plans: &[Blueprint], check: impl Fn(&Blueprint) -> bool + Sync) -> Vec<&'static str> {
    let (next, failed) = (AtomicUsize::new(0), std::sync::Mutex::new(Vec::new()));
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                while let Some(plan) = plans.get(next.fetch_add(1, Ordering::Relaxed)) {
                    if !check(plan) {
                        failed.lock().unwrap().push(plan.name);
                    }
                }
            });
        }
    });
    failed.into_inner().unwrap()
}

fn mirrored(at: Vec2, width: i32) -> Vec2 {
    vec2(width as f32 * TILE_PX - at.x, at.y)
}

#[test]
fn every_object_they_use_exists() {
    let templates = templates();
    for plan in all() {
        assert!(plan.ends().is_some(), "{} has no start or no end", plan.name);
        for id in plan.ids() {
            assert!(templates.contains_key(id), "{} uses {id}", plan.name);
        }
    }
}

#[test]
fn every_mechanic_of_the_game_has_a_passage() {
    let used: BTreeSet<&str> = all().iter().flat_map(|plan| plan.ids().collect::<Vec<_>>()).collect();
    let about_play = |layer: Layer, id: &str| {
        use Category::*;
        matches!(Category::of(layer, id), Start | Platforms | Hazards | Movement | Items | Doors | Camera)
    };
    // One side of an object is enough.
    let base = |id: &str| ["Up", "Down", "Left", "Right", "H", "V"].iter().find_map(|side| id.strip_suffix(side)).unwrap_or(id).to_string();
    let bases: BTreeSet<String> = used.iter().map(|id| base(id)).collect();
    let missing: Vec<String> = templates()
        .into_iter()
        .filter(|(id, (layer, _))| !id.contains('/') && about_play(*layer, id))
        .filter(|(id, _)| !bases.contains(&base(id)) && !NOT_MECHANICS.contains(&id.as_str()))
        .map(|(id, _)| id)
        .collect();
    assert!(missing.is_empty(), "no passage shows {missing:?}");
}

#[test]
fn passages_can_be_done_from_both_sides() {
    let (templates, plans) = (templates(), all());
    let checked: Vec<Blueprint> = plans.into_iter().filter(|plan| !plan.unchecked).collect();
    assert!(checked.len() > 100);
    let failed = failing(&checked, |plan| {
        let [from, to] = plan.ends().unwrap();
        let ends = [[from, to], [from, to].map(|at| mirrored(at, plan.width))];
        [false, true].into_iter().zip(ends).all(|(flipped, [from, to])| {
            let room = Room::parse(Arc::new(level(plan, flipped, &templates)), None);
            let mut solver = Solver::new(&room);
            let Some(path) = plan.path else { return solver.solve(from, to, 1).is_some() };
            let moves = Move::read_all(path).expect(path).into_iter();
            let moves: Vec<Move> = moves.map(|made| if flipped { made.mirrored() } else { made }).collect();
            solver.follow(&moves, from, to, 1).is_some()
        })
    });
    assert!(failed.is_empty(), "no way through {failed:?}");
}

#[test]
fn some_passages_need_a_technique() {
    let (templates, plans) = (templates(), all());
    let hard: Vec<Blueprint> = plans.into_iter().filter(|plan| plan.needs.is_some()).collect();
    assert!(hard.len() > 6);
    let easy = failing(&hard, |plan| {
        let [from, to] = plan.ends().unwrap();
        let room = Room::parse(Arc::new(level(plan, false, &templates)), None);
        let mut solver = Solver::new(&room);
        let needed = Skill::named(plan.needs.unwrap());
        solver.skills.retain(|skill| needed.is_some_and(|needed| *skill != needed));
        solver.solve(from, to, 1).is_none()
    });
    assert!(easy.is_empty(), "running, jumping and dashing is enough for {easy:?}");
}

#[test]
fn passages_need_what_they_are_about() {
    let (templates, plans) = (templates(), all());
    let about: Vec<Blueprint> =
        plans.into_iter().filter(|plan| NEEDED.contains(&plan.category) && !HELPED.contains(&plan.name)).collect();
    let useless = failing(&about, |plan| {
        let [from, to] = plan.ends().unwrap();
        let mut bare = level(plan, false, &templates);
        for layer in bare["__children"].as_array_mut().unwrap() {
            if layer["__name"] == "entities" {
                let entities = layer["__children"].as_array_mut().unwrap();
                entities.retain(|entity| WITHOUT_SPIKES.contains(&entity["__name"].as_str().unwrap()));
            }
        }
        let room = Room::parse(Arc::new(bare), None);
        let mut solver = Solver::new(&room);
        solver.skills.clear();
        solver.solve(from, to, 1).is_none()
    });
    assert!(useless.is_empty(), "nobody needs the object of {useless:?}");
}
