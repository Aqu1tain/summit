use std::cmp::Ordering;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, vec2, Align, Align2, FontId, Key, Layout, Pos2, Rect, Response, RichText, Sense, Stroke,
    TextStyle, Ui, Vec2,
};

use crate::language::{self, say, t};
use crate::app::workspace::{Dialog, PlayFrom};
use crate::app::CelesteMapEditor;
use crate::map::problems::{Fix, Problem, Severity};
use crate::play::Status;
use crate::ui::theme::{
    bar_frame, counted, primary_button, ACCENT, CANVAS, EDGE, RAISED, TEXT, TEXT_MUTED,
    TEXT_SECONDARY,
};
use crate::ui::widgets::{explain, icon_button, keys, paint_text, row, search};
use crate::ui::{canvas, icons, menus};

const NOTICE_TIME: Duration = Duration::from_millis(2200);
const ROOM_ROW_HEIGHT: f32 = 26.0;
const STEP_HEIGHT: f32 = 44.0;
const STEP_PICTURE: Vec2 = Vec2::new(64.0, 36.0);
/// As large as the game draws it, which is enough to recognize a place.
pub const LARGE_PICTURE: Vec2 = Vec2::new(320.0, 180.0);
/// Time spent per frame on rooms of the past seen for the first time.
pub const SHOT_BUDGET: Duration = Duration::from_millis(6);
const ROOM_ROW_PADDING: f32 = 20.0;
const PROBLEM_ROW_HEIGHT: f32 = 32.0;
const FIX_WIDTH: f32 = 128.0;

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
            if editor.map.is_some() {
                history(editor, ui);
                layers(editor, ui);
            }
            open_map_title(editor, ui);
        });
    });
}

fn history(editor: &mut CelesteMapEditor, ui: &mut Ui) {
    let Some(map) = &editor.map else { return };
    let named = |verb: &str, label: Option<&str>| {
        label.map(|label| language::with_step(verb, label))
    };
    let undo = named("Undo", map.history.undo_label());
    let redo = named("Redo", map.history.redo_label());
    let mut step = |icon, label: Option<String>, nothing, keys| {
        let possible = label.is_some();
        let label = label.as_deref().unwrap_or(nothing);
        ui.add_enabled_ui(possible, |ui| icon_button(ui, icon, label, keys).clicked()).inner
    };
    let back = step(icons::UNDO, undo, "Nothing to undo", "Cmd Z");
    let forward = step(icons::REDO, redo, "Nothing to redo", "Shift Cmd Z");
    if back {
        editor.undo();
    }
    if forward {
        editor.redo();
    }
    ui.add_space(16.0);
}

/// What is shown is also what can be selected, so it is always at hand.
fn layers(editor: &mut CelesteMapEditor, ui: &mut Ui) {
    let view = &mut editor.view;
    let mut decals = view.fg_decals || view.bg_decals;
    let shown = decals;
    for (label, on) in [
        ("Front tiles", &mut view.fg_tiles),
        ("Back tiles", &mut view.bg_tiles),
        ("Entities", &mut view.entities),
        ("Triggers", &mut view.triggers),
        ("Decals", &mut decals),
    ] {
        let text = match *on {
            true => RichText::new(t(label)).color(TEXT_SECONDARY),
            false => RichText::new(t(label)).color(TEXT_MUTED).strikethrough(),
        };
        let help = if *on { "Click to hide" } else { "Click to show" };
        if ui.selectable_label(false, text).on_hover_text(t(help)).clicked() {
            *on = !*on;
        }
    }
    if decals != shown {
        (view.fg_decals, view.bg_decals) = (decals, decals);
    }
}

fn open_map_title(editor: &mut CelesteMapEditor, ui: &mut Ui) {
    let Some(map) = &editor.map else { return };
    let (name, path, modified) = (map.name(), map.path.display().to_string(), map.is_modified());
    let status = editor.playing.test.as_ref().map(|test| test.status.clone());
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.spacing_mut().button_padding.x = 12.0;
        match status {
            None => {
                let play = explain(ui.add(primary_button("Play")), "Play this room", "F5");
                if play.clicked() {
                    editor.play(PlayFrom::Room);
                }
            }
            Some(status) => {
                let label = match status {
                    Status::Launching => "Starting Celeste…",
                    Status::OpeningSteam => "Opening Steam…",
                    _ => "Stop test",
                };
                if ui.button(t(label)).clicked() {
                    editor.finish_test();
                }
            }
        }
        if modified {
            ui.label(RichText::new(t("Unsaved")).color(TEXT_MUTED));
        }
        ui.label(RichText::new(name).color(TEXT)).on_hover_text(path);
    });
}

