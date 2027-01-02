use std::path::{Path, PathBuf};

use eframe::egui::{
    self, pos2, vec2, Align, Align2, Button, Image, Layout, Rect, Response, RichText, Sense,
    Stroke, TextStyle, Ui, Vec2,
};

use crate::language::t;
use crate::app::recent;
use crate::app::workspace::Dialog;
use crate::app::{Action, CelesteMapEditor};
use crate::map::chapters::Chapter;
use crate::ui::dialogs::{pick_celeste_dir, pick_map};
use crate::ui::paint::paint_fitted;
use crate::ui::theme::{primary_button, EDGE, PANEL, TEXT, TEXT_MUTED, TEXT_SECONDARY};
use crate::ui::widgets::paint_text;

const CARD: Vec2 = Vec2::new(272.0, 196.0);
const GAP: f32 = 16.0;
const MOST_COLUMNS: usize = 3;
const CARD_ROWS: usize = 2;
const ROW_HEIGHT: f32 = 36.0;
const SIDE_BUTTON: Vec2 = Vec2::new(28.0, 28.0);
const MARK: &str = "collectables/strawberry/normal00";
const MARK_SCALE: f32 = 2.0;

pub fn show(editor: &mut CelesteMapEditor, ui: &mut Ui) {
    egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
        let fitting = ((ui.available_width() - GAP) / (CARD.x + GAP)) as usize;
        let columns = fitting.clamp(1, MOST_COLUMNS);
        let width = columns as f32 * (CARD.x + GAP) - GAP;
        let left = ((ui.available_width() - width) / 2.0).max(0.0);
        let corner = ui.cursor().min + vec2(left, 0.0);
        let column = Rect::from_min_size(corner, vec2(width, ui.available_height()));
        ui.allocate_ui_at_rect(column, |ui| {
            ui.add_space((ui.available_height() * 0.06).max(GAP));
            header(editor, ui);
            ui.add_space(24.0);
            match &editor.assets {
                Some(_) => {
                    first_steps(editor, ui);
                    recent_maps(editor, ui, columns);
                    chapters(editor, ui, columns);
                }
                None => missing_celeste(editor, ui),
            }
            ui.add_space(32.0);
        });
    });
}

fn header(editor: &mut CelesteMapEditor, ui: &mut Ui) {
    ui.horizontal(|ui| {
        strawberry(editor, ui);
        ui.label(RichText::new("Summit").size(28.0).color(TEXT));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.add(primary_button("New project…")).clicked() {
                editor.dialog = Some(Dialog::NewProject(Default::default()));
            }
            if ui.button(t("Open map…")).clicked() {
                pick_map(editor);
            }
        });
    });
}

/// For those who never opened a map.
fn first_steps(editor: &mut CelesteMapEditor, ui: &mut Ui) {
    if editor.recent.maps().next().is_some() {
        return;
    }
    egui::Frame::none().fill(PANEL).rounding(8.0).inner_margin(20.0).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new(t("New to making maps?")).heading().color(TEXT));
                ui.label(t("Draw a first room and play it in Celeste, one step at a time"));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.add(primary_button("Make a first room")).clicked() {
                    editor.start_guide();
                }
            });
        });
    });
    ui.add_space(24.0);
}

fn recent_maps(editor: &mut CelesteMapEditor, ui: &mut Ui, columns: usize) {
    let recent: Vec<PathBuf> = editor.recent.maps().take(columns * CARD_ROWS).cloned().collect();
    if recent.is_empty() {
        return;
    }
    let mut chosen = None;
    ui.spacing_mut().item_spacing = Vec2::splat(GAP);
    for line in recent.chunks(columns) {
        ui.horizontal(|ui| {
            for map in line {
                if map_card(editor, ui, map).clicked() {
                    chosen = Some(map.clone());
                }
            }
        });
    }
    ui.add_space(8.0);
    if let Some(map) = chosen {
        editor.request(Action::Open(map));
    }
}

