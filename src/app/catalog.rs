use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use eframe::egui::Vec2;
use serde_json::{json, Value};

use crate::app::categories::Category;
use crate::app::families::{self, Family};
use crate::data::assets::CelesteAssets;
use crate::data::celeste_atlas::Preview;
use crate::language;
use crate::map::document::children_mut;
use crate::map::items::Layer;
use crate::map::room::{decal_image, moving_decal, Painter};
use crate::plugins::{Kind, PluginRoom};

const VOCABULARY: &str = include_str!("../../assets/vocabulary.txt");

/// Everything that can be placed in a room.
#[derive(Default)]
pub struct Catalog {
    pub entries: Vec<Entry>,
    /// The same without one line per direction or look.
    pub families: Vec<Family>,
    previews: RefCell<HashMap<usize, Rc<Preview>>>,
    preview_room: Option<PluginRoom>,
}

pub struct Entry {
    pub id: String,
    pub name: String,
    pub layer: Layer,
    /// What it is for. Decals are all alike.
    pub category: Option<Category>,
    pub mods: Vec<String>,
    pub description: String,
    pub shape: Shape,
    pub item: Value,
    words: String,
    aliases: Vec<String>,
}

/// How an object is drawn with the mouse.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shape {
    Point,
    Rectangle,
    Line,
}

impl Catalog {
    pub fn load(assets: &CelesteAssets) -> Self {
        let vocabulary = parse_vocabulary(VOCABULARY);
        let mut entries = Vec::new();
        for layer in [Layer::Entities, Layer::Triggers] {
            entries.extend(placeables(assets, layer, &vocabulary));
        }
        entries.sort_by(|a, b| (!a.mods.is_empty(), &a.name).cmp(&(!b.mods.is_empty(), &b.name)));
        for layer in [Layer::FgDecals, Layer::BgDecals] {
            entries.extend(assets.atlas.decals().into_iter().map(|path| decal(path, layer)));
        }

        let preview_level = json!({
            "__name": "level", "name": "preview", "x": 0, "y": 0, "width": 320, "height": 184,
        });
        let preview_room = assets.plugins.as_ref().and_then(|p| p.room(&preview_level));
        Self { preview_room, ..Self::of(entries) }
    }

    fn of(entries: Vec<Entry>) -> Self {
        Self { families: families::gather(&entries), entries, ..Self::default() }
    }

    pub fn family_of(&self, entry: usize) -> Option<&Family> {
        self.families.iter().find(|family| family.entries.contains(&entry))
    }

    pub fn named(&self, layer: Layer, name: &str) -> Option<usize> {
        self.entries.iter().position(|entry| entry.layer == layer && entry.name == name)
    }

    /// Families matching the query, best first, common ones before others that match as well.
    pub fn search_families(&self, query: &str) -> Vec<&Family> {
        let query = simplify(query);
        let score = |family: &Family| {
            let best = family.entries.iter().filter_map(|&index| self.entries[index].score(&query)).max()?;
            let best = if simplify(&family.name) == query { 1000 } else { best };
            let common = if family.rank.is_some() { 120 } else { 0 };
            Some(best + common + if family.mods.is_empty() { 40 } else { 0 })
        };
        let mut found: Vec<(u32, &Family)> =
            self.families.iter().filter_map(|family| Some((score(family)?, family))).collect();
        found.sort_by_key(|(score, family)| (std::cmp::Reverse(*score), family.rank.unwrap_or(usize::MAX)));
        found.into_iter().map(|(_, family)| family).collect()
    }

    /// Entries of the layer matching the query, best first. Everything when it is empty.
    pub fn search(&self, layer: Layer, query: &str) -> Vec<usize> {
        self.search_all(&[layer], query)
    }