pub fn rooms(editor: &mut CelesteMapEditor, ui: &mut Ui) {
    let rooms = editor.map.as_ref().map_or(0, |map| map.rooms.len());
    let found = search(ui, &mut editor.room_search, &say("Search {}", &[&counted(rooms, "room")]));
    ui.add_space(4.0);
    let list = egui::ScrollArea::vertical().auto_shrink([false; 2]);
    let first = list.show(ui, |ui| room_rows(editor, ui)).inner;
    if let Some(first) = first.filter(|_| found.lost_focus() && ui.input().key_pressed(Key::Enter)) {
        open_room(editor, first);
    }
}

/// Everything done since the map was opened. A click goes back there, or forward again.
pub fn history_list(editor: &mut CelesteMapEditor, ui: &mut Ui) {
    let Some(map) = &editor.map else { return };
    let (now, steps) = (map.history.past().len(), map.history.steps());
    let started = Instant::now();
    let labels: Vec<String> = std::iter::once("Opened").chain(steps).map(String::from).collect();
    let mut chosen = None;
    let list = egui::ScrollArea::vertical().auto_shrink([false; 2]).stick_to_bottom(true);
    ui.spacing_mut().item_spacing.y = 0.0;
    list.show_rows(ui, STEP_HEIGHT, labels.len(), |ui, shown| {
        for step in shown {
            let (rect, line) = row(ui, step == now, STEP_HEIGHT);
            let color = match step.cmp(&now) {
                Ordering::Less => TEXT_SECONDARY,
                Ordering::Equal => TEXT,
                Ordering::Greater => TEXT_MUTED.linear_multiply(0.6),
            };
            let picture = Rect::from_min_size(rect.min + vec2(4.0, 4.0), STEP_PICTURE);
            let shot = editor.shot_of_step(step, started.elapsed() < SHOT_BUDGET);
            let left = picture.right_center() + vec2(10.0, 0.0);
            let width = rect.right() - left.x - 8.0;
            let Some(shot) = shot else {
                paint_text(ui, left, width, t(&labels[step]), TextStyle::Body, color);
                if started.elapsed() >= SHOT_BUDGET {
                    ui.ctx().request_repaint();
                }
                if line.clicked() {
                    chosen = Some(step);
                }
                continue;
            };
            canvas::paint_shot(editor, ui.painter(), &shot, picture);
            paint_text(ui, left - vec2(0.0, 7.0), width, t(&labels[step]), TextStyle::Body, color);
            paint_text(ui, left + vec2(0.0, 9.0), width, &shot.room.name, TextStyle::Small, TEXT_MUTED);
            let clicked = line.clicked();
            line.on_hover_ui_at_pointer(|ui| {
                let (rect, _) = ui.allocate_exact_size(LARGE_PICTURE, Sense::hover());
                canvas::paint_shot(editor, ui.painter(), &shot, rect);
            });
            if clicked {
                chosen = Some(step);
            }
        }
    });
    if let Some(step) = chosen {
        editor.go_to_step(step);
    }
}

