use eframe::egui::{
    self, vec2, Align, Align2, FontId, Layout, Rect, Response, RichText, Sense, TextStyle, Ui,
};

use crate::app::workspace::{Dialog, PlayFrom};
use crate::app::{Action, CelesteMapEditor};
use crate::map::problems::{Fix, Problem, Severity};
use crate::play::Status;
use crate::ui::dialogs::{
    export_mod, pick_celeste_dir, pick_map, pick_recording, pick_reference, save_map, save_map_as,
};
use crate::ui::tools::{self, Tool};
use crate::ui::theme::{
    bar_frame, counted, primary_button, ACCENT, HOVERED, PANEL, RAISED, TEXT, TEXT_MUTED, TEXT_SECONDARY,
};

const ZOOM_STEP: f32 = 1.2;
const ROOM_ROW_HEIGHT: f32 = 28.0;
const ROOM_ROW_PADDING: f32 = 16.0;

pub fn menu_bar(editor: &mut CelesteMapEditor, ctx: &egui::Context) {
    egui::TopBottomPanel::top("menu_bar").frame(bar_frame()).show(ctx, |ui| {
        egui::menu::bar(ui, |ui| {
            let mut menu_open = false;
            ui.menu_button("File", |ui| {
                menu_open = true;
                file_menu(editor, ui);
            });
            if editor.map.is_some() {
                ui.menu_button("Edit", |ui| {
                    menu_open = true;
                    edit_menu(editor, ui);
                });
            }
            ui.menu_button("View", |ui| {
                menu_open = true;
                view_menu(editor, ui);
            });
            editor.block_canvas(menu_open, ctx);
            if editor.map.is_some() {
                ui.add_space(16.0);
                toolbar(editor, ui);
            }
            open_map_title(editor, ui);
        });
    });
}

fn open_map_title(editor: &mut CelesteMapEditor, ui: &mut Ui) {
    let Some(map) = &editor.map else { return };
    let (name, path, modified) = (map.name(), map.path.display().to_string(), map.is_modified());
    let status = editor.playing.test.as_ref().map(|test| test.status.clone());
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        match status {
            None => {
                let play = ui.add(primary_button("Play")).on_hover_text("This room, F5");
                if play.clicked() {
                    editor.play(PlayFrom::Room);
                }
            }
            Some(status) => {
                let label = if status == Status::Launching { "Starting Celeste…" } else { "Stop test" };
                if ui.button(label).clicked() {
                    editor.finish_test();
                }
            }
        }
        if modified {
            ui.label(RichText::new("Unsaved").color(TEXT_MUTED));
        }
        ui.label(RichText::new(name).color(TEXT)).on_hover_text(path);
    });
}

