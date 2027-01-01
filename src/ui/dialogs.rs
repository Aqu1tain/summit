use eframe::egui;

use crate::app::{Action, CelesteMapEditor};
use crate::config::keybindings::{InputBinding, KeyBindings, KEYS, MOUSE_BUTTONS};
use crate::ui::theme::primary_button;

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

pub fn key_bindings(editor: &mut CelesteMapEditor, ctx: &egui::Context) {
    let mut open = true;
    let mut bindings = editor.key_bindings.clone();

    egui::Window::new("Key bindings")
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

    editor.show_key_bindings = open;
    editor.set_key_bindings(bindings);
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
