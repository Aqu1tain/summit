use std::time::Instant;

use eframe::egui::{self, vec2, Rect, RichText, Sense, TextStyle};
use serde_json::{json, Value};

use crate::language::{self, say, t};
use crate::app::workspace::{Dialog, NewProject};
use crate::app::{Action, CelesteMapEditor};
use crate::config::keybindings::{InputBinding, KeyBindings, KEYS, MOUSE_BUTTONS};
use crate::map::backups::{age, now};
use crate::map::document::child_or_insert;
use crate::plugins::Field;
use crate::ui::panels::{LARGE_PICTURE, SHOT_BUDGET};
use crate::ui::picture::Picture;
use crate::ui::theme::{self, primary_button, TEXT, TEXT_MUTED, TEXT_SECONDARY};
use crate::ui::widgets::{dialog, field, keys, paint_text, question, row, section};
use crate::ui::{canvas, faces, form, help, palette, tilesets, transitions};

fn map_picker() -> rfd::FileDialog {
    rfd::FileDialog::new().add_filter("Celeste map", &["bin"])
}

pub fn pick_map(editor: &mut CelesteMapEditor) {
    let mut picker = map_picker();
    if let Some(assets) = &editor.assets {
        picker = picker.set_directory(assets.maps_dir());
    }
    if let Some(path) = picker.pick_file() {
        editor.request(Action::Open(path));
    }
}

/// Maps of the game itself are never overwritten without going through the file picker.
pub fn save_map(editor: &mut CelesteMapEditor) -> bool {
    if editor.is_game_map() {
        return save_map_as(editor);
    }
    editor.save()
}

pub fn save_map_as(editor: &mut CelesteMapEditor) -> bool {
    let Some(map) = &editor.map else { return false };
    let picker = map_picker().set_file_name(format!("{}.bin", map.name()));
    picker.save_file().is_some_and(|path| editor.save_as(&path))
}

pub fn pick_celeste_dir(editor: &mut CelesteMapEditor, ctx: &egui::Context) {
    let picker = rfd::FileDialog::new().set_title("Celeste folder");
    if let Some(path) = picker.pick_folder() {
        editor.load_assets(&path, ctx);
    }
}

pub fn unsaved_changes(editor: &mut CelesteMapEditor, ctx: &egui::Context) {
    if editor.pending.is_none() {
        return;
    }
    let name = editor.map.as_ref().map(|m| m.name()).unwrap_or_default();
    let open = dialog(ctx, &say("Save changes to {}?", &[&name]), 320.0, |ui| {
        if editor.is_game_map() {
            ui.label(t("Game maps are saved as a copy"));
            ui.add_space(8.0);
        }
        ui.horizontal(|ui| {
            if ui.add(primary_button("Save")).clicked() && save_map(editor) {
                editor.resume_pending();
            }
            if ui.button(t("Discard")).clicked() {
                editor.resume_pending();
            }
            if ui.button(t("Cancel")).clicked() {
                editor.pending = None;
            }
        });
    });
    if !open {
        editor.pending = None;
    }
}

pub fn pick_reference(editor: &mut CelesteMapEditor) {
    let mut picker = map_picker().set_title("Reference map");
    if let Some(assets) = &editor.assets {
        picker = picker.set_directory(assets.maps_dir());
    }
    if let Some(path) = picker.pick_file() {
        editor.open_reference(&path);
    }
}

pub fn pick_recording(editor: &mut CelesteMapEditor) {
    let picker = rfd::FileDialog::new().add_filter("Summit test", &["json"]);
    if let Some(path) = picker.pick_file() {
        editor.import_recording(&path);
    }
}

/// Saves the selected rooms, or the whole map, as a picture.
pub fn save_picture(editor: &mut CelesteMapEditor, whole_map: bool) {
    let Some(map) = &editor.map else { return };
    let (rooms, name) = match (whole_map, editor.current_room()) {
        (false, Some(room)) => (editor.selected_rooms(), format!("{} {}", map.name(), room.name)),
        _ => ((0..map.rooms.len()).collect(), map.name()),
    };
    let picker = rfd::FileDialog::new().add_filter("Picture", &["png"]);
    if let Some(path) = picker.set_file_name(format!("{name}.png")).save_file() {
        editor.picture = Some(Picture::new(path, rooms));
    }
}