    pub fn search_all(&self, layers: &[Layer], query: &str) -> Vec<usize> {
        let query = simplify(query);
        let in_layer = self.entries.iter().enumerate().filter(|(_, e)| layers.contains(&e.layer));
        if query.is_empty() {
            return in_layer.map(|(i, _)| i).collect();
        }
        let mut found: Vec<(u32, usize)> =
            in_layer.filter_map(|(i, entry)| Some((entry.score(&query)?, i))).collect();
        found.sort_by_key(|&(score, i)| (std::cmp::Reverse(score), i));
        found.into_iter().map(|(_, i)| i).collect()
    }

    pub fn find(&self, id: &str, layer: Layer) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.layer == layer && entry.id == id)
    }

    /// How players call an object of the game.
    pub fn words_for(&self, id: &str) -> String {
        let entry = self.usual(id);
        entry.map(|entry| format!("{} {}", entry.words, entry.aliases.join(" "))).unwrap_or_default()
    }

    /// An object of the game the way one expects it, whatever it is for.
    pub fn usual(&self, id: &str) -> Option<&Entry> {
        let of_game = |entry: &Entry| {
            let of_mod = entry.mods.iter().any(|name| name != "Everest");
            entry.layer.kind().is_some() && !of_mod && entry.item["__name"] == id
        };
        let alike: Vec<usize> = (0..self.entries.len()).filter(|&index| of_game(&self.entries[index])).collect();
        // Those that are named like the object come before others made from it.
        let wanted = simplify(id);
        let named: Vec<usize> =
            alike.iter().copied().filter(|&index| simplify(&self.entries[index].name).contains(&wanted)).collect();
        let among = if named.is_empty() { alike } else { named };
        Some(&self.entries[families::most_usual(&among, &self.entries)?])
    }

    /// The object with the settings it lacks, as maps leave out those that were never changed.
    pub fn completed(&self, layer: Layer, item: &Value) -> Value {
        const OWN: [&str; 7] = ["x", "y", "width", "height", "id", "originX", "originY"];
        let mut completed = item.clone();
        let id = item["__name"].as_str().unwrap_or_default();
        let first = || self.entries.iter().find(|e| e.layer == layer && e.item["__name"] == id);
        let entry = self.usual(id).filter(|entry| entry.layer == layer).or_else(first);
        let usual = entry.filter(|_| layer.kind().is_some()).and_then(|entry| entry.item.as_object());
        for (key, value) in usual.into_iter().flatten() {
            let fits = !key.starts_with('_') && !OWN.contains(&key.as_str()) && !value.is_object();
            if fits && !value.is_array() && item[key].is_null() {
                completed[key] = value.clone();
            }
        }
        completed
    }

    /// Name to show for an object already in a map.
    pub fn name_of(&self, layer: Layer, item: &Value) -> String {
        let name = item["__name"].as_str().unwrap_or_default();
        if layer.kind().is_none() {
            return decal_name(item["texture"].as_str().unwrap_or("Decal"));
        }
        let alike = self.entries.iter().filter(|e| e.layer == layer && e.item["__name"] == name);
        // The variant with the most settings in common, the first of them when several do.
        let best = alike.rev().max_by_key(|entry| entry.in_common_with(item));
        best.map_or_else(|| name.to_string(), |entry| entry.name.clone())
    }

    pub fn forget_previews(&self) {
        self.previews.borrow_mut().clear();
    }

    pub fn known_preview(&self, index: usize) -> Option<Rc<Preview>> {
        self.previews.borrow().get(&index).cloned()
    }

    pub fn preview(&self, index: usize, assets: &CelesteAssets) -> Rc<Preview> {
        if let Some(images) = self.known_preview(index) {
            return images;
        }
        let entry = &self.entries[index];
        let images = Rc::new(self.draw(entry.layer, &self.in_picture(entry, assets), assets));
        self.previews.borrow_mut().insert(index, images.clone());
        images
    }

    /// Plugins expect the nodes that an object gets once placed.
    fn in_picture(&self, entry: &Entry, assets: &CelesteAssets) -> Value {
        let mut item = large_enough(&entry.item);
        let plugins = assets.plugins.as_ref().zip(entry.layer.kind());
        let nodes = plugins.map_or(0, |(plugins, kind)| plugins.node_limits(kind, &item).0);
        // Sized objects hide their way, the others need some length to be seen.
        let apart = if item["width"].is_number() { 0 } else { 24 };
        for i in 1..=nodes {
            children_mut(&mut item).push(json!({ "__name": "node", "x": i * apart, "y": 0 }));
        }
        item
    }

    /// Draws an object that is not in a room yet, relative to the room it would be in.
    pub fn draw(&self, layer: Layer, item: &Value, assets: &CelesteAssets) -> Preview {
        if layer.kind().is_none() {
            let (corner, atlas) = (Default::default(), &assets.atlas);
            let image = decal_image(item, corner, atlas);
            return Preview(image.map(|image| (image, moving_decal(item, corner, atlas))).into_iter().collect());
        }
        let Some((plugins, room)) = assets.plugins.as_ref().zip(self.preview_room.as_ref()) else {
            return Preview::default();
        };
        if layer == Layer::Triggers {
            return Preview::default();
        }
        let painter = Painter { assets, origin: Vec2::ZERO };
        let (mut sprites, mut images) = (Vec::new(), Vec::new());
        for drawn in plugins.draw_one(room, item) {
            let mut moving = painter.animation(&drawn, &assets.loops);
            painter.paint(drawn, &mut images, &mut Vec::new());
            sprites.extend(images.drain(..).map(|(depth, image)| (depth, image, moving.take())));
        }
        sprites.sort_by(|a, b| b.0.total_cmp(&a.0));
        Preview(sprites.into_iter().map(|(_, image, moving)| (image, moving)).collect())
    }
}