/// How the last try went, room by room. A click goes to the room.
pub fn last_test(editor: &mut CelesteMapEditor, ui: &mut Ui) {
    let Some(recording) = editor.playing.recordings.first() else {
        ui.label(RichText::new(t("Play the map to see how it goes")).color(TEXT_MUTED));
        if explain(ui.button(t("Play")), "Play this room", "F5").clicked() {
            editor.play(PlayFrom::Room);
        }
        return;
    };
    let rooms = recording.rooms();
    let deaths: usize = rooms.iter().map(|(_, report)| report.deaths.len()).sum();
    let seconds: f32 = rooms.iter().map(|(_, report)| report.seconds).sum();
    let total = format!("{}, {}, {}", clock(seconds), counted(deaths, "death"), counted(rooms.len(), "room"));
    ui.label(RichText::new(total).color(TEXT));
    ui.checkbox(&mut editor.view.tests, t("Show paths and deaths on the map"));

    let mut chosen = None;
    egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for (name, report) in &rooms {
            let (rect, line) = row(ui, false, ROOM_ROW_HEIGHT);
            let font = TextStyle::Monospace.resolve(ui.style());
            let right = rect.right_center() - vec2(8.0, 0.0);
            let time = ui.painter().text(right, Align2::RIGHT_CENTER, clock(report.seconds), font, TEXT_MUTED);
            let (count, color) = match report.deaths.len() {
                0 => (String::new(), TEXT_MUTED),
                count => (counted(count, "death"), ACCENT),
            };
            let body = TextStyle::Body.resolve(ui.style());
            let middle = time.left_center() - vec2(12.0, 0.0);
            let count = ui.painter().text(middle, Align2::RIGHT_CENTER, count, body, color);
            let left = rect.left_center() + vec2(8.0, 0.0);
            paint_text(ui, left, count.left() - left.x - 8.0, name, TextStyle::Monospace, TEXT_SECONDARY);
            if line.clicked() {
                chosen = Some(name.clone());
            }
        }
    });
    let room = editor.map.iter().flat_map(|map| &map.rooms).position(|room| Some(&room.name) == chosen.as_ref());
    if let Some(room) = room {
        open_room(editor, room);
    }
}

