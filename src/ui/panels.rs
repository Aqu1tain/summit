use std::time::Duration;

use eframe::egui::{
    self, vec2, Align, Align2, FontId, Layout, Rect, Response, RichText, Sense, TextStyle, Ui,
};

use crate::app::workspace::PlayFrom;
use crate::app::CelesteMapEditor;
use crate::map::problems::{Fix, Problem, Severity};
use crate::play::Status;
use crate::ui::menus;
use crate::ui::theme::{
    bar_frame, counted, primary_button, ACCENT, HOVERED, PANEL, RAISED, TEXT, TEXT_MUTED, TEXT_SECONDARY,
};

const NOTICE_TIME: Duration = Duration::from_millis(2200);
const ROOM_ROW_HEIGHT: f32 = 28.0;
const ROOM_ROW_PADDING: f32 = 16.0;

pub fn menu_bar(editor: &mut CelesteMapEditor, ctx: &egui::Context) {
    let in_window = !editor.has_system_menus();
    if !in_window && editor.map.is_none() {
        editor.block_canvas(false, ctx);
        return;
    }
    egui::TopBottomPanel::top("menu_bar").frame(bar_frame()).show(ctx, |ui| {
        egui::menu::bar(ui, |ui| {
            let menu_open = in_window && menus::show(editor, ui);
            editor.block_canvas(menu_open, ctx);
            open_map_title(editor, ui);
        });
    });
}

fn open_map_title(editor: &mut CelesteMapEditor, ui: &mut Ui) {
    let Some(map) = &editor.map else { return };
    let (name, path, modified) = (map.name(), map.path.display().to_string(), map.is_modified());
    let status = editor.playing.test.as_ref().map(|test| test.status.clone());
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.spacing_mut().button_padding.x = 12.0;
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

pub fn room_list(editor: &mut CelesteMapEditor, ctx: &egui::Context) {
    let Some(map) = &editor.map else { return };
    let reveal = std::mem::take(&mut editor.reveal_requested);
    let selected = editor.selected_rooms();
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
                        let row = room_row(ui, &map.rooms[i].name, selected.contains(&i));
                        if row.clicked() {
                            let held = ui.input().modifiers;
                            chosen = Some((i, held.shift || held.command));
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

    let Some((room, several)) = chosen else { return };
    if several {
        editor.toggle_room(room);
        return;
    }
    editor.selection.clear();
    editor.chosen_rooms.clear();
    editor.current_room = room;
    editor.focus_requested = true;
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
    let (mut shown, mut fixed, mut fix_all) = (None, None, false);
    egui::TopBottomPanel::bottom("problems").frame(bar_frame()).default_height(176.0).show(ctx, |ui| {
        ui.set_height(176.0);
        egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
            if problems.is_empty() && errors.is_empty() {
                ui.label("No problem found");
            }
            if problems.iter().filter(|problem| problem.fix.is_some()).count() > 1 {
                let fix = ui.button("Fix all");
                fix_all = fix.on_hover_text("Nothing is removed, and one undo brings it back").clicked();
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
    if fix_all {
        let fixed = editor.fix_all();
        editor.tell(&format!("{} fixed", counted(fixed, "problem")));
    }
    if let Some(problem) = shown {
        editor.show_problem(&problem);
    }
    if let Some(problem) = fixed {
        editor.fix_problem(&problem);
    }
}

/// What just worked, for a moment, without anything to dismiss.
pub fn notice(editor: &mut CelesteMapEditor, ctx: &egui::Context) {
    let Some((text, since)) = &editor.notice else { return };
    let left = NOTICE_TIME.saturating_sub(since.elapsed());
    if left.is_zero() {
        editor.notice = None;
        return;
    }
    ctx.request_repaint_after(left);
    let place = egui::Area::new("notice").order(egui::Order::Foreground).interactable(false);
    place.anchor(Align2::CENTER_BOTTOM, vec2(0.0, -56.0)).show(ctx, |ui| {
        egui::Frame::popup(&ctx.style()).fill(RAISED).show(ui, |ui| {
            ui.label(RichText::new(text).color(TEXT));
        });
    });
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