pub fn export_mod(editor: &mut CelesteMapEditor) {
    let Some(project) = editor.project() else {
        editor.error = Some("This map is not in a mod, start with a new project".to_string());
        return;
    };
    let picker = rfd::FileDialog::new()
        .add_filter("Mod", &["zip"])
        .set_file_name(format!("{}.zip", project.name()));
    if let Some(path) = picker.save_file() {
        editor.export_project(&path);
    }
}

/// Shows the dialog that is open, and closes it when it is done.
pub fn show(editor: &mut CelesteMapEditor, ctx: &egui::Context) {
    let Some(dialog) = editor.dialog.take() else { return };
    match dialog {
        Dialog::KeyBindings => {
            if key_bindings(editor, ctx) {
                editor.dialog = Some(Dialog::KeyBindings);
            }
        }
        Dialog::Shortcuts => help::show(editor, ctx),
        Dialog::NewProject(form) => new_project(editor, ctx, form),
        Dialog::Language => languages(editor, ctx),
        Dialog::Palette(state) => palette::show(editor, ctx, state),
        Dialog::Versions => versions(editor, ctx),
        Dialog::MapSettings => map_settings(editor, ctx),
        Dialog::Chapters(draft) => crate::ui::chapters::show(editor, ctx, draft),
        Dialog::Recover(unsaved) => {
            let name = unsaved.map.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            let mut keep = true;
            question(ctx, "Unsaved work found", 320.0, |ui| {
                ui.label(say("{} was not saved last time", &[&name]));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.add(primary_button("Recover")).clicked() {
                        editor.recover(&unsaved);
                        keep = false;
                    }
                    if ui.button(t("Discard")).clicked() {
                        editor.safety.forget_unsaved();
                        keep = false;
                    }
                });
            });
            if keep {
                editor.dialog = Some(Dialog::Recover(unsaved));
            }
        }
        Dialog::SavePrefab(name) => save_prefab(editor, ctx, name),
        Dialog::PickBackground => pick_background(editor, ctx),
        Dialog::Transition(draft) => transitions::show(editor, ctx, draft.map(|draft| *draft)),
        Dialog::Character(draft) => faces::show(editor, ctx, draft),
        Dialog::Tileset(draft) => tilesets::show(editor, ctx, draft),
    }
}

fn languages(editor: &mut CelesteMapEditor, ctx: &egui::Context) {
    let mut chosen = None;
    let open = dialog(ctx, "Language", 320.0, |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        for language in &language::LANGUAGES {
            let current = language.id == language::current().id;
            let (rect, line) = row(ui, current, 32.0);
            let left = rect.left_center() + egui::vec2(10.0, 0.0);
            let color = if current { TEXT } else { TEXT_SECONDARY };
            paint_text(ui, left, rect.width() * 0.5, language.own_name, TextStyle::Body, color);
            let middle = left + egui::vec2(rect.width() * 0.5, 0.0);
            paint_text(ui, middle, rect.width() * 0.45, language.name, TextStyle::Body, TEXT_MUTED);
            if line.clicked() {
                chosen = Some(language.id);
            }
        }
        ui.add_space(8.0);
        ui.label(RichText::new(t("Translated without a native reader yet. Corrections are welcome")).color(TEXT_MUTED));
    });
    if let Some(id) = chosen {
        editor.language = Some(id.to_string());
        editor.speak(ctx);
        return;
    }
    // Each name is written in its own letters.
    match open {
        true => theme::use_fonts(ctx, &language::LANGUAGES.each_ref().map(|language| language.id)),
        false => editor.use_fonts(ctx),
    }
    if open {
        editor.dialog = Some(Dialog::Language);
    }
}

