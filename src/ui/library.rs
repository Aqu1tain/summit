use std::time::{Duration, Instant};

use eframe::egui::{
    self, vec2, Align2, Rect, Response, RichText, Sense, TextEdit, TextStyle, Ui,
    Vec2,
};
use serde_json::{json, Value};

use crate::app::categories::Category;
use crate::app::favorites::SLOTS;
use crate::app::groups;
use crate::app::{CelesteMapEditor, Placing};
use crate::data::tile_xml::Tileset;
use crate::map::arrange::Arrangement;
use crate::map::items::{Layer, TileLayer};
use crate::map::room::TILE_PX;
use crate::plugins::Field;
use crate::app::workspace::Dialog;
use crate::ui::{decor, form, icons, texts};
use crate::ui::paint::{paint_fitted, paint_preview};
use crate::ui::theme::{HOVERED, RAISED, TEXT, TEXT_MUTED, TEXT_SECONDARY};
use crate::ui::tools::{self, Tool};
use crate::ui::widgets::{icon_button, paint_text, row, search, section};

const ROW_HEIGHT: f32 = 40.0;
const CONTENTS_ROW: f32 = 32.0;
const SETTING_HEIGHT: f32 = 36.0;
const MANY_TILESETS: usize = 30;
const THUMBNAIL: f32 = 32.0;
const PREVIEW_BUDGET: Duration = Duration::from_millis(4);

/// What goes with the current tool: tiles to draw, objects to place or settings to change.
pub fn properties(editor: &mut CelesteMapEditor, ui: &mut Ui) {
    match editor.tool {
        Tool::Place => objects(editor, ui),
        Tool::Rooms => room_settings(editor, ui),
        Tool::Select => selection(editor, ui),
        Tool::Area => area_panel(editor, ui),
        Tool::Decor => decor::panel(editor, ui),
        _ => tilesets(editor, ui),
    }
}

/// What the room is made of, with the groups and prefabs at hand.
pub fn objects_of_room(editor: &mut CelesteMapEditor, ui: &mut Ui) {
    egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
        group_list(editor, ui);
        prefab_list(editor, ui);
        room_contents(editor, ui);
    });
}

pub fn title(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).color(TEXT));
}

fn tilesets(editor: &mut CelesteMapEditor, ui: &mut Ui) {
    ui.horizontal(|ui| {
        ui.selectable_value(&mut editor.tile_layer, TileLayer::Foreground, "Foreground");
        ui.selectable_value(&mut editor.tile_layer, TileLayer::Background, "Background");
    });
    if matches!(editor.tool, Tool::Brush | Tool::Line) {
        ui.add(egui::Slider::new(&mut editor.brush_size, 1..=9).text("Brush size"));
    }
    ui.add_space(8.0);

    let current = editor.tile();
    let wanted_id = ui.id().with("tileset search");
    let mut wanted = ui.data().get_temp::<String>(wanted_id).unwrap_or_default();
    let Some(assets) = &editor.assets else {
        ui.label("Tiles need the Celeste folder");
        return;
    };
    let tilesets = match editor.tile_layer {
        TileLayer::Foreground => &assets.fg_tilesets,
        TileLayer::Background => &assets.bg_tilesets,
    };
    let mut sorted: Vec<&Tileset> = tilesets.values().filter(|t| t.id != 'z').collect();
    sorted.sort_by_key(|tileset| tileset.name());
    if sorted.len() > MANY_TILESETS {
        search(ui, &mut wanted, "Search tiles");
        ui.data().insert_temp(wanted_id, wanted.clone());
        sorted.retain(|tileset| tileset.name().to_lowercase().contains(&wanted.to_lowercase()));
    }

    let mut chosen = None;
    egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for tileset in sorted {
            let (row, thumbnail) = list_row(ui, tileset.id == current, &tileset.name(), "");
            if let Some(sprite) = assets.atlas.sprite(&tileset.sprite_path) {
                let corner = Rect::from_min_size(Default::default(), Vec2::splat(TILE_PX * 4.0));
                let region = corner.intersect(Rect::from_min_size(Default::default(), sprite.size));
                paint_fitted(ui.painter(), &[sprite.region_image(region, region)], thumbnail);
            }
            if row.clicked() {
                chosen = Some(tileset.id);
            }
        }
    });
    if let Some(tile) = chosen {
        editor.set_tile(tile);
    }
}

