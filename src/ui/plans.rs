//! Plans over the map, drawn like the sheets of an architect, and the library they come from.

use std::time::{Duration, Instant};

use eframe::egui::{
    self, vec2, Align2, Color32, FontId, Painter, Pos2, Rect, Response, RichText, Sense, Shape, Stroke, TextStyle, Ui,
};

use crate::app::camera::Camera;
use crate::app::plans::{corner_of, Sketch};
use crate::app::CelesteMapEditor;
use crate::map::blueprints::Blueprint;
use crate::map::plans;
use crate::map::room::{Room, TILE_PX};
use crate::ui::canvas::{draw_still, draw_triggers};
use crate::ui::paint::Batch;
use crate::ui::theme::{primary_button, HOVERED, RAISED, TEXT, TEXT_MUTED, TEXT_SECONDARY};
use crate::ui::tools::{self, Gesture, Tool};
use crate::ui::widgets::{field, icon_button, paint_text, search, section};
use crate::ui::icons;

const SHEET: Color32 = Color32::from_rgb(28, 62, 118);
const LINES: Color32 = Color32::from_rgb(120, 170, 236);
const CHOSEN: Color32 = Color32::from_rgb(214, 232, 255);
/// What white becomes on a plan.
const INK: [f32; 4] = [0.66, 0.82, 1.0, 0.85];
const SHEET_OPACITY: f32 = 0.5;
const SMALLEST_GRID: f32 = 7.0;
const SMALLEST_LABEL: f32 = 48.0;
/// Time spent per frame on passages seen for the first time.
const PICTURE_BUDGET: Duration = Duration::from_millis(6);
const TALLEST: f32 = 132.0;
const PADDING: f32 = 6.0;

/// Every plan of the map, then the one in hand or being drawn.
pub fn draw(editor: &CelesteMapEditor, painter: &Painter) {
    let Some(map) = &editor.map else { return };
    let visible = editor.camera.rect_to_map(painter.clip_rect());
    for (index, room) in map.rooms.iter().enumerate() {
        if !editor.view.all_rooms && index != editor.current_room {
            continue;
        }
        let Some(level) = editor.level(index).filter(|level| !plans::plans(level).is_empty()) else { continue };
        for (at, (plan, drawn)) in plans::plans(level).iter().zip(editor.drawn_plans(index)).enumerate() {
            let cells = plans::cells(plan);
            let corner = corner_of(room, (cells.x, cells.y));
            if !drawn.bounds.translate(corner.to_vec2()).intersects(visible) {
                continue;
            }
            let chosen = editor.tool == Tool::Plan && editor.plans.chosen == Some((index, at));
            let name = plan["name"].as_str().unwrap_or_default();
            paint_plan(editor, painter, &drawn, corner, name, chosen);
        }
    }
    if editor.tool != Tool::Plan {
        return;
    }
    if let Some((held, p)) = editor.plans.held.as_ref().zip(editor.pointer) {
        let spot = editor.spot_of_held().and_then(|(room, cell)| Some(corner_of(map.rooms.get(room)?, cell)));
        let corner = spot.unwrap_or(p - held.room.bounds.size() / 2.0);
        paint_plan(editor, painter, &held.room, corner, "", spot.is_some());
    }
    if let Some(Gesture::SketchPlan { room, from }) = editor.gesture {
        let cells = tools::sketched_cells(editor, room, from);
        if let Some((cells, room)) = cells.zip(map.rooms.get(room)) {
            let size = vec2(cells.width as f32, cells.height as f32) * TILE_PX;
            let rect = Rect::from_min_size(corner_of(room, (cells.x, cells.y)), size);
            sheet(painter, &editor.camera, rect, true);
            let below = editor.camera.rect_to_screen(rect).center_bottom() + vec2(0.0, 6.0);
            let text = format!("{} × {}", cells.width, cells.height);
            painter.text(below, Align2::CENTER_TOP, text, FontId::monospace(12.0), TEXT);
        }
    }
}

fn paint_plan(editor: &CelesteMapEditor, painter: &Painter, room: &Room, corner: Pos2, name: &str, chosen: bool) {
    let camera = editor.camera.seen_from(corner);
    sheet(painter, &camera, room.bounds, chosen);
    ink(editor, painter, &camera, room);
    let rect = camera.rect_to_screen(room.bounds);
    if name.is_empty() || rect.width() < SMALLEST_LABEL {
        return;
    }
    let inside = plans::is_note(&room.level);
    let wide = if inside { rect.width() - PADDING * 2.0 } else { f32::INFINITY };
    let text = painter.layout(name.to_string(), FontId::proportional(13.0), CHOSEN, wide);
    let at = match inside {
        true => rect.center() - text.size() / 2.0,
        false => rect.left_top() - vec2(0.0, text.size().y + 4.0),
    };
    if !inside {
        painter.rect_filled(Rect::from_min_size(at, text.size()).expand2(vec2(5.0, 2.0)), 3.0, SHEET);
    }
    painter.with_clip_rect(painter.clip_rect().intersect(if inside { rect } else { Rect::EVERYTHING })).galley(at, text);
}