/// A recent map, as it looked when it was last opened or saved.
fn map_card(editor: &mut CelesteMapEditor, ui: &mut Ui, map: &Path) -> Response {
    let (name, folder) = recent::labels(map);
    let (rect, card) = ui.allocate_exact_size(CARD, Sense::click());
    let picture = Rect::from_min_size(rect.min, vec2(CARD.x, CARD.x * 9.0 / 16.0));
    match editor.recent.show_picture(map, ui.ctx()) {
        Some(texture) => Image::new(&texture, picture.size()).paint_at(ui, picture),
        None => {
            ui.painter().rect_filled(picture, 0.0, PANEL);
        }
    }
    let pointed = card.hovered() || card.has_focus();
    let edge = if pointed { Stroke::new(2.0, TEXT) } else { Stroke::new(1.0, EDGE) };
    ui.painter().rect_stroke(picture, 0.0, edge);

    let line = pos2(rect.left(), picture.bottom() + 20.0);
    let color = if pointed { TEXT } else { TEXT_SECONDARY };
    let folder = ui.painter().text(
        pos2(rect.right(), line.y),
        Align2::RIGHT_CENTER,
        folder,
        TextStyle::Body.resolve(ui.style()),
        TEXT_MUTED,
    );
    paint_text(ui, line, folder.left() - line.x - 12.0, &name, TextStyle::Body, color);
    card.on_hover_text(map.display().to_string())
}

fn chapters(editor: &mut CelesteMapEditor, ui: &mut Ui, columns: usize) {
    let Some(assets) = &editor.assets else { return };
    let lines = assets.chapters.len().div_ceil(columns);
    if lines == 0 {
        return;
    }
    let mut chosen = None;
    ui.label(RichText::new(t("Chapters")).color(TEXT));
    ui.spacing_mut().item_spacing = vec2(GAP, 0.0);
    ui.horizontal_top(|ui| {
        for column in assets.chapters.chunks(lines) {
            ui.vertical(|ui| {
                ui.set_width(CARD.x);
                for chapter in column {
                    chosen = chapter_row(ui, chapter).or(chosen.take());
                }
            });
        }
    });
    if let Some(action) = chosen {
        editor.request(action);
    }
}

fn missing_celeste(editor: &mut CelesteMapEditor, ui: &mut Ui) {
    ui.label(t("Tiles and sprites need the Celeste folder"));
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        if ui.add(primary_button("Choose folder…")).clicked() {
            pick_celeste_dir(editor, ui.ctx());
        }
    });
}

fn chapter_row(ui: &mut Ui, chapter: &Chapter) -> Option<Action> {
    let (line, _) = ui.allocate_exact_size(vec2(CARD.x, ROW_HEIGHT), Sense::hover());
    let sides = 3.0 * (SIDE_BUTTON.x + 4.0);
    paint_text(ui, line.left_center(), CARD.x - sides, t(&chapter.name), TextStyle::Body, TEXT_SECONDARY);
    ui.spacing_mut().button_padding.x = 4.0;
    let mut chosen = None;
    for (side, path) in &chapter.sides {
        let from_right = (3.0 - *side as usize as f32 - 0.5) * (SIDE_BUTTON.x + 4.0);
        let button = Rect::from_center_size(line.right_center() - vec2(from_right, 0.0), SIDE_BUTTON);
        if ui.put(button, Button::new(format!("{side:?}"))).clicked() {
            chosen = Some(Action::Open(path.clone()));
        }
    }
    chosen
}

fn strawberry(editor: &CelesteMapEditor, ui: &mut Ui) {
    let Some(sprite) = editor.assets.as_ref().and_then(|a| a.atlas.sprite(MARK)) else { return };
    let (rect, _) = ui.allocate_exact_size(sprite.size * MARK_SCALE, Sense::hover());
    paint_fitted(ui.painter(), &[sprite.fitted(rect)], rect);
}
