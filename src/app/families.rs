//! Objects that only differ by a direction or a look, seen as one.

use std::collections::HashMap;

use crate::app::catalog::Entry;
use crate::app::categories::Category;
use crate::map::items::Layer;

const COMMON: &str = include_str!("../../assets/common.txt");
/// Variants to start with when there is a choice.
const USUAL: [&str; 11] = [
    "default", "normal", "up", "blue", "wood", "green", "both", "stone", "horizontal", "nearest switch", "moving",
];

#[derive(Debug)]
pub struct Family {
    pub name: String,
    pub layer: Layer,
    pub category: Option<Category>,
    /// Places in the catalog of its variants.
    pub entries: Vec<usize>,
    /// The one to start with.
    pub usual: usize,
    pub mods: String,
    /// Place among what most maps use, if it is there.
    pub rank: Option<usize>,
    /// What it does, in a few words.
    pub help: String,
}

pub fn gather(entries: &[Entry]) -> Vec<Family> {
    let common = common();
    let mut families: Vec<Family> = Vec::new();
    let mut known: HashMap<(Layer, String, String), usize> = HashMap::new();
    for (index, entry) in entries.iter().enumerate().filter(|(_, entry)| entry.layer.kind().is_some()) {
        let (base, _) = split(&entry.name);
        let mods = entry.mods.join(", ");
        let id = entry.item["__name"].as_str().unwrap_or_default();
        let place = common.get(&(entry.layer, id));
        let at = *known.entry((entry.layer, base.to_string(), mods.clone())).or_insert_with(|| {
            families.push(Family {
                name: base.to_string(),
                layer: entry.layer,
                category: entry.category,
                entries: Vec::new(),
                usual: index,
                mods,
                rank: None,
                help: entry.description.clone(),
            });
            families.len() - 1
        });
        let family = &mut families[at];
        family.entries.push(index);
        if let Some((rank, help)) = place.filter(|(rank, _)| family.rank.is_none_or(|known| *rank < known)) {
            family.rank = Some(*rank);
            if entry.description.is_empty() {
                family.help = help.to_string();
            }
        }
    }
    for family in &mut families {
        let usual = |index: &&usize| {
            let parts = parts(&entries[**index].name);
            let plain = parts.iter().filter(|part| USUAL.contains(&part.to_lowercase().as_str())).count();
            (parts.is_empty(), plain)
        };
        // The first of those that are as usual.
        family.usual = *family.entries.iter().rev().max_by_key(usual).unwrap_or(&family.usual);
    }
    families
}

fn common() -> HashMap<(Layer, &'static str), (usize, &'static str)> {
    let mut layer = Layer::Entities;
    let mut common = HashMap::new();
    for (rank, line) in COMMON.lines().filter(|line| !line.starts_with('#')).enumerate() {
        match line.split_once(':') {
            Some((id, help)) => {
                common.insert((layer, id), (rank, help.trim()));
            }
            None => layer = if line == "[triggers]" { Layer::Triggers } else { Layer::Entities },
        }
    }
    common
}

/// `Spikes (Up, Cliffside)` is the variant `Up, Cliffside` of `Spikes`.
fn split(name: &str) -> (&str, &str) {
    match name.split_once(" (") {
        Some((base, variant)) => (base, variant.trim_end_matches(')')),
        None => (name, ""),
    }
}

fn parts(name: &str) -> Vec<&str> {
    let (_, variant) = split(name);
    variant.split(") (").flat_map(|part| part.split(", ")).filter(|part| !part.is_empty()).collect()
}

/// What can be chosen for an object, such as a direction then a look.
pub struct Choice<'a> {
    pub options: Vec<&'a str>,
    pub chosen: &'a str,
}

const PLAIN: &str = "Normal";

/// One choice per part of the name when all variants have the same ones, or else a single one.
pub fn choices<'a>(family: &Family, entries: &'a [Entry], current: usize) -> Vec<Choice<'a>> {
    if family.entries.len() < 2 {
        return Vec::new();
    }
    let sides = sides(family, entries);
    let now = variant(&entries[current].name, sides);
    (0..sides.max(1))
        .map(|side| {
            let mut options: Vec<&str> = Vec::new();
            for &index in &family.entries {
                let option = variant(&entries[index].name, sides)[side];
                if !options.contains(&option) {
                    options.push(option);
                }
            }
            Choice { options, chosen: now[side] }
        })
        .filter(|choice| choice.options.len() > 1)
        .collect()
}