/// Blue paper with its grid.
fn sheet(painter: &Painter, camera: &Camera, area: Rect, chosen: bool) {
    let rect = camera.rect_to_screen(area);
    painter.rect_filled(rect, 0.0, SHEET.linear_multiply(SHEET_OPACITY));
    let step = TILE_PX * camera.scale();
    if step >= SMALLEST_GRID {
        let line = Stroke::new(1.0, LINES.linear_multiply(0.14));
        let painter = painter.with_clip_rect(painter.clip_rect().intersect(rect));
        for x in 1..(area.width() / TILE_PX).round() as i32 {
            painter.vline(rect.min.x + x as f32 * step, rect.y_range(), line);
        }
        for y in 1..(area.height() / TILE_PX).round() as i32 {
            painter.hline(rect.x_range(), rect.min.y + y as f32 * step, line);
        }
    }
    let edge = if chosen { Stroke::new(2.0, CHOSEN) } else { Stroke::new(1.0, LINES) };
    painter.rect_stroke(rect, 0.0, edge);
}

/// What a plan is made of, in blue.
fn ink(editor: &CelesteMapEditor, painter: &Painter, camera: &Camera, room: &Room) {
    let mut batch = Batch::new(*camera, Rect::EVERYTHING);
    draw_still(&mut batch, room, editor);
    let blue = |color: Color32| {
        let [r, g, b, a] = color.to_array();
        let part = |value: u8, by: f32| (f32::from(value) * by * INK[3]) as u8;
        Color32::from_rgba_premultiplied(part(r, INK[0]), part(g, INK[1]), part(b, INK[2]), part(a, 1.0))
    };
    for mut mesh in batch.into_meshes() {
        mesh.vertices.iter_mut().for_each(|vertex| vertex.color = blue(vertex.color));
        painter.add(Shape::mesh(mesh));
    }
    draw_triggers(editor, painter, camera, room, room.objects(editor.assets.as_ref()));
}

pub fn panel(editor: &mut CelesteMapEditor, ui: &mut Ui) {
    chosen(editor, ui);
    if editor.plans.held.is_none() {
        ui.horizontal(|ui| {
            ui.label("Drag to draw");
            ui.selectable_value(&mut editor.plans.sketch, Sketch::Ground, "Ground");
            ui.selectable_value(&mut editor.plans.sketch, Sketch::Note, "Note");
        });
    }
    let planned = editor.plans_to_build().len();
    if planned > 1 && ui.button(format!("Build all {planned} plans")).clicked() {
        editor.build_all_plans();
    }
    ui.add_space(4.0);
    search(ui, &mut editor.plans.search, "Search, like spring or wind");
    let library = editor.plans.library.clone();
    let query = editor.plans.search.trim().to_lowercase();
    let started = Instant::now();
    let mut picked = None;
    let list = egui::ScrollArea::vertical().id_source(("plans", &query)).auto_shrink([false; 2]);
    list.show(ui, |ui| {
        if !query.is_empty() {
            let found: Vec<usize> = (0..library.len()).filter(|&index| matches(&library[index], &query)).collect();
            if found.is_empty() {
                ui.label("Nothing by that name");
            }
            picked = cards(editor, ui, &library, found, started);
            return;
        }
        let mut categories: Vec<&str> = library.iter().map(|plan| plan.category).collect();
        categories.dedup();
        for (place, category) in categories.into_iter().enumerate() {
            section(ui, category, place == 0, |ui| {
                let of_category = (0..library.len()).filter(|&index| library[index].category == category);
                picked = picked.or(cards(editor, ui, &library, of_category.collect(), started));
            });
        }
    });
    if let Some(index) = picked {
        // Chosen again, a passage is put back.
        match editor.plans.held.as_ref().is_some_and(|held| held.index == index) {
            true => editor.plans.held = None,
            false => editor.hold_blueprint(index, false),
        }
    }
}

/// Every word has to be somewhere in what is known of the passage.
fn matches(plan: &Blueprint, query: &str) -> bool {
    let known = [plan.name, plan.help, plan.category].into_iter().chain(plan.ids());
    let known = known.collect::<Vec<_>>().join(" ").to_lowercase();
    query.split_whitespace().all(|word| known.contains(word))
}

