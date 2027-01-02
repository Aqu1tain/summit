//! Choosing what to place by looking: what most maps use first, one picture per object,
//! and its directions and looks once it is chosen.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use eframe::egui::{self, vec2, Align2, Color32, FontId, Rect, Response, RichText, Sense, Stroke, TextStyle, Ui, Vec2};

use crate::language::{self, say, t};
use crate::app::categories::Category;
use crate::app::families::{choices, tells_variants, with_option, Family};
use crate::app::favorites::SLOTS;
use crate::app::{CelesteMapEditor, Placing};
use crate::map::items::Layer;
use crate::plugins::Field;
use crate::ui::library::{fields_of, title};
use crate::ui::paint::paint_preview;
use crate::ui::theme::{EDGE, HOVERED, RAISED, TEXT, TEXT_MUTED, TEXT_SECONDARY};
use crate::ui::widgets::{font_for_words, icon_button, paint_text, row, search, section};
use crate::ui::{form, icons};

/// Time spent per frame on objects seen for the first time.
const PREVIEW_BUDGET: Duration = Duration::from_millis(4);
const CARD_WIDTH: f32 = 56.0;
const CARD_HEIGHT: f32 = 74.0;
const PICTURE: f32 = 36.0;
const GAP: f32 = 4.0;
const SMALL_TEXT: f32 = 10.5;
const LINE_HEIGHT: f32 = 42.0;
const SETTING_HEIGHT: f32 = 36.0;
/// Enough to recognize what was just used without taking over the panel.
const RECENT: usize = 8;

const TABS: [(Layer, &str); 3] =
    [(Layer::Entities, "Objects"), (Layer::Triggers, "Triggers"), (Layer::FgDecals, "Decals")];

pub fn show(editor: &mut CelesteMapEditor, ui: &mut Ui) {
    let decals = editor.library_layer.kind().is_none();
    ui.horizontal(|ui| {
        for (layer, label) in TABS {
            let current = editor.library_layer == layer || (decals && layer == Layer::FgDecals);
            if ui.selectable_label(current, t(label)).clicked() && !current {
                editor.library_layer = layer;
                editor.category = None;
            }
        }
    });
    let hint = match editor.library_layer {
        Layer::Entities => "Search, like spike ball",
        Layer::Triggers => "Search, like wind or camera",
        _ => "Search, like flag or tree",
    };
    let input = search(ui, &mut editor.search, hint);
    if std::mem::take(&mut editor.search_focus) {
        input.request_focus();
    }
    if decals {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut editor.library_layer, Layer::FgDecals, t("In front"));
            ui.selectable_value(&mut editor.library_layer, Layer::BgDecals, t("Behind"));
            if ui.button(t("Import…")).on_hover_text(t("Your images, several with a number for one that moves")).clicked() {
                let picked = rfd::FileDialog::new().add_filter("Image", &["png"]).pick_files();
                if let Some(name) = picked.and_then(|files| editor.import_decals(&files)) {
                    editor.place_decal(&name);
                }
            }
        });
    }
    let first = input.lost_focus() && ui.input().key_pressed(egui::Key::Enter);
    favorites(editor, ui);

    let fields = editor.placing.as_ref().map_or(Vec::new(), |placing| placing_fields(editor, placing));
    let below = if editor.placing.is_some() { height_of_settings(editor, ui, fields.len()) } else { 0.0 };
    let room = ui.available_height();
    let height = (room - below.min(room * 0.6)).max(CARD_HEIGHT * 2.0);
    // Another search is another list, which starts from its top.
    let list = ("objects", editor.library_layer, editor.category.map(Category::label), &editor.search);
    let area = egui::ScrollArea::vertical().id_source(list).max_height(height).auto_shrink([false; 2]);
    let mut shelf = Shelf { started: Instant::now(), chosen: None, page: None };
    area.show(ui, |ui| {
        ui.spacing_mut().item_spacing = vec2(GAP, GAP);
        match (editor.search.trim().is_empty(), editor.library_layer.kind()) {
            (true, None) => shelf.decals(editor, ui),
            (false, None) => shelf.found_decals(editor, ui),
            (false, Some(_)) => shelf.found(editor, ui, first),
            (true, Some(_)) => match editor.category {
                Some(category) => shelf.category(editor, ui, category),
                None => shelf.home(editor, ui),
            },
        }
    });
    let Shelf { chosen, page, .. } = shelf;
    if let Some(page) = page {
        editor.category = page;
    }
    if let Some(index) = chosen {
        // Chosen again, an object is put back.
        match editor.is_placing(index) {
            true => editor.placing = None,
            false => editor.place_entry(index),
        }
    }
    placing_settings(editor, ui, &fields);
}