/// Objects start as small as they can be, which does not show what they look like.
fn large_enough(item: &Value) -> Value {
    const SIDES: [&str; 2] = ["width", "height"];
    let sized = SIDES.iter().filter(|side| item[**side].is_number()).count();
    let least = if sized == 2 { 32.0 } else { 24.0 };
    let mut item = item.clone();
    for side in SIDES {
        if item[side].as_f64().is_some_and(|length| length < least) {
            item[side] = (least as i64).into();
        }
    }
    item
}

/// `1-forsakencity\\sign_park.png` is a sign park.
fn decal_name(texture: &str) -> String {
    let file = texture.rsplit(['/', '\\']).next().unwrap_or(texture);
    file.strip_suffix(".png").unwrap_or(file).replace('_', " ")
}

fn placeables(
    assets: &CelesteAssets,
    layer: Layer,
    vocabulary: &HashMap<String, Arc<Vec<String>>>,
) -> Vec<Entry> {
    let Some((plugins, kind)) = assets.plugins.as_ref().zip(layer.kind()) else {
        return Vec::new();
    };
    let to_entry = |placement: crate::plugins::Placement| {
        let name = placement.item["__name"].as_str().unwrap_or_default().to_string();
        let words = format!("{} {name} {}", placement.name, placement.mods.join(" "));
        Entry {
            words: simplify(&words),
            aliases: vocabulary.get(&name).map(|a| a.to_vec()).unwrap_or_default(),
            id: placement.id,
            name: placement.name,
            category: Some(Category::of(layer, &name)),
            layer,
            mods: placement.mods,
            description: placement.description,
            shape: match (kind, placement.shape.as_str()) {
                (Kind::Trigger, _) | (_, "rectangle") => Shape::Rectangle,
                (_, "line") => Shape::Line,
                _ => Shape::Point,
            },
            item: placement.item,
        }
    };
    plugins.placements(kind).into_iter().map(to_entry).collect()
}

fn decal(path: String, layer: Layer) -> Entry {
    Entry {
        words: simplify(&path),
        aliases: Vec::new(),
        id: path.clone(),
        name: path.clone(),
        category: None,
        layer,
        mods: Vec::new(),
        description: String::new(),
        shape: Shape::Point,
        item: json!({
            "__name": "decal", "texture": format!("{path}.png"), "x": 0, "y": 0,
            "scaleX": 1, "scaleY": 1,
        }),
    }
}

