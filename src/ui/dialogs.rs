use eframe::egui;

use crate::app::{Action, CelesteMapEditor};
use crate::config::keybindings::{BindingType, InputBinding, InputMode, KeyBindings};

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

pub fn save_map_as(editor: &mut CelesteMapEditor) {
    let Some(map) = &editor.map else { return };
    let picker = map_picker().set_file_name(format!("{}.bin", map.name()));
    if let Some(path) = picker.save_file() {
        editor.save_as(&path);
    }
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
    egui::Window::new("Unsaved changes")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            ui.label(format!("{name} has unsaved changes"));
            ui.horizontal(|ui| {
                if ui.button("Save").clicked() && editor.save() {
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
    egui::Window::new("Key Bindings")
        .collapsible(false)
        .resizable(true)
        .show(ctx, |ui| {
            ui.heading("Key Bindings");
            ui.add_space(10.0);
            
            ui.label("Note: Changes take effect immediately.");
            ui.add_space(10.0);
            
            render_binding_selector(editor, ui, "Pan Camera:", BindingType::Pan);
            render_binding_selector(editor, ui, "Place Block:", BindingType::PlaceBlock);
            render_binding_selector(editor, ui, "Remove Block:", BindingType::RemoveBlock);
            render_binding_selector(editor, ui, "Zoom In:", BindingType::ZoomIn);
            render_binding_selector(editor, ui, "Zoom Out:", BindingType::ZoomOut);
            render_binding_selector(editor, ui, "Save (Ctrl+):", BindingType::Save);
            render_binding_selector(editor, ui, "Open (Ctrl+):", BindingType::Open);
            
            ui.add_space(20.0);
            
            ui.horizontal(|ui| {
                if ui.button("Reset to Default").clicked() {
                    editor.key_bindings = KeyBindings::default();
                }
                
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Save & Close").clicked() {
                        editor.key_bindings.save();
                        editor.show_key_bindings = false;
                    }
                    
                    if ui.button("Cancel").clicked() {
                        // Reload bindings to discard changes
                        editor.key_bindings.load();
                        editor.show_key_bindings = false;
                    }
                });
            });
        });
}

fn render_binding_selector(editor: &mut CelesteMapEditor, ui: &mut egui::Ui, label: &str, binding_type: BindingType) {
    ui.horizontal(|ui| {
        ui.label(label);
        
        // First, show a combo box to select between Key and Mouse
        let current_mode = editor.key_bindings.get_input_mode(binding_type.clone());
        let mode_text = match current_mode {
            InputMode::Keyboard => "Keyboard Key",
            InputMode::Mouse => "Mouse Button",
        };
        
        let mut mode_changed = false;
        let mut new_mode = current_mode.clone();
        
        egui::ComboBox::from_id_source(format!("{}_type", label))
            .selected_text(mode_text)
            .show_ui(ui, |ui| {
                if ui.selectable_label(current_mode == InputMode::Keyboard, "Keyboard Key").clicked() {
                    new_mode = InputMode::Keyboard;
                    mode_changed = true;
                }
                if ui.selectable_label(current_mode == InputMode::Mouse, "Mouse Button").clicked() {
                    new_mode = InputMode::Mouse;
                    mode_changed = true;
                }
            });
        
        // Handle mode change
        if mode_changed {
            match new_mode {
                InputMode::Keyboard => {
                    editor.key_bindings.update_binding(binding_type.clone(), InputBinding::Key(egui::Key::Space));
                },
                InputMode::Mouse => {
                    editor.key_bindings.update_binding(binding_type.clone(), InputBinding::MouseButton(egui::PointerButton::Middle));
                },
            }
        }
        
        // Then show specific options based on the current mode
        match editor.key_bindings.get_input_mode(binding_type.clone()) {
            InputMode::Keyboard => {
                if let Some(current_key) = editor.key_bindings.get_current_key(binding_type.clone()) {
                    egui::ComboBox::from_id_source(format!("{}_key", label))
                        .selected_text(format!("{:?}", current_key))
                        .show_ui(ui, |ui| {
                            for key in KeyBindings::get_all_available_keys() {
                                if ui.selectable_label(current_key == key, format!("{:?}", key)).clicked() {
                                    editor.key_bindings.update_binding(binding_type.clone(), InputBinding::Key(key));
                                }
                            }
                        });
                }
            },
            InputMode::Mouse => {
                if let Some(current_button) = editor.key_bindings.get_current_button(binding_type.clone()) {
                    egui::ComboBox::from_id_source(format!("{}_button", label))
                        .selected_text(format!("{:?}", current_button))
                        .show_ui(ui, |ui| {
                            for button in KeyBindings::get_all_available_mouse_buttons() {
                                if ui.selectable_label(current_button == button, format!("{:?}", button)).clicked() {
                                    editor.key_bindings.update_binding(binding_type.clone(), InputBinding::MouseButton(button));
                                }
                            }
                        });
                }
            },
        }
    });
}