/// What the lists lead to.
struct Shelf {
    started: Instant,
    chosen: Option<usize>,
    /// The category to go to, or back from all of them.
    page: Option<Option<Category>>,
}

impl Shelf {
    /// What is used the most, by what it is for.
    fn home(&mut self, editor: &CelesteMapEditor, ui: &mut Ui) {
        let layer = editor.library_layer;
        let recent: Vec<&Family> = editor.recent_families(layer).take(RECENT).collect();
        if !recent.is_empty() {
            heading(ui, "Used lately");
            self.families(editor, ui, &recent);
        }
        let mut categories = Category::ALL.map(|category| (category, in_category(editor, layer, category)));
        // Those with nothing common only lead to the rest.
        categories.sort_by_key(|(_, all)| {
            let rank = all.first().and_then(|family| family.rank);
            (rank.is_none(), rank.filter(|_| layer == Layer::Triggers))
        });
        for (category, all) in categories {
            if all.is_empty() {
                continue;
            }
            let (rect, line) = row(ui, false, 28.0);
            paint_text(ui, rect.left_center(), rect.width(), category.label(), TextStyle::Body, TEXT);
            let font = TextStyle::Small.resolve(ui.style());
            let color = if line.hovered() { TEXT } else { TEXT_MUTED };
            let more = say("All {}", &[&all.len()]);
            ui.painter().text(rect.right_center() - vec2(4.0, 0.0), Align2::RIGHT_CENTER, more, font, color);
            if line.clicked() {
                self.page = Some(Some(category));
            }
            let common: Vec<&Family> = all.into_iter().filter(|family| family.rank.is_some()).collect();
            self.families(editor, ui, &common);
        }
    }

    fn category(&mut self, editor: &CelesteMapEditor, ui: &mut Ui, category: Category) {
        ui.horizontal(|ui| {
            if ui.button(t("Back")).clicked() {
                self.page = Some(None);
            }
            title(ui, category.label());
        });
        let all = in_category(editor, editor.library_layer, category);
        let (common, rest): (Vec<&Family>, Vec<&Family>) = all.into_iter().partition(|f| f.rank.is_some());
        let (game, mods): (Vec<&Family>, Vec<&Family>) = rest.into_iter().partition(|f| f.mods.is_empty());
        self.families(editor, ui, &common);
        for (label, families) in [("Less common", game), ("From mods", mods)] {
            if !families.is_empty() {
                heading(ui, label);
                self.families(editor, ui, &families);
            }
        }
    }

    /// Objects and triggers are both looked through, as one may not know which it is.
    fn found(&mut self, editor: &CelesteMapEditor, ui: &mut Ui, take_first: bool) {
        let query = editor.search.trim().to_lowercase();
        // Looking for triggers by that word means all of them.
        let any_trigger = query.len() >= 4 && "triggers".starts_with(&query);
        let found = editor.catalog.search_families(&query);
        let (mut objects, mut triggers): (Vec<&Family>, Vec<&Family>) =
            found.iter().copied().partition(|family| family.layer == Layer::Entities);
        if any_trigger {
            triggers = editor.catalog.families.iter().filter(|family| family.layer == Layer::Triggers).collect();
            sort(&mut triggers);
            objects.retain(|family| language::name(&family.name).to_lowercase().contains(&query) || family.name.to_lowercase().contains(&query));
        }
        let best = found.first().map(|family| family.layer);
        let triggers_first = any_trigger || editor.library_layer == Layer::Triggers || best == Some(Layer::Triggers);
        let mut groups = [("Objects", objects), ("Triggers", triggers)];
        if triggers_first {
            groups.reverse();
        }
        if groups.iter().all(|(_, families)| families.is_empty()) {
            ui.label(t("Nothing by that name"));
            return;
        }
        if take_first {
            self.chosen = groups.iter().find_map(|(_, families)| families.first()).map(|f| editor.variant_of(f));
        }
        for (label, families) in groups.iter().filter(|(_, families)| !families.is_empty()) {
            heading(ui, label);
            self.families(editor, ui, families);
        }
    }