/// A list entry with room for a picture. Returns where to draw it.
fn list_row(ui: &mut Ui, selected: bool, name: &str, detail: &str) -> (Response, Rect) {
    let size = vec2(ui.available_width(), ROW_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let fill = match (selected, response.hovered() || response.has_focus()) {
        (true, _) => Some(RAISED),
        (false, true) => Some(HOVERED),
        _ => None,
    };
    if let Some(fill) = fill {
        ui.painter().rect_filled(rect, 6.0, fill);
    }
    let thumbnail = Rect::from_center_size(
        rect.left_center() + vec2(THUMBNAIL * 0.5 + 4.0, 0.0),
        Vec2::splat(THUMBNAIL),
    );
    let text_left = thumbnail.right() + 12.0;
    let painter = ui.painter().with_clip_rect(rect.shrink2(vec2(4.0, 0.0)));
    let body = TextStyle::Body.resolve(ui.style());
    let color = if selected { TEXT } else { TEXT_SECONDARY };
    let middle = rect.center().y;
    if detail.is_empty() {
        painter.text(egui::pos2(text_left, middle), Align2::LEFT_CENTER, name, body, color);
    } else {
        let small = TextStyle::Small.resolve(ui.style());
        painter.text(egui::pos2(text_left, middle - 8.0), Align2::LEFT_CENTER, name, body, color);
        let below = egui::pos2(text_left, middle + 9.0);
        painter.text(below, Align2::LEFT_CENTER, detail, small, TEXT_MUTED);
    }
    (response, thumbnail)
}

fn objects(editor: &mut CelesteMapEditor, ui: &mut Ui) {
    let decals = editor.library_layer.kind().is_none();
    ui.horizontal(|ui| {
        if ui.selectable_label(!decals, "Objects").clicked() {
            editor.library_layer = Layer::Entities;
        }
        if ui.selectable_label(decals, "Decals").clicked() && !decals {
            editor.library_layer = Layer::FgDecals;
        }
    });
    if editor.library_layer.kind().is_none() {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut editor.library_layer, Layer::FgDecals, "In front");
            ui.selectable_value(&mut editor.library_layer, Layer::BgDecals, "Behind");
        });
    }
    let search = search(ui, &mut editor.search, "Search, like spike ball or wind");
    if std::mem::take(&mut editor.search_focus) {
        search.request_focus();
    }
    favorites(editor, ui);
    if editor.library_layer.kind().is_some() {
        categories(editor, ui);
    }
    ui.add_space(4.0);

    let found = placeable(editor);
    if search.lost_focus() && ui.input().key_pressed(egui::Key::Enter) {
        if let Some(&first) = found.first() {
            editor.place_entry(first);
        }
    }
    let settings = editor.placing.as_ref().map_or(Vec::new(), |placing| placing_fields(editor, placing));
    let settings_height = match editor.placing {
        Some(_) => 52.0 + settings.len() as f32 * SETTING_HEIGHT,
        None => 0.0,
    };
    let room = ui.available_height();
    let list_height = (room - settings_height.min(room / 2.0)).max(ROW_HEIGHT * 3.0);
    if found.is_empty() {
        ui.label("Nothing by that name");
        return;
    }
    if let Some(index) = results(editor, ui, &found, list_height) {
        // Chosen again, an object is put back.
        match editor.is_placing(index) {
            true => editor.placing = None,
            false => editor.place_entry(index),
        }
    }
    placing_settings(editor, ui, &settings);
}

/// Searching looks everywhere, as one may not know what an object is for.
fn placeable(editor: &CelesteMapEditor) -> Vec<usize> {
    if editor.library_layer.kind().is_none() {
        return editor.catalog.search(editor.library_layer, &editor.search);
    }
    let mut found = editor.catalog.search_all(&[Layer::Entities, Layer::Triggers], &editor.search);
    if let Some(category) = editor.category.filter(|_| editor.search.is_empty()) {
        found.retain(|&index| editor.catalog.entries[index].category == Some(category));
    }
    found
}

