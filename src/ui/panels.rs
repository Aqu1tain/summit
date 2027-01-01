use eframe::egui;

use crate::app::{Action, CelesteMapEditor};
use crate::ui::dialogs::{pick_celeste_dir, pick_map, save_map_as};

const ZOOM_STEP: f32 = 1.2;

pub fn menu_bar(editor: &mut CelesteMapEditor, ctx: &egui::Context) {
    egui::TopBottomPanel::top("menu_bar").show(ctx, |ui| {
        ui.horizontal(|ui| {
            let mut menu_open = false;
            ui.menu_button("File", |ui| {
                menu_open = true;
                file_menu(editor, ui);
            });
            ui.menu_button("View", |ui| {
                menu_open = true;
                view_menu(editor, ui);
            });
            editor.block_canvas(menu_open, ctx);
        });
    });
}

fn file_menu(editor: &mut CelesteMapEditor, ui: &mut egui::Ui) {
    let has_map = editor.map.is_some();
    if ui.button("Open…").clicked() {
        ui.close_menu();
        pick_map(editor);
    }
    if ui.add_enabled(has_map, egui::Button::new("Save")).clicked() {
        ui.close_menu();
        editor.save();
    }
    if ui.add_enabled(has_map, egui::Button::new("Save as…")).clicked() {
        ui.close_menu();
        save_map_as(editor);
    }
    ui.separator();
    if ui.button("Celeste folder…").clicked() {
        ui.close_menu();
        pick_celeste_dir(editor, ui.ctx());
    }
    ui.separator();
    if ui.button("Quit").clicked() {
        ui.close_menu();
        editor.request(Action::Quit);
    }
}

fn view_menu(editor: &mut CelesteMapEditor, ui: &mut egui::Ui) {
    let view = &mut editor.view;
    ui.checkbox(&mut view.all_rooms, "All rooms");
    ui.checkbox(&mut view.fg_tiles, "Foreground tiles");
    ui.checkbox(&mut view.fg_decals, "Foreground decals");
    ui.checkbox(&mut view.entities, "Entities");
    ui.checkbox(&mut view.grid, "Grid");
    ui.checkbox(&mut view.labels, "Room names");
    ui.separator();

    let center = editor.canvas_rect.center();
    if ui.button("Zoom in").clicked() {
        editor.camera.zoom_by(ZOOM_STEP, center);
    }
    if ui.button("Zoom out").clicked() {
        editor.camera.zoom_by(1.0 / ZOOM_STEP, center);
    }
    if ui.button("Actual size").clicked() {
        editor.camera.zoom_to(1.0, center);
    }
    if ui.button("Fit room").clicked() {
        editor.focus_requested = true;
    }
    ui.separator();
    if ui.button("Key bindings…").clicked() {
        ui.close_menu();
        editor.show_key_bindings = true;
    }
}

pub fn status_bar(editor: &CelesteMapEditor, ctx: &egui::Context) {
    egui::TopBottomPanel::bottom("status_bar").show(ctx, |ui| {
        ui.horizontal(|ui| {
            if let Some((room, (x, y))) = editor.hovered_cell() {
                ui.label(&room.name);
                ui.label(format!("{x}, {y}"));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(format!("{:.0}%", editor.camera.zoom() * 100.0));
            });
        });
    });
}

pub fn error_bar(editor: &mut CelesteMapEditor, ctx: &egui::Context) {
    let Some(error) = editor.error.clone() else { return };
    egui::TopBottomPanel::top("error_bar").show(ctx, |ui| {
        ui.horizontal(|ui| {
            ui.label(error);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Dismiss").clicked() {
                    editor.error = None;
                }
            });
        });
    });
}