fn file_menu(editor: &mut CelesteMapEditor, ui: &mut Ui) {
    let has_map = editor.map.is_some();
    if ui.button("New project…").clicked() {
        ui.close_menu();
        editor.dialog = Some(Dialog::NewProject(Default::default()));
    }
    if ui.button("Open…").clicked() {
        ui.close_menu();
        pick_map(editor);
    }
    if ui.add_enabled(has_map, egui::Button::new("Save")).clicked() {
        ui.close_menu();
        save_map(editor);
    }
    if ui.add_enabled(has_map, egui::Button::new("Save as…")).clicked() {
        ui.close_menu();
        save_map_as(editor);
    }
    if ui.add_enabled(has_map, egui::Button::new("Export mod…")).clicked() {
        ui.close_menu();
        export_mod(editor);
    }
    ui.separator();
    if ui.add_enabled(has_map, egui::Button::new("Map settings…")).clicked() {
        ui.close_menu();
        editor.dialog = Some(Dialog::MapSettings);
    }
    if ui.add_enabled(has_map, egui::Button::new("Earlier versions…")).clicked() {
        ui.close_menu();
        editor.dialog = Some(Dialog::Versions);
    }
    if ui.add_enabled(has_map, egui::Button::new("Reference map…")).clicked() {
        ui.close_menu();
        pick_reference(editor);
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

fn toolbar(editor: &mut CelesteMapEditor, ui: &mut Ui) {
    ui.spacing_mut().item_spacing.x = 4.0;
    ui.spacing_mut().button_padding.x = 10.0;
    for tool in Tool::ALL {
        let button = ui.selectable_label(editor.tool == tool, tool.label());
        if button.on_hover_text(format!("{:?}", tool.key())).clicked() {
            editor.cancel_gesture();
            editor.tool = tool;
        }
    }
}

fn edit_menu(editor: &mut CelesteMapEditor, ui: &mut Ui) {
    let Some(history) = editor.map.as_ref().map(|map| &map.history) else { return };
    let named = |verb: &str, label: Option<&str>| match label {
        Some(label) => (format!("{verb} {}", label.to_lowercase()), true),
        None => (verb.to_string(), false),
    };
    let (undo, can_undo) = named("Undo", history.undo_label());
    let (redo, can_redo) = named("Redo", history.redo_label());
    if ui.add_enabled(can_undo, egui::Button::new(undo)).clicked() {
        editor.undo();
    }
    if ui.add_enabled(can_redo, egui::Button::new(redo)).clicked() {
        editor.redo();
    }
    ui.separator();
    let has_selection = !editor.selection.is_empty();
    if ui.add_enabled(has_selection, egui::Button::new("Copy")).clicked() {
        tools::copy(editor, ui.ctx());
        ui.close_menu();
    }
    if ui.add_enabled(has_selection, egui::Button::new("Duplicate")).clicked() {
        tools::duplicate(editor);
        ui.close_menu();
    }
    if ui.add_enabled(has_selection, egui::Button::new("Delete")).clicked() {
        tools::delete_selection(editor);
        ui.close_menu();
    }
    if ui.button("Select all").clicked() {
        tools::select_all(editor);
        ui.close_menu();
    }
    ui.separator();
    ui.checkbox(&mut editor.pixel_precision, "Move by pixels");
}

fn view_menu(editor: &mut CelesteMapEditor, ui: &mut Ui) {
    let view = &mut editor.view;
    ui.checkbox(&mut view.all_rooms, "All rooms");
    ui.checkbox(&mut view.fg_tiles, "Foreground tiles");
    ui.checkbox(&mut view.bg_tiles, "Background tiles");
    ui.checkbox(&mut view.fg_decals, "Foreground decals");
    ui.checkbox(&mut view.bg_decals, "Background decals");
    ui.checkbox(&mut view.entities, "Entities");
    ui.checkbox(&mut view.triggers, "Triggers");
    ui.checkbox(&mut view.grid, "Grid");
    ui.checkbox(&mut view.labels, "Room names");
    ui.separator();
    ui.checkbox(&mut view.player, "Player view");
    ui.checkbox(&mut view.hitboxes, "Hitboxes");
    if ui.checkbox(&mut view.tests, "Test results").changed() {
        editor.load_recordings();
    }
    if ui.button("Import test…").clicked() {
        ui.close_menu();
        pick_recording(editor);
    }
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
        editor.dialog = Some(Dialog::KeyBindings);
    }
}

pub fn room_list(editor: &mut CelesteMapEditor, ctx: &egui::Context) {
    let Some(map) = &editor.map else { return };
    let reveal = std::mem::take(&mut editor.reveal_requested);
    let frame = egui::Frame::none().fill(PANEL);

    let chosen = egui::SidePanel::left("rooms")
        .frame(frame)
        .default_width(208.0)
        .width_range(160.0..=320.0)
        .show(ctx, |ui| {
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                ui.add_space(ROOM_ROW_PADDING);
                ui.label(RichText::new("Rooms").color(TEXT));
                ui.label(RichText::new(map.rooms.len().to_string()).color(TEXT_MUTED));
            });
            ui.add_space(4.0);

            egui::ScrollArea::vertical()
                .auto_shrink([false; 2])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let mut chosen = None;
                    for i in map.rooms_by_name() {
                        let current = i == editor.current_room;
                        let row = room_row(ui, &map.rooms[i].name, current);
                        if row.clicked() {
                            chosen = Some(i);
                        }
                        if current && reveal {
                            row.scroll_to_me(None);
                        }
                    }
                    chosen
                })
                .inner
        })
        .inner;

    if let Some(room) = chosen {
        editor.selection.clear();
        editor.current_room = room;
        editor.focus_requested = true;
    }
}