fn categories(editor: &mut CelesteMapEditor, ui: &mut Ui) {
    let current = editor.category.filter(|_| editor.search.is_empty());
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
        ui.spacing_mut().button_padding.x = 8.0;
        let all = std::iter::once(None).chain(Category::ALL.into_iter().map(Some));
        for category in all {
            let label = category.map_or("All", Category::label);
            if ui.selectable_label(current == category, label).clicked() {
                editor.category = category;
                editor.search.clear();
            }
        }
    });
}

fn results(editor: &CelesteMapEditor, ui: &mut Ui, found: &[usize], height: f32) -> Option<usize> {
    let started = Instant::now();
    let mut chosen = None;
    // Another search is another list, which starts from its top.
    let list = ("results", editor.library_layer, editor.category.map(Category::label), &editor.search);
    let area = egui::ScrollArea::vertical().id_source(list).max_height(height).auto_shrink([false; 2]);
    area.show_rows(
        ui,
        ROW_HEIGHT - ui.spacing().item_spacing.y,
        found.len(),
        |ui, rows| {
            ui.spacing_mut().item_spacing.y = 0.0;
            // The rows are those of the last frame, when the list could be longer.
            for &index in found.iter().skip(rows.start).take(rows.len()) {
                let entry = &editor.catalog.entries[index];
                let selected = editor.is_placing(index);
                let kind = (entry.layer == Layer::Triggers).then_some("Trigger");
                let detail = kind.into_iter().chain(entry.mods.iter().map(String::as_str));
                let detail = detail.collect::<Vec<_>>().join(", ");
                let (row, thumbnail) = list_row(ui, selected, &entry.name, &detail);
                let known = editor.catalog.known_preview(index);
                let preview = known.or_else(|| {
                    let assets = editor.assets.as_ref()?;
                    let in_time = started.elapsed() < PREVIEW_BUDGET;
                    if !in_time {
                        ui.ctx().request_repaint();
                    }
                    in_time.then(|| editor.catalog.preview(index, assets))
                });
                if let Some(preview) = preview {
                    paint_preview(ui, &preview, selected || row.hovered(), thumbnail);
                }
                let row = match entry.description.is_empty() {
                    true => row,
                    false => row.on_hover_text(&entry.description),
                };
                if row.clicked() {
                    chosen = Some(index);
                }
            }
        },
    );
    chosen
}

fn favorites(editor: &mut CelesteMapEditor, ui: &mut Ui) {
    let mut keep = None;
    let mut use_slot = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.spacing_mut().button_padding.x = 4.0;
        let size = (ui.available_width() + 4.0) / SLOTS as f32 - 4.0;
        for slot in 0..SLOTS {
            let favorite = editor.favorites.get(slot);
            let number = RichText::new((slot + 1).to_string());
            let number = number.color(if favorite.is_some() { TEXT } else { TEXT_MUTED });
            let help = match favorite {
                Some(favorite) => format!("{}. Right click to replace", favorite.name),
                None => "Click to keep the object being placed".to_string(),
            };
            let button = ui.add_sized([size, 24.0], egui::Button::new(number)).on_hover_text(help);
            if button.secondary_clicked() || (button.clicked() && favorite.is_none()) {
                keep = Some(slot);
            } else if button.clicked() {
                use_slot = Some(slot);
            }
        }
    });
    if let Some(slot) = keep.filter(|_| editor.placing.is_some()) {
        editor.keep_favorite(slot);
    }
    if let Some(slot) = use_slot {
        editor.use_favorite(slot);
    }
}

