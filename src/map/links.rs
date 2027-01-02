//! Objects that act on each other: switches and their gates, and whatever shares a flag.

use std::collections::BTreeMap;

use eframe::egui::Vec2;
use serde_json::Value;

use crate::map::document::{child, children};
use crate::map::items::{position, ItemId, Layer};

/// From what acts to what reacts.
pub type Link = (ItemId, ItemId);

/// An object with a flag, and whether it sets it.
type Used = (ItemId, bool);

pub fn in_room(level: &Value) -> Vec<Link> {
    let mut links = switches(level);
    for group in flags_in(level).into_values() {
        let (acting, reacting): (Vec<Used>, Vec<Used>) = group.into_iter().partition(|(_, acts)| *acts);
        let pairs = acting.iter().flat_map(|from| reacting.iter().map(|to| (from.0, to.0)));
        links.extend(pairs.filter(|(from, to)| from != to));
    }
    links.sort();
    links.dedup();
    links
}

/// Objects of a room that use one of these flags.
pub fn using(level: &Value, flags: &[String]) -> Vec<ItemId> {
    let found = flags_in(level).into_iter().filter(|(flag, _)| flags.contains(flag));
    let mut items: Vec<ItemId> = found.flat_map(|(_, group)| group).map(|(id, _)| id).collect();
    items.sort();
    items.dedup();
    items
}

/// Flags an object sets or waits for.
pub fn flags(item: &Value) -> Vec<String> {
    let attributes = item.as_object().into_iter().flatten();
    let named = attributes.filter(|(key, _)| names_flag(key)).filter_map(|(_, value)| value.as_str());
    let each = named.flat_map(|list| list.split(','));
    each.map(|flag| flag.trim().trim_start_matches('!').to_string()).filter(|f| !f.is_empty()).collect()
}

fn names_flag(key: &str) -> bool {
    let key = key.to_lowercase();
    key.ends_with("flag") || key.ends_with("flags") || key.starts_with("flagon") || key.starts_with("flagson")
}

fn sets_flags(name: &str) -> bool {
    let name = name.to_lowercase();
    !name.contains("gate") && (name.contains("switch") || name.contains("button") || name.ends_with("/flagtrigger"))
}

fn flags_in(level: &Value) -> BTreeMap<String, Vec<Used>> {
    let mut users: BTreeMap<String, Vec<Used>> = BTreeMap::new();
    for layer in [Layer::Entities, Layer::Triggers] {
        for (index, item) in children(child(level, layer.element())).iter().enumerate() {
            let acts = sets_flags(name(item));
            for flag in flags(item) {
                users.entry(flag).or_default().push((ItemId { layer, index }, acts));
            }
        }
    }
    users
}

fn name(item: &Value) -> &str {
    item["__name"].as_str().unwrap_or_default()
}

/// Those the game links without a flag.
fn switches(level: &Value) -> Vec<Link> {
    let entities = children(child(level, Layer::Entities.element()));
    let id = |index| ItemId { layer: Layer::Entities, index };
    let named = |wanted: &[&str]| -> Vec<usize> {
        (0..entities.len()).filter(|&i| wanted.contains(&name(&entities[i]))).collect()
    };
    let of_type = |i: &usize, wanted: &str| entities[*i]["type"] == wanted;

    let temple = named(&["templeGate"]);
    let mut opened = named(&["switchGate"]);
    opened.extend(temple.iter().filter(|i| of_type(i, "TouchSwitches")));
    let touched = named(&["touchSwitch"]);
    let mut links: Vec<Link> =
        touched.iter().flat_map(|from| opened.iter().map(|to| (id(*from), id(*to)))).collect();

    // A dash switch takes the nearest gate no other one has, as in the game.
    let mut free: Vec<usize> = temple.into_iter().filter(|i| of_type(i, "NearestSwitch")).collect();
    let pressed = named(&["dashSwitchH", "dashSwitchV"]);
    let all = free.clone();
    for from in pressed {
        if entities[from]["allGates"] == true {
            links.extend(all.iter().map(|to| (id(from), id(*to))));
            continue;
        }
        let away = |to: &usize| (position(&entities[*to]) - position(&entities[from])).length_sq();
        let nearest = free.iter().copied().min_by(|a, b| away(a).total_cmp(&away(b)));
        if let Some(to) = nearest {
            free.retain(|gate| *gate != to);
            links.push((id(from), id(to)));
        }
    }

    for from in named(&["colorSwitch"]) {
        let color = entities[from]["type"].as_str().unwrap_or("red").to_lowercase();
        let blocks = named(&[&format!("{color}Blocks")]);
        let doors = named(&["clutterDoor"]).into_iter().filter(|i| of_type(i, &color));
        links.extend(blocks.into_iter().chain(doors).map(|to| (id(from), id(to))));
    }
    links
}