/// `1:05` for 65 seconds.
fn clock(seconds: f32) -> String {
    let seconds = seconds.round() as u32;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// Returns the first room shown.
fn room_rows(editor: &mut CelesteMapEditor, ui: &mut Ui) -> Option<usize> {
    let map = editor.map.as_ref()?;
    let reveal = std::mem::take(&mut editor.reveal_requested);
    let selected = editor.selected_rooms();
    let wanted = editor.room_search.to_lowercase();
    let shown = map.rooms_by_name().into_iter();
    let shown: Vec<usize> = shown.filter(|&i| map.rooms[i].name.to_lowercase().contains(&wanted)).collect();
    if shown.is_empty() {
        ui.label(RichText::new(t("No room by that name")).color(TEXT_MUTED));
    }
    ui.spacing_mut().item_spacing.y = 0.0;
    let mut chosen = None;
    for &i in &shown {
        let row = room_row(ui, &map.rooms[i].name, selected.contains(&i));
        if row.clicked() {
            let held = ui.input().modifiers;
            chosen = Some((i, held.shift || held.command));
        }
        if i == editor.current_room && reveal {
            row.scroll_to_me(None);
        }
    }
    match chosen {
        Some((room, true)) => editor.toggle_room(room),
        Some((room, false)) => open_room(editor, room),
        None => {}
    }
    shown.first().copied()
}

fn open_room(editor: &mut CelesteMapEditor, room: usize) {
    editor.selection.clear();
    editor.chosen_rooms.clear();
    editor.current_room = room;
    editor.focus_requested = true;
}

/// The whole map in small: where the view is, and a click away from anywhere.
pub fn overview(editor: &mut CelesteMapEditor, ui: &mut Ui) {
    let Some(map) = &editor.map else { return };
    let Some(whole) = map.rooms.iter().map(|room| room.bounds).reduce(Rect::union) else { return };
    let size = ui.available_size().max(vec2(8.0, 8.0));
    let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let inside = rect.shrink(8.0);
    let scale = (inside.size() / whole.size()).min_elem();
    let to_panel = |p: Pos2| inside.center() + (p - whole.center()) * scale;
    let small = |area: Rect| Rect::from_min_max(to_panel(area.min), to_panel(area.max));

    let painter = ui.painter().with_clip_rect(rect);
    painter.rect_filled(rect, 6.0, CANVAS);
    for room in &map.rooms {
        let bounds = small(room.bounds);
        painter.rect_filled(Rect::from_center_size(bounds.center(), bounds.size().max(vec2(1.0, 1.0))), 0.0, EDGE);
    }
    if let Some(room) = editor.current_room() {
        let bounds = small(room.bounds);
        painter.rect_filled(Rect::from_center_size(bounds.center(), bounds.size().max(vec2(3.0, 3.0))), 0.0, ACCENT);
    }
    let view = small(editor.camera.rect_to_map(editor.canvas_rect));
    painter.rect_stroke(view, 2.0, Stroke::new(1.0, TEXT));

    let Some(p) = response.interact_pointer_pos().filter(|_| response.clicked() || response.dragged()) else {
        return;
    };
    let target = whole.center() + (p - inside.center()) / scale;
    let room = map.rooms.iter().position(|room| room.contains(target));
    editor.camera.center_on(target, editor.canvas_rect);
    if let Some(room) = room.filter(|_| response.clicked()) {
        editor.selection.clear();
        editor.chosen_rooms.clear();
        editor.go_to_room(room);
    }
}

fn room_row(ui: &mut Ui, name: &str, current: bool) -> Response {
    let (rect, response) = row(ui, current, ROOM_ROW_HEIGHT);
    if current {
        let marker = Rect::from_center_size(rect.left_center() + vec2(8.0, 0.0), vec2(4.0, 12.0));
        ui.painter().rect_filled(marker, 1.0, ACCENT);
    }
    let left = rect.left_center() + vec2(ROOM_ROW_PADDING, 0.0);
    let color = if current { TEXT } else { TEXT_SECONDARY };
    paint_text(ui, left, rect.width() - ROOM_ROW_PADDING - 8.0, name, TextStyle::Monospace, color);
    response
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
            ui.label(RichText::new(keys(editor.tool.hint())).color(TEXT_MUTED));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let zoom = figure(format!("{:.0}%", editor.camera.zoom() * 100.0));
                if explain(ui.selectable_label(false, zoom), "Fit", "Z").clicked() {
                    editor.show_work();
                }
                if explain(ui.selectable_label(false, t("Shortcuts")), "All of them", "?").clicked() {
                    editor.dialog = Some(Dialog::Shortcuts);
                }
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
            message: say("The mod uses {} without depending on it", &[&name]),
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
        ui.horizontal(|ui| {
            ui.label(RichText::new(counted(problems.len(), "problem")).color(TEXT));
            if problems.iter().filter(|problem| problem.fix.is_some()).count() > 1 {
                let fix = ui.button(t("Fix all"));
                fix_all = fix.on_hover_text(t("Nothing is removed, and one undo brings it back")).clicked();
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                editor.checks.open = !icon_button(ui, icons::CLOSE, "Close", "").clicked();
            });
        });
        egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
            if problems.is_empty() && errors.is_empty() {
                ui.label(t("No problem found"));
            }
            ui.spacing_mut().item_spacing.y = 2.0;
            for line in &errors {
                ui.label(RichText::new(format!("Celeste: {line}")).color(ACCENT));
            }
            for problem in &problems {
                let (rect, line) = row(ui, false, PROBLEM_ROW_HEIGHT);
                let color = match problem.severity {
                    Severity::Error => ACCENT,
                    Severity::Warning => TEXT_MUTED,
                };
                ui.painter().circle_filled(rect.left_center() + vec2(12.0, 0.0), 3.0, color);
                let mut width = rect.width() - 24.0;
                if let Some(fix) = &problem.fix {
                    let place = Rect::from_min_max(rect.right_top() - vec2(FIX_WIDTH, 0.0), rect.max);
                    width -= FIX_WIDTH;
                    if ui.put(place.shrink2(vec2(4.0, 2.0)), egui::Button::new(fix.label())).clicked() {
                        fixed = Some(problem.clone());
                    }
                }
                paint_text(ui, rect.left_center() + vec2(24.0, 0.0), width, &problem.message, TextStyle::Body, TEXT);
                if line.clicked() && fixed.is_none() {
                    shown = Some(problem.clone());
                }
            }
        });
    });
    if fix_all {
        let fixed = editor.fix_all();
        editor.tell(&say("{} fixed", &[&counted(fixed, "problem")]));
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
            ui.label(RichText::new(language::message(&error)).color(TEXT));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button(t("Dismiss")).clicked() {
                    editor.error = None;
                }
            });
        });
    });
}