/// Settings of the next objects, so that they come out right the first time.
fn placing_settings(editor: &mut CelesteMapEditor, ui: &mut Ui, fields: &[Field]) {
    let Some(placing) = &editor.placing else { return };
    let item = placing.item.clone();
    ui.separator();
    let mut put_back = false;
    ui.horizontal(|ui| {
        title(ui, &placing.name);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            put_back = icon_button(ui, icons::CLOSE, "Place nothing", "Esc").clicked();
        });
    });
    if put_back {
        editor.placing = None;
        return;
    }
    let change = egui::ScrollArea::vertical()
        .id_source("placing")
        .auto_shrink([false; 2])
        .show(ui, |ui| form::show(ui, "placing", fields, &item))
        .inner;
    if let (Some((key, value)), Some(placing)) = (change, &mut editor.placing) {
        placing.item[key] = value;
    }
}

fn placing_fields(editor: &CelesteMapEditor, placing: &Placing) -> Vec<Field> {
    let fields = fields_of(editor, placing.layer, &placing.item).into_iter();
    fields.filter(|field| field.key != "x" && field.key != "y").collect()
}

pub fn fields_of(editor: &CelesteMapEditor, layer: Layer, item: &Value) -> Vec<Field> {
    let plugins = editor.assets.as_ref().and_then(|assets| assets.plugins.as_ref());
    match (plugins, layer.kind()) {
        (Some(plugins), Some(kind)) => plugins.fields(kind, item),
        (_, None) => vec![
            form::field("x", "X", "number", "", &[]),
            form::field("y", "Y", "number", "", &[]),
            form::field("texture", "Texture", "string", "", &[]),
            form::field("scaleX", "Scale X", "number", "Negative values mirror the decal", &[]),
            form::field("scaleY", "Scale Y", "number", "Negative values mirror the decal", &[]),
            form::field("rotation", "Rotation", "number", "In degrees", &[]),
            form::field("color", "Color", "color", "", &[]),
        ],
        (None, Some(_)) => Vec::new(),
    }
}

fn selection(editor: &mut CelesteMapEditor, ui: &mut Ui) {
    let selected = editor.selected_items();
    let Some(&(first_id, first)) = selected.first() else {
        room_settings(editor, ui);
        return;
    };
    let alike = selected.iter().all(|(id, item)| {
        id.layer == first_id.layer && item["__name"] == first["__name"]
    });
    let same_texture = selected.iter().all(|(_, item)| item["texture"] == first["texture"]);
    let count = selected.len();
    let (layer, mut item) = (first_id.layer, first.clone());
    let name = editor.catalog.name_of(layer, &item);

    let grouped = selected.iter().any(|(_, item)| groups::of(item) != 0);
    let has_decals = selected.iter().any(|(id, _)| id.layer.kind().is_none());
    let prefab = editor.selected_prefab();
    let noun = if !alike {
        Some("objects")
    } else if layer.kind().is_none() && !same_texture {
        Some("decals")
    } else {
        None
    };
    title(ui, &noun.map_or(name, |noun| format!("{count} {noun}")));
    if alike && count > 1 {
        ui.label(format!("{count} selected, changes apply to all"));
    } else if alike {
        let key = if layer.kind().is_some() { "__name" } else { "texture" };
        let id = first[key].as_str().unwrap_or_default();
        ui.label(RichText::new(id).color(TEXT_MUTED).small());
    }
    let mut run: Option<fn(&mut CelesteMapEditor)> = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let mut add = |icon, label, keys, action| {
            if icon_button(ui, icon, label, keys).clicked() {
                run = Some(action);
            }
        };
        add(icons::DUPLICATE, "Duplicate", "Cmd D", tools::duplicate);
        add(icons::ROTATE, "Rotate", "R", |e| tools::transform(e, "rotate", 1.0));
        add(icons::FLIP_ACROSS, "Flip across", "Shift H", |e| tools::transform(e, "flip", 0.0));
        add(icons::FLIP_DOWN, "Flip down", "Shift V", |e| tools::transform(e, "flip", 1.0));
        add(icons::ALIKE, "Select all alike", "", |e| {
            e.select_similar();
        });
        add(icons::GROUP, "Group", "Cmd G", CelesteMapEditor::group_selection);
        if grouped {
            add(icons::UNGROUP, "Ungroup", "Shift Cmd G", CelesteMapEditor::ungroup_selection);
        }
        if has_decals {
            add(icons::OTHER_SIDE, "In front or behind", "F", CelesteMapEditor::swap_decals);
        }
        add(icons::KEEP, "Save as prefab", "", |e| {
            e.dialog = Some(Dialog::SavePrefab(String::new()));
        });
        add(icons::DELETE, "Delete", "Delete", tools::delete_selection);
    });
    let update = "Changes the other copies of the prefab like this one";
    if prefab.is_some() && ui.button("Update copies").on_hover_text(update).clicked() {
        run = Some(CelesteMapEditor::update_prefab);
    }
    if count > 1 {
        arrange_buttons(editor, ui);
    }
    ui.add_space(4.0);

    if alike {
        if layer.kind().is_none() {
            for (key, default) in [("rotation", json!(0)), ("color", json!("ffffff"))] {
                if item[key].is_null() {
                    item[key] = default;
                }
            }
        }
        let completed = editor.catalog.completed(layer, &item);
        let mut fields = fields_of(editor, layer, &completed);
        if count > 1 {
            fields.retain(|field| field.key != "x" && field.key != "y");
        }
        if layer.kind().is_none() && !same_texture {
            fields.retain(|field| field.key != "texture");
        }
        let (set, unset): (Vec<Field>, Vec<Field>) =
            fields.into_iter().partition(|field| !item[&field.key].is_null());
        let change = egui::ScrollArea::vertical()
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                // What an object says matters more than its other settings.
                if count == 1 && !editor.read_only() {
                    texts::show(editor, ui, &completed);
                }
                let mut change = form::show(ui, "selection", &set, &item);
                if !unset.is_empty() {
                    section(ui, "Not set yet", true, |ui| {
                        change = change.take().or(form::show(ui, "unset", &unset, &completed));
                    });
                }
                change
            })
            .inner;
        if let Some((key, value)) = change {
            editor.set_attribute(&key, value);
        }
    }
    if let Some(run) = run {
        run(editor);
    }
}

