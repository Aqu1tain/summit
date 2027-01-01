use eframe::egui::{self, Align2, RichText, TextEdit, Vec2};
use serde_json::{json, Value};

use crate::app::workspace::{Dialog, NewProject};
use crate::app::{Action, CelesteMapEditor};
use crate::config::keybindings::{InputBinding, KeyBindings, KEYS, MOUSE_BUTTONS};
use crate::map::backups::{age, now};
use crate::map::document::child_or_insert;
use crate::plugins::Field;
use crate::ui::theme::{primary_button, window_frame, TEXT_MUTED};
use crate::ui::picture::Picture;
use crate::ui::{form, palette};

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
    egui::Window::new(format!("Save changes to {name}?"))
        .frame(window_frame(ctx))
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            if editor.is_game_map() {
                ui.label("Game maps are saved as a copy");
            }
            ui.horizontal(|ui| {
                if ui.add(primary_button("Save")).clicked() && save_map(editor) {
                    editor.resume_pending();
                }
                if ui.button("Discard").clicked() {
                    editor.resume_pending();
                }
                if ui.button("Cancel").clicked() {
                    editor.pending = None;
                }
            });
        });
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
        Dialog::NewProject(form) => new_project(editor, ctx, form),
        Dialog::Palette(state) => palette::show(editor, ctx, state),
        Dialog::Versions => versions(editor, ctx),
        Dialog::MapSettings => map_settings(editor, ctx),
        Dialog::Recover(unsaved) => {
            let name = unsaved.map.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            let mut keep = true;
            window("Unsaved work found", ctx).show(ctx, |ui| {
                ui.label(format!("{name} was not saved last time"));
                ui.horizontal(|ui| {
                    if ui.add(primary_button("Recover")).clicked() {
                        editor.recover(&unsaved);
                        keep = false;
                    }
                    if ui.button("Discard").clicked() {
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
    }
}

fn window<'a>(title: &str, ctx: &egui::Context) -> egui::Window<'a> {
    egui::Window::new(title.to_string())
        .frame(window_frame(ctx))
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
}

fn new_project(editor: &mut CelesteMapEditor, ctx: &egui::Context, mut form: NewProject) {
    let mut open = true;
    let mut done = false;
    window("New project", ctx).open(&mut open).show(ctx, |ui| {
        egui::Grid::new("project").num_columns(2).show(ui, |ui| {
            ui.label("Title");
            ui.add(TextEdit::singleline(&mut form.title).hint_text("Night Climb"));
            ui.end_row();
            ui.label("Author");
            ui.add(TextEdit::singleline(&mut form.author).hint_text("Your name"));
            ui.end_row();
        });
        ui.label(RichText::new("Creates a mod with a first room, ready to play").color(TEXT_MUTED));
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
    let mut open = true;
    let mut chosen = None;
    window("Earlier versions", ctx).open(&mut open).show(ctx, |ui| {
        if versions.is_empty() {
            ui.label("None yet, one is kept every minute of work");
        }
        egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
            for version in &versions {
                if ui.button(age(version.time, now())).clicked() {
                    chosen = Some(version.path.clone());
                }
            }
        });
    });
    if let Some(path) = chosen {
        editor.open_reference(&path);
        return;
    }
    if open {
        editor.dialog = Some(Dialog::Versions);
    }
}

fn save_prefab(editor: &mut CelesteMapEditor, ctx: &egui::Context, mut name: String) {
    let mut open = true;
    let mut done = false;
    window("Save prefab", ctx).open(&mut open).show(ctx, |ui| {
        ui.add(TextEdit::singleline(&mut name).hint_text("Name"));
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
    let mut open = true;
    let mut chosen = None;
    window("Background from", ctx).open(&mut open).show(ctx, |ui| {
        let chapters = editor.assets.iter().flat_map(|assets| &assets.chapters);
        for chapter in chapters {
            ui.horizontal(|ui| {
                ui.add_sized([160.0, 24.0], egui::Label::new(&chapter.name));
                for (side, path) in &chapter.sides {
                    if ui.button(format!("{side:?}")).clicked() {
                        chosen = Some(path.clone());
                    }
                }
            });
        }
        if ui.button("Other map…").clicked() {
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
    let mut open = true;
    let mut change = None;
    let meta = with_meta_defaults(&editor.map_settings());
    window("Map settings", ctx).open(&mut open).show(ctx, |ui| {
        egui::ScrollArea::vertical().max_height(480.0).show(ui, |ui| {
            change = form::show(ui, "meta", &meta_fields(), &meta);
        });
        ui.label(RichText::new("Empty settings keep those of the game").color(TEXT_MUTED));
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
    if open {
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
    for field in meta_fields() {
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

fn meta_fields() -> Vec<Field> {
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
        text("Icon", "Icon", "Image in the Gui atlas, like areas/city"),
        color("TitleBaseColor", "Title color"),
        color("TitleAccentColor", "Title accent"),
        color("TitleTextColor", "Title text"),
        choice("IntroType", "Arrival", &intros),
        choice("mode.Inventory", "Inventory", &inventories),
        text("mode.StartLevel", "First room", ""),
        toggle("mode.HeartIsEnd", "Heart ends the map", ""),
        toggle("Dreaming", "Dreaming", "Dream blocks are on"),
        choice("CoreMode", "Core mode", &["", "None", "Hot", "Cold"]),
        text("audiostate.Music", "Music", "Event, like event:/music/lvl1/main"),
        text("audiostate.Ambience", "Ambience", "Event, like event:/env/amb/01_main"),
        number("DarknessAlpha", "Darkness", "From 0 to 1"),
        number("BloomBase", "Bloom base", ""),
        number("BloomStrength", "Bloom strength", ""),
        text("ColorGrade", "Color grade", ""),
        text("Wipe", "Wipe", "Like Celeste.AngledWipe"),
        text("Jumpthru", "Jump through", ""),
        text("CassetteSong", "Cassette song", ""),
        text("ForegroundTiles", "Front tiles", "XML file in a mod, like Graphics/MyMap/FG.xml"),
        text("BackgroundTiles", "Back tiles", "XML file in a mod, like Graphics/MyMap/BG.xml"),
        text("AnimatedTiles", "Animated tiles", ""),
        text("Sprites", "Sprites", ""),
        text("Portraits", "Portraits", ""),
        toggle("Interlude", "Interlude", "Shown as an interlude in the chapter list"),
    ]
}

fn key_bindings(editor: &mut CelesteMapEditor, ctx: &egui::Context) -> bool {
    let mut open = true;
    let mut bindings = editor.key_bindings.clone();

    egui::Window::new("Key bindings")
        .frame(window_frame(ctx))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            let command = if cfg!(target_os = "macos") { "Cmd" } else { "Ctrl" };
            egui::Grid::new("bindings").num_columns(2).show(ui, |ui| {
                binding_row(ui, "Pan", &mut bindings.pan, true);
                binding_row(ui, "Place tile", &mut bindings.place_block, true);
                binding_row(ui, "Remove tile", &mut bindings.remove_block, true);
                binding_row(ui, "Zoom in", &mut bindings.zoom_in, false);
                binding_row(ui, "Zoom out", &mut bindings.zoom_out, false);
                binding_row(ui, &format!("Save, with {command}"), &mut bindings.save, false);
                binding_row(ui, &format!("Open, with {command}"), &mut bindings.open, false);
            });
            ui.add_space(8.0);
            if ui.button("Reset to defaults").clicked() {
                bindings = KeyBindings::default();
            }
        });

    editor.set_key_bindings(bindings);
    open
}

fn binding_row(ui: &mut egui::Ui, label: &str, binding: &mut InputBinding, mouse_allowed: bool) {
    ui.label(label);
    egui::ComboBox::from_id_source(label)
        .selected_text(binding.to_string())
        .show_ui(ui, |ui| {
            let buttons = MOUSE_BUTTONS.iter().filter(|_| mouse_allowed);
            let options = buttons
                .map(|button| InputBinding::MouseButton(*button))
                .chain(KEYS.map(InputBinding::Key));
            for option in options {
                ui.selectable_value(binding, option, option.to_string());
            }
        });
    ui.end_row();
}