fn new_project(editor: &mut CelesteMapEditor, ctx: &egui::Context, mut form: NewProject) {
    let mut done = false;
    let open = dialog(ctx, "New project", 360.0, |ui| {
        for (label, hint, text) in
            [("Title", "Night Climb", &mut form.title), ("Author", "Your name", &mut form.author)]
        {
            form::row(ui, label, "", |ui| {
                ui.add(field(text).hint_text(t(hint)));
            });
        }
        let what = match form.with_map {
            true => "Creates a mod with a copy of this map",
            false => "Creates a mod with a first room, ready to play",
        };
        ui.label(RichText::new(t(what)).color(TEXT_MUTED));
        ui.add_space(8.0);
        let ready = !form.title.trim().is_empty() && !form.author.trim().is_empty();
        if ui.add_enabled(ready, primary_button("Create project")).clicked() {
            done = editor.create_project(&form);
        }
    });
    if open && !done {
        editor.dialog = Some(Dialog::NewProject(form));
    }
}

fn versions(editor: &mut CelesteMapEditor, ctx: &egui::Context) {
    let path = match &editor.reference {
        Some(reference) if reference.shown => reference.map.path.clone(),
        _ => editor.map.as_ref().map(|map| map.path.clone()).unwrap_or_default(),
    };
    let versions = editor.safety.versions(&path);
    let started = Instant::now();
    let mut chosen = None;
    let open = dialog(ctx, "Earlier versions", 320.0, |ui| {
        if versions.is_empty() {
            ui.label(t("None yet, one is kept every minute of work"));
        }
        egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for version in &versions {
                let (rect, line) = row(ui, false, 62.0);
                if !ui.is_rect_visible(rect) {
                    continue;
                }
                let in_time = started.elapsed() < SHOT_BUDGET;
                let earlier = editor.earlier(&version.path, in_time);
                if !in_time && !editor.knows_version(&version.path) {
                    ui.ctx().request_repaint();
                }
                let picture = Rect::from_min_size(rect.min + vec2(4.0, 4.0), vec2(96.0, 54.0));
                let left = picture.right_center() + vec2(12.0, 0.0);
                let width = rect.right() - left.x;
                let detail = match earlier.as_ref().map(|earlier| earlier.changed_rooms) {
                    Some(0) => "Same as now".to_string(),
                    Some(1) => language::count("{} room differs|{} rooms differ", 1).to_string(),
                    Some(count) => language::count("{} room differs|{} rooms differ", count),
                    None => String::new(),
                };
                paint_text(ui, left - vec2(0.0, 9.0), width, &age(version.time, now()), TextStyle::Body, TEXT);
                paint_text(ui, left + vec2(0.0, 10.0), width, &detail, TextStyle::Small, TEXT_MUTED);
                let clicked = line.clicked();
                if let Some(shot) = earlier.as_ref().and_then(|earlier| earlier.shot.as_ref()) {
                    canvas::paint_shot(editor, ui.painter(), shot, picture);
                    line.on_hover_ui_at_pointer(|ui| {
                        let (rect, _) = ui.allocate_exact_size(LARGE_PICTURE, Sense::hover());
                        canvas::paint_shot(editor, ui.painter(), shot, rect);
                    });
                }
                if clicked {
                    chosen = Some(version.path.clone());
                }
            }
        });
    });
    if let Some(path) = chosen {
        editor.shots.forget_versions();
        editor.open_reference(&path);
        return;
    }
    match open {
        true => editor.dialog = Some(Dialog::Versions),
        false => editor.shots.forget_versions(),
    }
}

fn save_prefab(editor: &mut CelesteMapEditor, ctx: &egui::Context, mut name: String) {
    let mut done = false;
    let open = dialog(ctx, "Save prefab", 280.0, |ui| {
        ui.add(field(&mut name).hint_text(t("Name")));
        ui.add_space(8.0);
        let ready = !name.trim().is_empty();
        if ui.add_enabled(ready, primary_button("Save prefab")).clicked() {
            editor.save_prefab(name.trim());
            done = true;
        }
    });
    if open && !done {
        editor.dialog = Some(Dialog::SavePrefab(name));
    }
}