fn area_panel(editor: &mut CelesteMapEditor, ui: &mut Ui) {
    let Some(area) = editor.area else {
        title(ui, "Area");
        ui.add_space(4.0);
        ui.label("Drag over a part of the room to take its tiles and objects together");
        ui.add_space(4.0);
        ui.label("Hide a layer in the View menu to leave it out");
        return;
    };
    title(ui, &format!("Area of {} × {}", area.cells.width, area.cells.height));
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        if icon_button(ui, icons::DUPLICATE, "Duplicate", "Cmd D").clicked() {
            editor.duplicate_area();
        }
        if icon_button(ui, icons::COPY, "Copy", "Cmd C").clicked() {
            tools::copy(editor, ui.ctx());
        }
        if icon_button(ui, icons::ERASE, "Empty", "Delete").clicked() {
            editor.clear_area();
        }
    });
    ui.add_space(8.0);
    ui.label("Drag inside to move it, hold Alt to leave a copy behind");
}

/// Buttons that line up what is selected, drawn as what they do.
fn arrange_buttons(editor: &mut CelesteMapEditor, ui: &mut Ui) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for (arrangement, icon) in Arrangement::ALL.into_iter().zip(icons::ARRANGE) {
            if icon_button(ui, icon, arrangement.label(), "").clicked() {
                editor.arrange(arrangement);
            }
        }
    });
}

fn prefab_list(editor: &mut CelesteMapEditor, ui: &mut Ui) {
    if editor.prefabs.is_empty() {
        return;
    }
    section(ui, "Prefabs", true, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let names: Vec<String> = editor.prefabs.keys().cloned().collect();
        for name in names {
            let (rect, line) = row(ui, false, CONTENTS_ROW);
            paint_text(ui, rect.left_center() + vec2(8.0, 0.0), rect.width(), &name, TextStyle::Body, TEXT_SECONDARY);
            if line.on_hover_text("Adds a copy in the middle of the view").clicked() {
                editor.place_prefab(&name);
            }
        }
    });
}