/// What can be done with the plan in hand, or with the one chosen on the map.
fn chosen(editor: &mut CelesteMapEditor, ui: &mut Ui) {
    if let Some(held) = &editor.plans.held {
        let plan = editor.plans.library[held.index].clone();
        ui.horizontal(|ui| {
            ui.label(RichText::new(plan.name).color(TEXT));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                if icon_button(ui, icons::CLOSE, "Put back", "Esc").clicked() {
                    editor.plans.held = None;
                }
                if icon_button(ui, icons::FLIP_ACROSS, "Flip", "Shift H").clicked() {
                    editor.flip_held_plan();
                }
            });
        });
        ui.label("Click in a room to place it, hold Shift to place several");
        ui.add_space(4.0);
        return;
    }
    let Some(plan) = editor.chosen_plan() else { return };
    let mut name = plan["name"].as_str().unwrap_or_default().to_string();
    let note = plans::is_note(plan);
    let typed = ui.add(field(&mut name).hint_text(if note { "What goes here" } else { "Name" }));
    if std::mem::take(&mut editor.plans.naming) {
        typed.request_focus();
    }
    if typed.changed() {
        editor.name_plan(&name);
    }
    ui.horizontal(|ui| {
        if !note && ui.add(primary_button("Build")).on_hover_text("Puts it in the room, in place of what is there").clicked() {
            editor.build_plan();
        }
        ui.spacing_mut().item_spacing.x = 0.0;
        if icon_button(ui, icons::DUPLICATE, "Duplicate", "Cmd D").clicked() {
            editor.duplicate_plan();
        }
        if icon_button(ui, icons::DELETE, "Remove", "Delete").clicked() {
            editor.remove_plan();
        }
    });
    ui.add_space(4.0);
}

/// Pictures of passages, one under the other. Returns the one clicked.
fn cards(
    editor: &CelesteMapEditor,
    ui: &mut Ui,
    library: &[Blueprint],
    shown: Vec<usize>,
    started: Instant,
) -> Option<usize> {
    let held = editor.plans.held.as_ref().map(|held| held.index);
    let mut picked = None;
    for index in shown {
        if card(editor, ui, &library[index], index, held == Some(index), started).clicked() {
            picked = Some(index);
        }
    }
    picked
}

fn card(
    editor: &CelesteMapEditor,
    ui: &mut Ui,
    plan: &Blueprint,
    index: usize,
    selected: bool,
    started: Instant,
) -> Response {
    let width = ui.available_width();
    let inside = width - PADDING * 2.0;
    let [columns, rows] = [plan.width, plan.height].map(|side| side as f32 * TILE_PX);
    // Tiles that cover whole pixels leave no line between them.
    let pixel = ui.ctx().pixels_per_point();
    let largest = (inside / columns).min(TALLEST / rows);
    let scale = (TILE_PX * largest * pixel).floor().max(1.0) / (TILE_PX * pixel);
    let picture = vec2(columns, rows) * scale;
    let font = TextStyle::Small.resolve(ui.style());
    let help = ui.painter().layout(plan.help.to_string(), font, TEXT_MUTED, inside);
    let size = vec2(width, picture.y + help.size().y + 24.0 + PADDING * 2.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let pointed = response.hovered() || response.has_focus();
    if selected || pointed {
        ui.painter().rect_filled(rect, 6.0, if selected { RAISED } else { HOVERED });
    }
    let corner = rect.min + vec2(PADDING, PADDING);
    let middle = egui::pos2(corner.x, corner.y + 8.0);
    paint_text(ui, middle, inside, plan.name, TextStyle::Body, if selected || pointed { TEXT } else { TEXT_SECONDARY });
    let below = corner + vec2(0.0, 20.0);
    let bottom = below.y + help.size().y + 4.0;
    ui.painter().galley(below, help);
    let corner = egui::pos2(rect.center().x - picture.x / 2.0, bottom);
    let place = Rect::from_min_size(((corner.to_vec2() * pixel).round() / pixel).to_pos2(), picture);
    let painter = ui.painter().with_clip_rect(ui.clip_rect().intersect(place.expand(1.0)));
    let camera = Camera::still(Pos2::ZERO, scale).seen_from(Pos2::ZERO + (place.min.to_vec2() / scale));
    sheet(&painter, &camera, Rect::from_min_size(Pos2::ZERO, vec2(columns, rows)), false);
    if editor.plans.known_picture(index).is_none() && started.elapsed() > PICTURE_BUDGET {
        ui.ctx().request_repaint();
        return response;
    }
    ink(editor, &painter, &camera, &editor.picture_of_blueprint(index));
    response
}