fn pick_background(editor: &mut CelesteMapEditor, ctx: &egui::Context) {
    let mut chosen = None;
    let open = dialog(ctx, "Background from", 320.0, |ui| {
        let chapters = editor.assets.iter().flat_map(|assets| &assets.chapters);
        for chapter in chapters {
            form::row(ui, &chapter.name, "", |ui| {
                for (side, path) in &chapter.sides {
                    if ui.button(format!("{side:?}")).clicked() {
                        chosen = Some(path.clone());
                    }
                }
            });
        }
        if ui.button(t("Other map…")).clicked() {
            chosen = map_picker().pick_file();
        }
    });
    if let Some(path) = chosen {
        editor.import_background(&path);
        return;
    }
    if open {
        editor.dialog = Some(Dialog::PickBackground);
    }
}

fn map_settings(editor: &mut CelesteMapEditor, ctx: &egui::Context) {
    let mut change = None;
    let meta = with_meta_defaults(&editor.map_settings());
    let open = dialog(ctx, "Map settings", 440.0, |ui| {
        ui.label(RichText::new(t("Empty settings keep those of the game")).color(TEXT_MUTED));
        form::row(ui, "Transition", "When Madeline dies, and around the map", |ui| {
            if ui.button(transitions::label(&editor.transition())).clicked() {
                editor.dialog = Some(Dialog::Transition(None));
            }
        });
        egui::ScrollArea::vertical().max_height(520.0).show(ui, |ui| {
            for (title, open, fields) in meta_sections() {
                section(ui, title, open, |ui| {
                    change = change.take().or(form::show(ui, "meta", &fields, &meta));
                });
            }
        });
    });
    if let Some((key, value)) = change {
        let reloads_tiles = key.ends_with("Tiles");
        editor.edit("Change map settings", |document| {
            let meta = child_or_insert(document.root_mut(), "meta");
            let (element, key) = match key.split_once('.') {
                Some((name, key)) => (child_or_insert(meta, name), key.to_string()),
                None => (meta, key),
            };
            element[&key] = value;
        });
        if reloads_tiles {
            editor.reload_tilesets();
        }
    }
    if open && editor.dialog.is_none() {
        editor.dialog = Some(Dialog::MapSettings);
    }
}

/// Settings live in the `meta` element and its children, flattened here as `mode.Inventory`.
fn with_meta_defaults(meta: &Value) -> Value {
    let mut shown = meta.clone();
    for name in ["mode", "audiostate"] {
        let Some(child) = crate::map::document::child(meta, name) else { continue };
        for (key, value) in child.as_object().into_iter().flatten() {
            shown[format!("{name}.{key}")] = value.clone();
        }
    }
    for field in meta_sections().into_iter().flat_map(|(_, _, fields)| fields) {
        if shown[&field.key].is_null() {
            shown[&field.key] = match field.kind.as_str() {
                "boolean" => false.into(),
                "number" => 0.into(),
                _ => "".into(),
            };
        }
    }
    shown
}

