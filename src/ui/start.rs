use std::path::PathBuf;

use eframe::egui::{
    self, vec2, Align2, Button, Rect, Sense, TextStyle, Ui, Vec2,
};

use crate::app::recent;
use crate::app::workspace::Dialog;
use crate::app::{Action, CelesteMapEditor};
use crate::map::chapters::Chapter;
use crate::ui::dialogs::{pick_celeste_dir, pick_map};
use crate::ui::paint::paint_fitted;
use crate::ui::theme::{primary_button, HAIRLINE, HOVERED, TEXT, TEXT_MUTED, TEXT_SECONDARY};

const COLUMN_WIDTH: f32 = 440.0;
const RECENT: usize = 5;
const ROW_HEIGHT: f32 = 36.0;
const SIDE_WIDTH: f32 = 36.0;
const SIDE_BUTTON: Vec2 = Vec2::new(32.0, 28.0);
const MARK: &str = "collectables/strawberry/normal00";
const MARK_SCALE: f32 = 3.0;

pub fn show(editor: &mut CelesteMapEditor, ui: &mut Ui) {
    egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
        let left = ((ui.available_width() - COLUMN_WIDTH) / 2.0).max(24.0);
        let column = Rect::from_min_size(
            ui.cursor().min + vec2(left, 0.0),
            vec2(COLUMN_WIDTH, ui.available_height()),
        );
        ui.allocate_ui_at_rect(column, |ui| {
            ui.add_space((ui.available_height() * 0.08).max(24.0));
            strawberry(editor, ui);
            ui.add_space(12.0);
            ui.label(egui::RichText::new("Summit").size(28.0).color(TEXT));

            match &editor.assets {
                Some(_) => map_list(editor, ui),
                None => missing_celeste(editor, ui),
            }
            ui.add_space(32.0);
        });
    });
}

fn map_list(editor: &mut CelesteMapEditor, ui: &mut Ui) {
    ui.label("Celeste map editor");
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        if ui.add(primary_button("New project…")).clicked() {
            editor.dialog = Some(Dialog::NewProject(Default::default()));
        }
        if ui.button("Open map…").clicked() {
            pick_map(editor);
        }
    });
    ui.add_space(20.0);

    recent_maps(editor, ui);
    let chapters = editor.assets.iter().flat_map(|assets| &assets.chapters);
    let chosen = chapters.filter_map(|chapter| chapter_row(ui, chapter)).last();
    if let Some(action) = chosen {
        editor.request(action);
    }
}

fn recent_maps(editor: &mut CelesteMapEditor, ui: &mut Ui) {
    let recent: Vec<PathBuf> = editor.recent.maps().take(RECENT).cloned().collect();
    if recent.is_empty() {
        return;
    }
    let mut chosen = None;
    for map in recent {
        let (name, folder) = recent::labels(&map);
        let (rect, row) =
            ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
        if row.hovered() || row.has_focus() {
            ui.painter().rect_filled(rect.expand2(vec2(12.0, 0.0)), 6.0, HOVERED);
        }
        let body = TextStyle::Body.resolve(ui.style());
        ui.painter().text(rect.left_center(), Align2::LEFT_CENTER, name, body.clone(), TEXT);
        ui.painter().text(rect.right_center(), Align2::RIGHT_CENTER, folder, body, TEXT_MUTED);
        if row.clicked() {
            chosen = Some(map);
        }
    }
    ui.add_space(16.0);
    if let Some(map) = chosen {
        editor.request(Action::Open(map));
    }
}

fn missing_celeste(editor: &mut CelesteMapEditor, ui: &mut Ui) {
    ui.label("Tiles and sprites need the Celeste folder");
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        if ui.add(primary_button("Choose folder…")).clicked() {
            pick_celeste_dir(editor, ui.ctx());
        }
        if ui.button("Open map…").clicked() {
            pick_map(editor);
        }
    });
}

fn chapter_row(ui: &mut Ui, chapter: &Chapter) -> Option<Action> {
    ui.spacing_mut().item_spacing.y = 0.0;
    let size = vec2(ui.available_width(), ROW_HEIGHT);
    let (row, _) = ui.allocate_exact_size(size, Sense::hover());
    let name = TextStyle::Body.resolve(ui.style());
    ui.painter().hline(row.x_range(), row.top(), (1.0, HAIRLINE));
    ui.painter().text(row.left_center(), Align2::LEFT_CENTER, &chapter.name, name, TEXT_SECONDARY);

    let mut chosen = None;
    for (side, path) in &chapter.sides {
        let column = 3.0 - *side as usize as f32;
        let center = row.right_center() - vec2((column - 0.5) * SIDE_WIDTH, 0.0);
        let button = Rect::from_center_size(center, SIDE_BUTTON);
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