    /// Pictures for what has one, lines that say what they do for triggers.
    fn families(&mut self, editor: &CelesteMapEditor, ui: &mut Ui, families: &[&Family]) {
        if families.first().is_some_and(|family| family.layer == Layer::Triggers) {
            for family in families {
                self.trigger(editor, ui, family);
            }
            return;
        }
        let placing = editor.placing_family();
        let (columns, size) = columns(ui, CARD_HEIGHT);
        for line in families.chunks(columns) {
            ui.horizontal(|ui| {
                for family in line {
                    let (rect, card) = ui.allocate_exact_size(size, Sense::click());
                    if !ui.is_rect_visible(rect) {
                        continue;
                    }
                    let index = editor.variant_of(family);
                    let selected = placing.is_some_and(|placing| std::ptr::eq(placing, *family));
                    highlight(ui, rect, &card, selected);
                    let picture = Rect::from_center_size(rect.center_top() + vec2(0.0, 24.0), Vec2::splat(PICTURE));
                    self.picture(editor, ui, index, picture, selected || card.hovered());
                    let color = if selected || card.hovered() { TEXT } else { TEXT_SECONDARY };
                    let shown = language::name(&family.name);
                    let font = font_for_words(ui, &shown, rect.width() - 2.0, SMALL_TEXT);
                    let name = egui::text::LayoutJob {
                        halign: egui::Align::Center,
                        wrap: egui::epaint::text::TextWrapping {
                            max_width: rect.width() - 2.0,
                            max_rows: 2,
                            ..Default::default()
                        },
                        ..egui::text::LayoutJob::simple(shown, font, color, rect.width() - 2.0)
                    };
                    let name = ui.fonts().layout_job(name);
                    ui.painter().galley(rect.center_top() + vec2(0.0, 45.0), name);
                    if about(card, family).clicked() {
                        self.chosen = Some(index);
                    }
                }
            });
        }
    }

    fn trigger(&mut self, editor: &CelesteMapEditor, ui: &mut Ui, family: &Family) {
        let size = vec2(ui.available_width(), LINE_HEIGHT);
        let (rect, line) = ui.allocate_exact_size(size, Sense::click());
        if !ui.is_rect_visible(rect) {
            return;
        }
        let index = editor.variant_of(family);
        let selected = editor.placing_family().is_some_and(|placing| std::ptr::eq(placing, family));
        highlight(ui, rect, &line, selected);
        let left = rect.left_center() + vec2(8.0, 0.0);
        let width = rect.width() - 16.0;
        let color = if selected || line.hovered() { TEXT } else { TEXT_SECONDARY };
        let help = if family.help.is_empty() { &family.mods } else { &family.help };
        let up = if help.is_empty() { 0.0 } else { 8.0 };
        paint_text(ui, left - vec2(0.0, up), width, &language::name(&family.name), TextStyle::Body, color);
        paint_text(ui, left + vec2(0.0, 9.0), width, t(help), TextStyle::Small, TEXT_MUTED);
        if about(line, family).clicked() {
            self.chosen = Some(index);
        }
    }

    /// By folder, those used in the room being open.
    fn decals(&mut self, editor: &mut CelesteMapEditor, ui: &mut Ui) {
        let layer = editor.library_layer;
        let used: Vec<String> = editor
            .contents_of_room()
            .iter()
            .filter(|kind| kind.layer == layer)
            .map(|kind| folder(&kind.name).to_string())
            .collect();
        let mut folders: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        for index in editor.catalog.search(layer, "") {
            folders.entry(folder(&editor.catalog.entries[index].name)).or_default().push(index);
        }
        // Those of the mod, then chapters by number, then other mods.
        let own = editor.project().map(|project| project.name()).unwrap_or_default();
        let game_first = |name: &&str| {
            let number = name.split('-').next().and_then(|number| number.parse::<u32>().ok());
            (*name != own, *name != "generic", number.unwrap_or(u32::MAX), name.to_lowercase())
        };
        let mut names: Vec<&str> = folders.keys().copied().collect();
        names.sort_by_key(game_first);
        for name in names {
            let open = name == own || used.iter().any(|used| used == name);
            let label = if name.is_empty() { "Others" } else { name };
            section(ui, label, open, |ui| self.pictures(editor, ui, &folders[name]));
        }
    }

    fn found_decals(&mut self, editor: &CelesteMapEditor, ui: &mut Ui) {
        let found = editor.catalog.search(editor.library_layer, &editor.search);
        if found.is_empty() {
            ui.label(t("Nothing by that name"));
        }
        self.pictures(editor, ui, &found);
    }