/// The two ends of the head of an arrow pointing at `to`.
pub fn arrow_head(from: Vec2, to: Vec2, size: f32) -> [Vec2; 2] {
    let back = (from - to).normalized() * size;
    let side = back.rot90() * 0.5;
    [to + back + side, to + back - side]
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn level(entities: Value, triggers: Value) -> Value {
        json!({ "__children": [
            { "__name": "entities", "__children": entities },
            { "__name": "triggers", "__children": triggers },
        ] })
    }

    fn entity(index: usize) -> ItemId {
        ItemId { layer: Layer::Entities, index }
    }

    #[test]
    fn touch_switches_open_every_gate_of_the_room() {
        let level = level(
            json!([
                { "__name": "touchSwitch" }, { "__name": "switchGate" }, { "__name": "touchSwitch" },
                { "__name": "templeGate", "type": "TouchSwitches" },
                { "__name": "templeGate", "type": "HoldingTheo" },
            ]),
            json!([]),
        );
        let wanted = [(0, 1), (0, 3), (2, 1), (2, 3)].map(|(a, b)| (entity(a), entity(b)));
        assert_eq!(in_room(&level), wanted);
    }

    #[test]
    fn dash_switches_open_the_nearest_gate_left() {
        let gate = |x: i32| json!({ "__name": "templeGate", "type": "NearestSwitch", "x": x, "y": 0 });
        let switch = |x: i32, all: bool| json!({ "__name": "dashSwitchH", "x": x, "y": 0, "allGates": all });
        let one_each = level(json!([gate(100), gate(40), switch(50, false), switch(30, false)]), json!([]));
        assert_eq!(in_room(&one_each), [(entity(2), entity(1)), (entity(3), entity(0))]);
        let all = level(json!([gate(100), gate(40), switch(50, true)]), json!([]));
        assert_eq!(in_room(&all), [(entity(2), entity(0)), (entity(2), entity(1))]);
    }

    #[test]
    fn objects_with_the_same_flag_are_linked() {
        let level = level(
            json!([
                { "__name": "MaxHelpingHand/FlagTouchSwitch", "flag": "door" },
                { "__name": "MaxHelpingHand/FlagSwitchGate", "flag": "door" },
                { "__name": "MaxHelpingHand/FlagSwitchGate", "flag": "other" },
                { "__name": "lightbeam", "flag": "", "FlagColors": "127336" },
            ]),
            json!([{ "__name": "everest/flagTrigger", "flag": "other" }]),
        );
        let trigger = ItemId { layer: Layer::Triggers, index: 0 };
        assert_eq!(in_room(&level), [(entity(0), entity(1)), (trigger, entity(2))]);
        assert_eq!(using(&level, &["door".to_string()]), [entity(0), entity(1)]);
    }

    #[test]
    fn several_flags_can_be_listed() {
        let door = json!({ "__name": "door", "requiredFlags": "a, !b,", "flagColor": "ff0000" });
        assert_eq!(flags(&door), ["a", "b"]);
    }
}