/// Every kind of object in the room. A click selects all of a kind.
fn room_contents(editor: &mut CelesteMapEditor, ui: &mut Ui) {
    let kinds = editor.contents_of_room();
    let started = Instant::now();
    for layer in Layer::ALL {
        let shown: Vec<_> = kinds.iter().filter(|kind| kind.layer == layer).collect();
        if shown.is_empty() {
            continue;
        }
        section(ui, layer.label(), true, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for kind in shown {
                let (rect, line) = row(ui, false, CONTENTS_ROW);
                if !ui.is_rect_visible(rect) {
                    continue;
                }
                let picture = Rect::from_center_size(rect.left_center() + vec2(18.0, 0.0), Vec2::splat(24.0));
                match editor.picture_of(kind, started.elapsed() < PREVIEW_BUDGET) {
                    Some(preview) => paint_preview(ui, preview, line.hovered(), picture),
                    None => ui.ctx().request_repaint(),
                }
                let count = ui.painter().text(
                    rect.right_center() - vec2(8.0, 0.0),
                    Align2::RIGHT_CENTER,
                    kind.parts.len(),
                    TextStyle::Monospace.resolve(ui.style()),
                    TEXT_MUTED,
                );
                let left = rect.left_center() + vec2(40.0, 0.0);
                paint_text(ui, left, count.left() - left.x - 8.0, &kind.name, TextStyle::Body, TEXT_SECONDARY);
                if line.clicked() {
                    editor.selection.set(editor.current_room, kind.parts.clone());
                }
            }
        });
    }
}

/// Groups of the map: an eye to hide them, a name to change, and a click to select.
fn group_list(editor: &mut CelesteMapEditor, ui: &mut Ui) {
    let groups = editor.groups_of_map();
    if groups.is_empty() {
        return;
    }
    section(ui, "Groups", true, |ui| {
        for (group, count) in groups {
            let active = editor.groups.active == Some(group);
            let shown = !editor.groups.hidden.contains(&group);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let (rect, eye) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::click());
                let color = if eye.hovered() || !shown { TEXT } else { TEXT_MUTED };
                let icon = if shown { icons::SHOWN } else { icons::HIDDEN };
                icons::paint_scaled(ui.painter(), icon, rect.center(), color, 1.5);
                if eye.on_hover_text(if shown { "Hide" } else { "Show" }).clicked() {
                    editor.show_group(group, !shown);
                }
                group_name(editor, ui, group);
                if ui.button(count.to_string()).on_hover_text("Selects the group").clicked() {
                    editor.select_group(group);
                }
                let pin = ui.selectable_label(active, "Add here");
                if pin.on_hover_text("New objects go in this group").clicked() {
                    editor.groups.active = if active { None } else { Some(group) };
                }
            });
        }
    });
}

fn group_name(editor: &mut CelesteMapEditor, ui: &mut Ui, group: i64) {
    let id = ui.id().with(("group", group));
    let known = editor.group_name(group);
    let mut name = ui.data().get_temp::<String>(id).unwrap_or_else(|| known.clone());
    let field = ui.add(TextEdit::singleline(&mut name).desired_width(112.0));
    if field.changed() {
        ui.data().insert_temp(id, name.clone());
    }
    if field.lost_focus() {
        ui.data().remove::<String>(id);
        if name != known {
            editor.name_group(group, &name);
        }
    }
}

fn room_settings(editor: &mut CelesteMapEditor, ui: &mut Ui) {
    let Some(room) = editor.current_room() else {
        ui.label("Drag on the canvas to draw a room");
        return;
    };
    let count = editor.selected_rooms().len();
    title(ui, &if count > 1 { format!("{count} rooms") } else { format!("Room {}", room.name) });
    let level = room.level.clone();
    if editor.tool == Tool::Rooms {
        room_actions(editor, ui);
    }
    if count > 1 {
        ui.label("Changes apply to every selected room");
    }

    let item = with_room_defaults(&level);
    let mut change = None;
    egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
        for (title, open, mut fields) in room_sections() {
            if count > 1 {
                let own = ["name", "x", "y", "width", "height"];
                fields.retain(|field| !own.contains(&field.key.as_str()));
            }
            section(ui, title, open, |ui| {
                change = change.take().or(form::show(ui, "room", &fields, &item));
            });
        }
    });
    if let Some((key, value)) = change {
        let value = match key.as_str() {
            "name" => format!("lvl_{}", value.as_str().unwrap_or_default()).into(),
            _ => value,
        };
        editor.set_room_attribute(&key, value);
    }
}