/// Title, whether it starts unfolded, and settings.
fn meta_sections() -> Vec<(&'static str, bool, Vec<Field>)> {
    let text = |key: &str, label: &str, help: &str| form::field(key, label, "string", help, &[]);
    let toggle = |key: &str, label: &str, help: &str| form::field(key, label, "boolean", help, &[]);
    let number = |key: &str, label: &str, help: &str| form::field(key, label, "number", help, &[]);
    let color = |key: &str, label: &str| form::field(key, label, "color", "", &[]);
    let choice = |key: &str, label: &str, values: &[&str]| {
        let options: Vec<(&str, Value)> = values.iter().map(|value| (*value, json!(value))).collect();
        form::field(key, label, "", "", &options)
    };
    let intros = [
        "", "None", "WalkInRight", "WalkInLeft", "Jump", "WakeUp", "Fall", "TempleMirrorVoid",
        "ThinkForABit", "Respawn", "Transition",
    ];
    let inventories =
        ["", "Prologue", "Default", "OldSite", "CH6End", "TheSummit", "Core", "Farewell"];
    vec![
        ("Start", true, vec![
            choice("IntroType", "Arrival", &intros),
            choice("mode.Inventory", "Inventory", &inventories),
            text("mode.StartLevel", "First room", ""),
            toggle("Dreaming", "Dreaming", "Dream blocks are on"),
            choice("CoreMode", "Core mode", &["", "None", "Hot", "Cold"]),
            toggle("mode.HeartIsEnd", "Heart ends map", "Taking the heart finishes the chapter"),
        ]),
        ("Chapter card", true, vec![
            text("Icon", "Icon", "Image in the Gui atlas, like areas/city"),
            color("TitleBaseColor", "Title color"),
            color("TitleAccentColor", "Title accent"),
            color("TitleTextColor", "Title text"),
            toggle("Interlude", "Interlude", "Shown as an interlude in the chapter list"),
        ]),
        ("Light and color", false, vec![
            number("DarknessAlpha", "Darkness", "From 0 to 1"),
            number("BloomBase", "Bloom base", ""),
            number("BloomStrength", "Bloom strength", ""),
            text("ColorGrade", "Color grade", ""),
        ]),
        ("Sound", false, vec![
            text("audiostate.Music", "Music", "Event, like event:/music/lvl1/main"),
            text("audiostate.Ambience", "Ambience", "Event, like event:/env/amb/01_main"),
            text("CassetteSong", "Cassette song", ""),
        ]),
        ("Files of the mod", false, vec![
            text("ForegroundTiles", "Front tiles", "XML file in a mod, like Graphics/MyMap/FG.xml"),
            text("BackgroundTiles", "Back tiles", "XML file in a mod, like Graphics/MyMap/BG.xml"),
            text("AnimatedTiles", "Animated tiles", ""),
            text("Sprites", "Sprites", ""),
            text("Portraits", "Portraits", ""),
            text("Jumpthru", "Jump through", ""),
        ]),
    ]
}

fn key_bindings(editor: &mut CelesteMapEditor, ctx: &egui::Context) -> bool {
    let mut bindings = editor.key_bindings.clone();
    let open = dialog(ctx, "Key bindings", 280.0, |ui| {
        binding_row(ui, "Pan", &mut bindings.pan, true);
        binding_row(ui, "Place tile", &mut bindings.place_block, true);
        binding_row(ui, "Remove tile", &mut bindings.remove_block, true);
        binding_row(ui, "Zoom in", &mut bindings.zoom_in, false);
        binding_row(ui, "Zoom out", &mut bindings.zoom_out, false);
        binding_row(ui, &keys("Save, with Cmd"), &mut bindings.save, false);
        binding_row(ui, &keys("Open, with Cmd"), &mut bindings.open, false);
        ui.add_space(8.0);
        ui.label(RichText::new(t("These win over the keys of the tools")).color(TEXT_MUTED));
        if ui.button(t("Reset to defaults")).clicked() {
            bindings = KeyBindings::default();
        }
    });
    editor.set_key_bindings(bindings);
    open
}

fn binding_row(ui: &mut egui::Ui, label: &str, binding: &mut InputBinding, mouse_allowed: bool) {
    form::row(ui, label, "", |ui| {
        let list = egui::ComboBox::from_id_source(label).selected_text(t(&binding.to_string())).width(144.0);
        list.show_ui(ui, |ui| {
            let buttons = MOUSE_BUTTONS.iter().filter(|_| mouse_allowed);
            let options = buttons
                .map(|button| InputBinding::MouseButton(*button))
                .chain(KEYS.map(InputBinding::Key));
            for option in options {
                ui.selectable_value(binding, option, t(&option.to_string()));
            }
        });
    });
}