/// The variant with an option instead of the one on the same side, and as much of the rest as possible.
pub fn with_option(family: &Family, entries: &[Entry], current: usize, old: &str, new: &str) -> usize {
    let sides = sides(family, entries);
    let now = variant(&entries[current].name, sides);
    let Some(side) = now.iter().position(|part| *part == old) else { return current };
    let alike = |index: &&usize| {
        let other = variant(&entries[**index].name, sides);
        now.iter().zip(&other).filter(|(a, b)| a == b).count()
    };
    let fits = family.entries.iter().filter(|index| variant(&entries[**index].name, sides)[side] == new);
    fits.rev().max_by_key(alike).copied().unwrap_or(current)
}

/// Whether a setting only says which variant it is.
pub fn tells_variants(family: &Family, entries: &[Entry], key: &str) -> bool {
    let first = &entries[family.usual].item[key];
    family.entries.iter().any(|&index| entries[index].item[key] != *first)
}

/// Number of parts when all variants have as many, or zero.
fn sides(family: &Family, entries: &[Entry]) -> usize {
    let mut counts = family.entries.iter().map(|&index| parts(&entries[index].name).len());
    let first = counts.next().unwrap_or_default();
    if counts.all(|count| count == first) { first } else { 0 }
}

fn variant(name: &str, sides: usize) -> Vec<&str> {
    if sides > 0 {
        return parts(name);
    }
    let (_, variant) = split(name);
    vec![if variant.is_empty() { PLAIN } else { variant }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::catalog::tests::named;

    fn spikes() -> Vec<Entry> {
        let names = ["Spikes (Down, Cliffside)", "Spikes (Down, Default)", "Spikes (Up, Cliffside)", "Spikes (Up, Default)"];
        names.into_iter().map(|name| named("spikesUp", name, Layer::Entities)).collect()
    }

    #[test]
    fn variants_are_one_object_with_choices() {
        let entries = spikes();
        let families = gather(&entries);
        assert_eq!(families.len(), 1);
        let family = &families[0];
        assert_eq!((family.name.as_str(), family.usual), ("Spikes", 3));
        assert!(family.rank.is_some() && !family.help.is_empty());
        let choices = choices(family, &entries, 3);
        assert_eq!(choices.len(), 2);
        assert_eq!(choices[0].options, ["Down", "Up"]);
        assert_eq!((choices[1].chosen, choices[1].options.len()), ("Default", 2));
        assert_eq!(with_option(family, &entries, 3, "Up", "Down"), 1);
        assert_eq!(with_option(family, &entries, 1, "Default", "Cliffside"), 0);
    }

    #[test]
    fn variants_without_the_same_parts_are_a_single_choice() {
        let entries: Vec<Entry> = ["Refill", "Refill (Two Dashes)"]
            .into_iter()
            .map(|name| named("refill", name, Layer::Entities))
            .collect();
        let families = gather(&entries);
        assert_eq!(families[0].usual, 0);
        let choices = choices(&families[0], &entries, 0);
        assert_eq!(choices[0].options, ["Normal", "Two Dashes"]);
        assert_eq!(with_option(&families[0], &entries, 0, "Normal", "Two Dashes"), 1);
    }

    #[test]
    fn the_same_name_in_another_mod_is_another_object() {
        let mut entries = vec![named("a", "Booster", Layer::Entities), named("b", "Booster (Purple)", Layer::Entities)];
        entries[1].mods = vec!["Vortex".to_string()];
        assert_eq!(gather(&entries).len(), 2);
    }

    #[test]
    fn settings_that_tell_variants_are_known() {
        let mut entries = spikes();
        for (entry, kind) in entries.iter_mut().zip(["cliffside", "default", "cliffside", "default"]) {
            entry.item["type"] = kind.into();
            entry.item["width"] = 8.into();
        }
        let families = gather(&entries);
        assert!(tells_variants(&families[0], &entries, "type"));
        assert!(!tells_variants(&families[0], &entries, "width"));
    }

    #[test]
    fn help_is_short_enough_for_a_line() {
        for ((_, id), (_, help)) in common() {
            assert!((5..=72).contains(&help.len()), "{id}: {help}");
        }
    }
}