fn room_actions(editor: &mut CelesteMapEditor, ui: &mut Ui) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        if icon_button(ui, icons::DUPLICATE, "Duplicate", "Cmd D").clicked() {
            editor.duplicate_rooms();
        }
        if icon_button(ui, icons::COPY, "Copy", "Cmd C").clicked() {
            tools::copy(editor, ui.ctx());
        }
        if icon_button(ui, icons::DELETE, "Delete", "Delete").clicked() {
            editor.delete_rooms();
        }
    });
}

fn with_room_defaults(level: &Value) -> Value {
    let mut item = level.clone();
    let name = item["name"].as_str().unwrap_or_default().trim_start_matches("lvl_").to_string();
    item["name"] = name.into();
    for field in room_sections().into_iter().flat_map(|(_, _, fields)| fields) {
        if !item[&field.key].is_null() {
            continue;
        }
        item[&field.key] = match field.kind.as_str() {
            "boolean" => field.key.starts_with("musicLayer").into(),
            "string" => "".into(),
            _ => 0.into(),
        };
    }
    item
}

/// Title, whether it starts unfolded, and settings.
fn room_sections() -> Vec<(&'static str, bool, Vec<Field>)> {
    let winds = [
        "None", "Left", "Right", "LeftStrong", "RightStrong", "LeftOnOff", "RightOnOff",
        "LeftOnOffFast", "RightOnOffFast", "Alternating", "LeftGemsOnly", "RightCrazy", "Down",
        "Up", "Space",
    ]
    .map(|wind| (wind, json!(wind)));
    let color = |i: i32| json!(i);
    let colors = [
        ("White", color(0)),
        ("Orange", color(1)),
        ("Green", color(2)),
        ("Cyan", color(3)),
        ("Purple", color(4)),
        ("Yellow", color(5)),
        ("Red", color(6)),
    ];
    let toggle = |key: &str, label: &str, help: &str| form::field(key, label, "boolean", help, &[]);
    let text = |key: &str, label: &str, help: &str| form::field(key, label, "string", help, &[]);
    let number = |key: &str, label: &str| form::field(key, label, "integer", "", &[]);
    vec![
        ("Room", true, vec![
            text("name", "Name", ""),
            number("x", "X"),
            number("y", "Y"),
            number("width", "Width"),
            number("height", "Height"),
            form::field("c", "Map color", "", "Color in the debug map", &colors),
        ]),
        ("Rules", true, vec![
            form::field("windPattern", "Wind", "", "Blows through the whole room", &winds),
            toggle("dark", "Dark", "Only lights show what is around"),
            toggle("space", "Space", "Low gravity, and the room wraps around"),
            toggle("underwater", "Underwater", "The whole room is filled with water"),
            toggle("disableDownTransition", "Closed below", "Falling out is deadly"),
            form::field("cameraOffsetX", "Camera X", "number", "Shifts what the camera looks at", &[]),
            form::field("cameraOffsetY", "Camera Y", "number", "Shifts what the camera looks at", &[]),
        ]),
        ("Sound", false, vec![
            text("music", "Music", "Event played in the room, like event:/music/lvl1/main"),
            text("alt_music", "Other music", ""),
            text("ambience", "Ambience", ""),
            text("musicProgress", "Progress", ""),
            text("ambienceProgress", "Ambience progress", ""),
            toggle("musicLayer1", "Music layer 1", ""),
            toggle("musicLayer2", "Music layer 2", ""),
            toggle("musicLayer3", "Music layer 3", ""),
            toggle("musicLayer4", "Music layer 4", ""),
            toggle("delayAltMusicFade", "Delay music fade", ""),
            toggle("whisper", "Whisper", ""),
        ]),
    ]
}