    fn pictures(&mut self, editor: &CelesteMapEditor, ui: &mut Ui, entries: &[usize]) {
        let (columns, size) = columns(ui, CARD_WIDTH);
        for line in entries.chunks(columns) {
            ui.horizontal(|ui| {
                for &index in line {
                    let (rect, card) = ui.allocate_exact_size(size, Sense::click());
                    if !ui.is_rect_visible(rect) {
                        continue;
                    }
                    let selected = editor.is_placing(index);
                    highlight(ui, rect, &card, selected);
                    self.picture(editor, ui, index, rect.shrink(4.0), selected || card.hovered());
                    if card.on_hover_text(&editor.catalog.entries[index].name).clicked() {
                        self.chosen = Some(index);
                    }
                }
            });
        }
    }

    fn picture(&self, editor: &CelesteMapEditor, ui: &Ui, index: usize, place: Rect, moves: bool) {
        let preview = editor.catalog.known_preview(index).or_else(|| {
            let assets = editor.assets.as_ref()?;
            let in_time = self.started.elapsed() < PREVIEW_BUDGET;
            if !in_time {
                ui.ctx().request_repaint();
            }
            in_time.then(|| editor.catalog.preview(index, assets))
        });
        match preview {
            Some(preview) if preview.0.is_empty() => {
                ui.painter().rect_stroke(place.shrink(6.0), 4.0, Stroke::new(1.0, EDGE));
            }
            Some(preview) => paint_preview(ui, &preview, moves, place),
            None => {}
        }
    }
}

fn in_category(editor: &CelesteMapEditor, layer: Layer, category: Category) -> Vec<&Family> {
    let families = editor.catalog.families.iter();
    let mut found: Vec<&Family> =
        families.filter(|family| family.layer == layer && family.category == Some(category)).collect();
    sort(&mut found);
    found
}

/// What most maps use, then the rest of the game, then mods.
fn sort(families: &mut [&Family]) {
    families.sort_by_key(|family| (family.rank.unwrap_or(usize::MAX), !family.mods.is_empty()));
}

fn folder(decal: &str) -> &str {
    decal.rsplit_once('/').map_or("", |(folder, _)| folder)
}

fn heading(ui: &mut Ui, text: &str) {
    ui.add_space(4.0);
    ui.label(RichText::new(t(text)).color(TEXT_MUTED));
}

/// As many cards as fit, which share the width evenly.
fn columns(ui: &Ui, height: f32) -> (usize, Vec2) {
    let width = ui.available_width();
    let columns = ((width + GAP) / (CARD_WIDTH + GAP)).floor().max(1.0);
    (columns as usize, vec2((width + GAP) / columns - GAP, height))
}

fn highlight(ui: &Ui, rect: Rect, response: &Response, selected: bool) {
    let fill = match (selected, response.hovered() || response.has_focus()) {
        (true, _) => RAISED,
        (false, true) => HOVERED,
        _ => return,
    };
    let edge = if selected { Stroke::new(1.5, TEXT) } else { Stroke::none() };
    ui.painter().rect(rect, 6.0, fill, edge);
}

fn about(response: Response, family: &Family) -> Response {
    if family.help.is_empty() && family.mods.is_empty() {
        return response;
    }
    response.on_hover_ui(|ui| {
        ui.label(RichText::new(language::name(&family.name)).color(TEXT));
        if !family.help.is_empty() {
            ui.label(t(&family.help));
        }
        if !family.mods.is_empty() {
            ui.label(RichText::new(say("From {}", &[&family.mods])).color(TEXT_MUTED));
        }
    })
}