fn room_row(ui: &mut Ui, name: &str, current: bool) -> Response {
    let size = vec2(ui.available_width(), ROOM_ROW_HEIGHT);
    let (rect, row) = ui.allocate_exact_size(size, Sense::click());
    let highlight = match (current, row.hovered() || row.has_focus()) {
        (true, _) => Some(RAISED),
        (false, true) => Some(HOVERED),
        (false, false) => None,
    };
    if let Some(fill) = highlight {
        ui.painter().rect_filled(rect, 0.0, fill);
    }
    if current {
        let marker = Rect::from_min_size(rect.min, vec2(3.0, rect.height()));
        ui.painter().rect_filled(marker, 0.0, ACCENT);
    }
    ui.painter().text(
        rect.left_center() + vec2(ROOM_ROW_PADDING, 0.0),
        Align2::LEFT_CENTER,
        name,
        TextStyle::Monospace.resolve(ui.style()),
        if current { TEXT } else { TEXT_SECONDARY },
    );
    row
}

pub fn status_bar(editor: &mut CelesteMapEditor, ctx: &egui::Context) {
    if editor.map.is_none() {
        return;
    }
    egui::TopBottomPanel::bottom("status_bar").frame(bar_frame()).show(ctx, |ui| {
        ui.horizontal(|ui| {
            let figure = |text: String| RichText::new(text).font(FontId::monospace(13.0));
            if let Some((room, (x, y))) = editor.hovered_cell() {
                ui.label(figure(room.name.clone()));
                ui.label(figure(format!("{x}, {y}")).color(TEXT_MUTED));
            }
            let problems = &editor.checks.problems;
            if !problems.is_empty() {
                let label = counted(problems.len(), "problem");
                if ui.selectable_label(editor.checks.open, label).clicked() {
                    editor.checks.open = !editor.checks.open;
                }
            }
            ui.label(RichText::new(editor.tool.hint()).color(TEXT_MUTED));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(figure(format!("{:.0}%", editor.camera.zoom() * 100.0)));
            });
        });
    });
}

/// What would go wrong in the game, and how to fix it.
pub fn problem_list(editor: &mut CelesteMapEditor, ctx: &egui::Context) {
    if !editor.checks.open || editor.map.is_none() {
        return;
    }
    let mut problems = editor.checks.problems.clone();
    for (name, version) in editor.missing_dependencies() {
        problems.insert(0, Problem {
            message: format!("The mod uses {name} without depending on it"),
            severity: Severity::Error,
            room: None,
            item: None,
            fix: Some(Fix::AddDependency { name, version }),
        });
    }
    let errors = editor.playing.test.as_ref().map(|test| test.errors.clone()).unwrap_or_default();
    let (mut shown, mut fixed) = (None, None);
    egui::TopBottomPanel::bottom("problems").frame(bar_frame()).default_height(176.0).show(ctx, |ui| {
        ui.set_height(176.0);
        egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
            if problems.is_empty() && errors.is_empty() {
                ui.label("No problem found");
            }
            for line in &errors {
                ui.label(RichText::new(format!("Celeste: {line}")).color(ACCENT));
            }
            for problem in &problems {
                ui.horizontal(|ui| {
                    let color = match problem.severity {
                        Severity::Error => TEXT,
                        Severity::Warning => TEXT_SECONDARY,
                    };
                    let text = RichText::new(&problem.message).color(color);
                    if ui.selectable_label(false, text).clicked() {
                        shown = Some(problem.clone());
                    }
                    if let Some(fix) = &problem.fix {
                        if ui.button(fix.label()).clicked() {
                            fixed = Some(problem.clone());
                        }
                    }
                });
            }
        });
    });
    if let Some(problem) = shown {
        editor.show_problem(&problem);
    }
    if let Some(problem) = fixed {
        editor.fix_problem(&problem);
    }
}

pub fn error_bar(editor: &mut CelesteMapEditor, ctx: &egui::Context) {
    let Some(error) = editor.error.clone() else { return };
    egui::TopBottomPanel::top("error_bar").frame(bar_frame().fill(RAISED)).show(ctx, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(error).color(TEXT));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Dismiss").clicked() {
                    editor.error = None;
                }
            });
        });
    });
}