impl Entry {
    /// How many settings an object has as in this entry. Maps leave out those that are off.
    fn in_common_with(&self, item: &Value) -> usize {
        let off = |value: &Value| value == false || value == 0 || value == "";
        let settings = self.item.as_object().into_iter().flatten();
        settings.filter(|(key, value)| item[key.as_str()] == **value || item[key.as_str()].is_null() && off(value)).count()
    }

    fn score(&self, query: &str) -> Option<u32> {
        let name = simplify(&self.name);
        let shown = simplify(&language::name(&self.name));
        if name == query || shown == query {
            return Some(1000);
        }
        if name.starts_with(query) || shown.starts_with(query) {
            return Some(800);
        }
        if let Some(alias) = self.aliases.iter().filter(|a| a.contains(query)).map(String::len).min() {
            return Some(700 - alias.min(100) as u32);
        }
        let words: Vec<&str> = query.split(' ').collect();
        let haystack = format!("{} {} {shown}", self.words, self.aliases.join(" "));
        if words.iter().all(|word| haystack.contains(word)) {
            let in_name = words.iter().filter(|word| name.contains(**word) || shown.contains(**word)).count() as u32;
            return Some(400 + in_name * 50);
        }
        let close = |word: &&str| {
            word.len() > 3 && haystack.split(' ').any(|other| is_one_typo_away(word, other))
        };
        words.iter().all(|word| haystack.contains(word) || close(word)).then_some(200)
    }
}

fn parse_vocabulary(text: &str) -> HashMap<String, Arc<Vec<String>>> {
    text.lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| {
            let (name, aliases) = line.split_once(':')?;
            Some((name.to_string(), Arc::new(aliases.split(',').map(simplify).collect())))
        })
        .collect()
}

