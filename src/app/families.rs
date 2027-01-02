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
        family.usual = most_usual(&family.entries, entries).unwrap_or(family.usual);
    }
    families
}

/// The first of those that are as usual.
pub fn most_usual(among: &[usize], entries: &[Entry]) -> Option<usize> {
    let usual = |index: &&usize| {
        let parts = parts(&entries[**index].name);
        let plain = parts.iter().filter(|part| USUAL.contains(&part.to_lowercase().as_str())).count();
        (parts.is_empty(), plain)
    };
    among.iter().rev().max_by_key(usual).copied()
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

/// One choice per part of the names, or a single one when they cannot be told apart.
pub fn choices<'a>(family: &Family, entries: &'a [Entry], current: usize) -> Vec<Choice<'a>> {
    let table = table(family, entries);
    let Some(now) = family.entries.iter().position(|&index| index == current) else { return Vec::new() };
    let choice = |side: usize| {
        let mut options: Vec<&str> = Vec::new();
        for parts in &table {
            if !options.contains(&parts[side]) {
                options.push(parts[side]);
            }
        }
        Choice { options, chosen: table[now][side] }
    };
    (0..table[now].len()).map(choice).filter(|choice| choice.options.len() > 1).collect()
}

/// The variant with an option instead of the one on the same side, and as much of the rest as possible.
pub fn with_option(family: &Family, entries: &[Entry], current: usize, old: &str, new: &str) -> usize {
    let table = table(family, entries);
    let Some(now) = family.entries.iter().position(|&index| index == current) else { return current };
    let Some(side) = table[now].iter().position(|part| *part == old) else { return current };
    let alike = |row: &usize| table[now].iter().zip(&table[*row]).filter(|(a, b)| a == b).count();
    let fits = (0..table.len()).filter(|&row| table[row][side] == new);
    fits.rev().max_by_key(alike).map_or(current, |row| family.entries[row])
}

/// Whether a setting only says which variant it is.
pub fn tells_variants(family: &Family, entries: &[Entry], key: &str) -> bool {
    let first = &entries[family.usual].item[key];
    family.entries.iter().any(|&index| entries[index].item[key] != *first)
}

/// Parts of each variant, as many for all of them. Some leave out a part that others have,
/// such as `Steerable`.
fn table<'a>(family: &Family, entries: &'a [Entry]) -> Vec<Vec<&'a str>> {
    let names = || family.entries.iter().map(|&index| entries[index].name.as_str());
    let rows: Vec<Vec<&str>> = names().map(parts).collect();
    let most = rows.iter().map(Vec::len).max().unwrap_or_default();
    if most > 0 && rows.iter().all(|row| row.len() == most) {
        return rows;
    }
    let filled = (0..most).filter(|_| rows.iter().all(|row| row.len() + 1 >= most)).find_map(|missing| {
        let long: Vec<&Vec<&str>> = rows.iter().filter(|row| row.len() == most).collect();
        let fill = |row: &Vec<&'a str>| {
            let mut row = row.clone();
            if row.len() < most {
                row.insert(missing, PLAIN);
            }
            let known = |side: usize| side == missing || long.iter().any(|other| other[side] == row[side]);
            (0..most).all(known).then_some(row)
        };
        rows.iter().map(fill).collect::<Option<Vec<_>>>()
    });
    filled.unwrap_or_else(|| {
        let whole = |name: &'a str| Some(split(name).1).filter(|variant| !variant.is_empty()).unwrap_or(PLAIN);
        names().map(|name| vec![whole(name)]).collect()
    })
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
    fn parts_that_some_variants_leave_out_are_a_choice_too() {
        let names = ["Block (Up, Fast)", "Block (Up, Steerable, Fast)", "Block (Left, Steerable, Slow)", "Block (Left, Slow)"];
        let entries: Vec<Entry> = names.into_iter().map(|name| named("a", name, Layer::Entities)).collect();
        let families = gather(&entries);
        let options: Vec<_> = choices(&families[0], &entries, 0).into_iter().map(|choice| choice.options).collect();
        assert_eq!(options, [["Up", "Left"], ["Normal", "Steerable"], ["Fast", "Slow"]]);
        assert_eq!(with_option(&families[0], &entries, 0, "Normal", "Steerable"), 1);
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