/// Objects kept under the number keys, once there are some.
fn favorites(editor: &mut CelesteMapEditor, ui: &mut Ui) {
    let kept: Vec<(usize, String, Option<usize>)> = (0..SLOTS)
        .filter_map(|slot| {
            let favorite = editor.favorites.get(slot)?;
            let layer = Layer::ALL.into_iter().find(|layer| layer.element() == favorite.layer)?;
            Some((slot, favorite.name.clone(), editor.catalog.named(layer, &favorite.name)))
        })
        .collect();
    if kept.is_empty() {
        return;
    }
    let shelf = Shelf { started: Instant::now(), chosen: None, page: None };
    let (mut used, mut removed) = (None, None);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(GAP, GAP);
        for (slot, name, index) in kept {
            let (rect, button) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::click());
            let fill = if button.hovered() { HOVERED } else { Color32::TRANSPARENT };
            ui.painter().rect(rect, 6.0, fill, Stroke::new(1.0, EDGE));
            if let Some(index) = index {
                shelf.picture(editor, ui, index, rect.shrink(6.0), button.hovered());
            }
            let corner = rect.left_top() + vec2(4.0, 2.0);
            let font = FontId::proportional(SMALL_TEXT);
            ui.painter().text(corner, Align2::LEFT_TOP, slot + 1, font, TEXT_SECONDARY);
            let button = button.on_hover_text(say("{}, key {}. Right click to remove", &[&language::name(&name), &(slot + 1)]));
            if button.secondary_clicked() {
                removed = Some(slot);
            } else if button.clicked() {
                used = Some(slot);
            }
        }
    });
    if let Some(slot) = removed {
        editor.remove_favorite(slot);
    }
    if let Some(slot) = used {
        editor.use_favorite(slot);
    }
}

/// Directions and looks of the object, as buttons, then its settings.
fn placing_settings(editor: &mut CelesteMapEditor, ui: &mut Ui, fields: &[Field]) {
    let Some(placing) = &editor.placing else { return };
    let item = placing.item.clone();
    let name = editor.placing_family().map_or(placing.name.clone(), |family| family.name.clone());
    let free = (0..SLOTS).find(|slot| editor.favorites.get(*slot).is_none());
    ui.separator();
    let (mut put_back, mut keep) = (false, false);
    ui.horizontal(|ui| {
        title(ui, &name);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            put_back = icon_button(ui, icons::CLOSE, "Place nothing", "Esc").clicked();
            if let Some(slot) = free {
                keep = icon_button(ui, icons::KEEP, "Keep under a key", &(slot + 1).to_string()).clicked();
            }
        });
    });
    if put_back {
        editor.placing = None;
        return;
    }
    if let Some(slot) = free.filter(|_| keep) {
        editor.keep_favorite(slot);
    }
    let change = egui::ScrollArea::vertical()
        .id_source("placing")
        .auto_shrink([false; 2])
        .show(ui, |ui| {
            let other = variants(editor, ui);
            (other, form::show(ui, "placing", fields, &item))
        })
        .inner;
    match change {
        (Some(other), _) => editor.place_variant(other),
        (None, Some((key, value))) => {
            if let Some(placing) = &mut editor.placing {
                placing.item[key] = value;
            }
        }
        _ => {}
    }
}

/// Returns the variant asked for.
fn variants(editor: &CelesteMapEditor, ui: &mut Ui) -> Option<usize> {
    let (family, current) = editor.placing_family().zip(editor.placing_entry())?;
    let entries = &editor.catalog.entries;
    let mut other = None;
    for choice in choices(family, entries, current) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
            ui.spacing_mut().button_padding.x = 8.0;
            for option in &choice.options {
                let chosen = *option == choice.chosen;
                if ui.selectable_label(chosen, t(option)).clicked() && !chosen {
                    other = Some(with_option(family, entries, current, choice.chosen, option));
                }
            }
        });
        ui.add_space(2.0);
    }
    other
}

fn height_of_settings(editor: &CelesteMapEditor, ui: &Ui, fields: usize) -> f32 {
    let options = editor.placing_family().zip(editor.placing_entry()).map(|(family, current)| {
        let choices = choices(family, &editor.catalog.entries, current);
        let lines = |choice: &crate::app::families::Choice| {
            // Letters of Asian languages are twice as wide.
            let width = |letter: char| if letter > '\u{2e80}' { 2 } else { 1 };
            let letters: usize = choice.options.iter().map(|option| t(option).chars().map(width).sum::<usize>() + 4).sum();
            (letters as f32 * 6.5 / ui.available_width()).ceil()
        };
        choices.iter().map(|choice| lines(choice) * 30.0 + 4.0).sum::<f32>()
    });
    52.0 + options.unwrap_or_default() + fields as f32 * SETTING_HEIGHT
}

fn placing_fields(editor: &CelesteMapEditor, placing: &Placing) -> Vec<Field> {
    let fields = fields_of(editor, placing.layer, &placing.item).into_iter();
    let family = editor.placing_family();
    let chosen_above = |key: &str| {
        family.is_some_and(|family| tells_variants(family, &editor.catalog.entries, key))
    };
    fields.filter(|field| field.key != "x" && field.key != "y" && !chosen_above(&field.key)).collect()
}