/// Lowercase words without accents nor punctuation, `camelCase` split.
pub(super) fn simplify(text: &str) -> String {
    let mut simple = String::with_capacity(text.len());
    let mut previous_is_lower = false;
    for c in text.chars() {
        if c.is_uppercase() && previous_is_lower {
            simple.push(' ');
        }
        previous_is_lower = c.is_lowercase();
        match c.to_lowercase().next().unwrap_or(c) {
            'à' | 'á' | 'â' | 'ã' | 'ä' => simple.push('a'),
            'è' | 'é' | 'ê' | 'ë' => simple.push('e'),
            'ì' | 'í' | 'î' | 'ï' => simple.push('i'),
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' => simple.push('o'),
            'ù' | 'ú' | 'û' | 'ü' => simple.push('u'),
            'ç' => simple.push('c'),
            'ñ' => simple.push('n'),
            'œ' => simple.push_str("oe"),
            'ß' => simple.push_str("ss"),
            'ё' => simple.push('е'),
            c if c.is_alphanumeric() => simple.push(c),
            _ => simple.push(' '),
        }
    }
    simple.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(super) fn is_one_typo_away(a: &str, b: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let (short, long) = if a.len() <= b.len() { (&a, &b) } else { (&b, &a) };
    if long.len() - short.len() > 1 {
        return false;
    }
    let same_start = short.iter().zip(long.iter()).take_while(|(x, y)| x == y).count();
    if short.len() < long.len() {
        return short[same_start..] == long[same_start + 1..];
    }
    let (rest_a, rest_b) = (&short[same_start..], &long[same_start..]);
    let swapped = rest_a.len() >= 2
        && rest_a[0] == rest_b[1]
        && rest_a[1] == rest_b[0]
        && rest_a[2..] == rest_b[2..];
    rest_a.is_empty() || rest_a[1..] == rest_b[1..] || swapped
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn named(id: &str, name: &str, layer: Layer) -> Entry {
        Entry { name: name.into(), item: json!({ "__name": id }), ..decal(name.into(), layer) }
    }

    fn catalog() -> Catalog {
        let vocabulary = parse_vocabulary(VOCABULARY);
        let entry = |name: &str, label: &str, layer: Layer| Entry {
            id: name.into(),
            name: label.into(),
            category: None,
            layer,
            mods: Vec::new(),
            description: String::new(),
            shape: Shape::Point,
            item: json!({ "__name": name }),
            words: simplify(&format!("{label} {name}")),
            aliases: vocabulary.get(name).map(|a| a.to_vec()).unwrap_or_default(),
        };
        Catalog {
            entries: vec![
                entry("spinner", "Crystal Spinner (Blue)", Layer::Entities),
                entry("jumpThru", "Jump Through (Wood)", Layer::Entities),
                entry("refill", "Refill", Layer::Entities),
                entry("zipMover", "Zip Mover", Layer::Entities),
                entry("moveBlock", "Move Block", Layer::Entities),
                entry("swapBlock", "Swap Block", Layer::Entities),
                entry("dreamBlock", "Dream Block", Layer::Entities),
                entry("windTrigger", "Wind", Layer::Triggers),
            ],
            ..Default::default()
        }
    }

    #[test]
    fn settings_a_map_leaves_out_are_known() {
        let mut catalog = catalog();
        catalog.entries[2].item = json!({
            "__name": "refill", "x": 0, "width": 8, "oneUse": false, "twoDash": false, "_type": "a",
        });
        let completed = catalog.completed(Layer::Entities, &json!({ "__name": "refill", "x": 40, "twoDash": true }));
        assert_eq!(completed, json!({ "__name": "refill", "x": 40, "twoDash": true, "oneUse": false }));
        let unknown = json!({ "__name": "strange", "x": 1 });
        assert_eq!(catalog.completed(Layer::Entities, &unknown), unknown);
    }

    #[test]
    fn objects_are_named_by_their_settings() {
        let berry = |name: &str, moon: bool, winged: bool| {
            let item = json!({ "__name": "strawberry", "moon": moon, "winged": winged });
            Entry { item, ..named("strawberry", name, Layer::Entities) }
        };
        let entries =
            vec![berry("Moonberry", true, false), berry("Strawberry", false, false), berry("Strawberry (Winged)", false, true)];
        let catalog = Catalog::of(entries);
        let name = |item: Value| catalog.name_of(Layer::Entities, &item);
        assert_eq!(name(json!({ "__name": "strawberry", "x": 8 })), "Strawberry");
        assert_eq!(name(json!({ "__name": "strawberry", "moon": true })), "Moonberry");
        assert_eq!(name(json!({ "__name": "strawberry", "winged": true })), "Strawberry (Winged)");
        assert_eq!(catalog.usual("strawberry").unwrap().name, "Strawberry");
        assert_eq!(catalog.completed(Layer::Entities, &json!({ "__name": "strawberry" }))["moon"], false);
    }

    fn names(layer: Layer, query: &str) -> Vec<String> {
        let catalog = catalog();
        catalog.search(layer, query).iter().map(|&i| catalog.entries[i].id.clone()).collect()
    }

    #[test]
    fn finds_entities_by_what_players_call_them() {
        assert_eq!(names(Layer::Entities, "spike ball")[0], "spinner");
        assert_eq!(names(Layer::Entities, "wood platform")[0], "jumpThru");
        assert_eq!(names(Layer::Entities, "green diamond")[0], "refill");
        assert_eq!(names(Layer::Entities, "dash through")[0], "dreamBlock");
        assert_eq!(names(Layer::Entities, "boule à pics")[0], "spinner");
        assert_eq!(names(Layer::Triggers, "vent"), ["windTrigger"]);
    }

    #[test]
    fn one_description_can_match_several_entities() {
        let mut found = names(Layer::Entities, "moving block");
        found.sort();
        assert_eq!(found, ["moveBlock", "swapBlock", "zipMover"]);
    }

    #[test]
    fn typos_and_case_are_forgiven() {
        assert_eq!(names(Layer::Entities, "REFILL"), ["refill"]);
        assert_eq!(names(Layer::Entities, "cristal spiner")[0], "spinner");
        assert!(names(Layer::Entities, "qwerty").is_empty());
    }

    #[test]
    fn an_empty_query_lists_the_layer() {
        assert_eq!(names(Layer::Entities, " ").len(), 7);
    }

    #[test]
    fn typos_are_one_edit_at_most() {
        assert!(is_one_typo_away("spinner", "spiner"));
        assert!(is_one_typo_away("blcok", "block"));
        assert!(!is_one_typo_away("spring", "string1"));
    }

    #[test]
    fn variants_keep_what_was_set_and_come_back_next_time() {
        use crate::app::CelesteMapEditor;
        let spikes = |id: &str, name: &str, kind: &str| {
            let mut entry = named(id, name, Layer::Entities);
            entry.item = json!({ "__name": id, "type": kind, "width": 8 });
            entry
        };
        let entries = vec![
            spikes("spikesDown", "Spikes (Down, Default)", "default"),
            spikes("spikesUp", "Spikes (Up, Cliffside)", "cliffside"),
            spikes("spikesUp", "Spikes (Up, Default)", "default"),
        ];
        let mut editor = CelesteMapEditor { catalog: Catalog::of(entries), ..Default::default() };
        editor.place_entry(2);
        editor.placing.as_mut().unwrap().item["width"] = json!(24);
        editor.place_variant(1);
        let item = &editor.placing.as_ref().unwrap().item;
        assert_eq!(*item, json!({ "__name": "spikesUp", "type": "cliffside", "width": 24 }));

        editor.remember_placed();
        editor.placing = None;
        let family = &editor.catalog.families[0];
        assert_eq!(editor.variant_of(family), 1);
        assert_eq!(editor.recent_families(Layer::Entities).count(), 1);
        editor.place_entry(0);
        editor.remember_placed();
        assert_eq!(editor.placed.len(), 1, "variants of an object are remembered once");
    }

    #[test]
    fn searches_find_an_object_once_and_common_ones_first() {
        let mut entries = vec![
            named("mod/spikes", "Spikes", Layer::Entities),
            named("spikesDown", "Spikes (Down)", Layer::Entities),
            named("spikesUp", "Spikes (Up)", Layer::Entities),
        ];
        entries[0].mods = vec!["Mod".to_string()];
        let catalog = Catalog::of(entries);
        let found = catalog.search_families("spikes");
        assert_eq!(found.iter().map(|family| family.entries.len()).collect::<Vec<_>>(), [2, 1]);
    }

    #[test]
    fn searching_from_far_down_the_list_is_safe() {
        use crate::app::CelesteMapEditor;
        use crate::map::document::Document;
        use crate::map::file::MapFile;
        use crate::ui::tools::Tool;
        use eframe::egui::{pos2, vec2, Context, Event, RawInput, Rect};

        let entry = |i: u32| {
            let name = if i.is_multiple_of(20) { format!("Spring {i}") } else { format!("Block {i}") };
            Entry { name: name.clone(), ..decal(name, Layer::Entities) }
        };
        let mut editor = CelesteMapEditor {
            catalog: Catalog::of((0..500).map(entry).collect()),
            tool: Tool::Place,
            search: "block".to_string(),
            ..Default::default()
        };
        editor.show_map(MapFile::new(std::path::Path::new("a.bin"), Document::empty("a"), None));
        let ctx = Context::default();
        let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 800.0));
        let frame = |editor: &mut CelesteMapEditor, events| {
            let input = RawInput { screen_rect: Some(screen), events, ..Default::default() };
            format!("{:?}", ctx.run(input, |ctx| editor.show(ctx)).shapes)
        };
        let list = pos2(1100.0, 400.0);
        for _ in 0..40 {
            frame(&mut editor, vec![Event::PointerMoved(list), Event::Scroll(vec2(0.0, -400.0))]);
        }
        assert!(!frame(&mut editor, vec![]).contains("Block 1"), "the list was not scrolled");
        editor.search = "spring".to_string();
        assert!(frame(&mut editor, vec![]).contains("Spring 0"));
    }
}
