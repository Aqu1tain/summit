//! Choosing who speaks by their face, and adding characters of one's own.

use std::time::{Duration, Instant};

use eframe::egui::{
    self, pos2, vec2, Align, Color32, FontId, Mesh, Rect, RichText, Sense, Shape, Stroke, TextureFilter, TextureHandle,
    Ui, Vec2,
};

use crate::language::t;
use crate::app::characters::{read_faces, NewCharacter, VOICES};
use crate::app::workspace::Dialog;
use crate::app::CelesteMapEditor;
use crate::data::assets::CelesteAssets;
use crate::data::portraits::Face;
use crate::map::dialog::{Line, Speaker};
use crate::ui::theme::{primary_button, ACCENT, EDGE, HOVERED, RAISED, TEXT, TEXT_MUTED, TEXT_SECONDARY};
use crate::ui::tilesets::needs_mod;
use crate::ui::widgets::{dialog, field, icon_button};
use crate::ui::{form, icons};

const NOBODY: &str = "Nobody";
const PICTURE: f32 = 48.0;
const CARD: Vec2 = Vec2::new(64.0, 70.0);
const COLUMNS: usize = 3;
const READ_TIME: Duration = Duration::from_millis(5);

/// A character being made, and the line that it will say.
pub struct Draft {
    character: NewCharacter,
    pictures: Vec<TextureHandle>,
    line: usize,
    problem: String,
}

impl Draft {
    pub fn new(line: usize) -> Self {
        let character = NewCharacter { name: String::new(), voice: 0, faces: Vec::new() };
        Self { character, pictures: Vec::new(), line, problem: String::new() }
    }
}

/// What came of choosing who speaks.
#[derive(Default)]
pub struct Chosen {
    pub changed: bool,
    pub adds_character: bool,
}

/// Who speaks, with which face and from which side.
/// Those whose names start with `own` are of the mod.
pub fn speaker(ui: &mut Ui, assets: Option<&mut CelesteAssets>, own: &str, line: &mut Line) -> Chosen {
    let before = line.speaker.clone();
    let short = |name: &str| readable(name.strip_prefix(own).unwrap_or(name));
    let mut chosen = Chosen::default();
    let Some(CelesteAssets { portraits, faces: images, .. }) = assets else { return chosen };
    let started = Instant::now();
    let mut picture = |ui: &Ui, face: &Face, rect: Rect| {
        if images.known(face).is_none() && started.elapsed() > READ_TIME {
            ui.ctx().request_repaint();
            return;
        }
        if let Some(texture) = images.read(face, ui.ctx()) {
            paint(ui, &texture, rect);
        }
    };

    let name = line.speaker.as_ref().map(|speaker| speaker.name.clone());
    let now = line.speaker.as_ref().and_then(|speaker| {
        portraits.get(&speaker.name)?.iter().find(|face| face.name == speaker.expression)
    });
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(PICTURE), Sense::hover());
    ui.painter().rect(rect, 4.0, RAISED, Stroke::new(1.0, EDGE));
    if let Some(face) = now {
        picture(ui, face, rect);
    }
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        let width = ui.available_width() - 36.0 - ui.spacing().button_padding.x * 2.0;
        let shown = name.as_deref().map_or(t(NOBODY).to_string(), short);
        let menu = egui::ComboBox::from_id_source("speaker").width(width).selected_text(shown);
        menu.show_ui(ui, |ui| {
            ui.set_min_width((CARD.x + 4.0) * COLUMNS as f32);
            ui.horizontal(|ui| {
                if ui.selectable_label(name.is_none(), t(NOBODY)).clicked() {
                    line.speaker = None;
                }
                chosen.adds_character = ui.button(t("Add a character…")).clicked();
            });
            let mut characters: Vec<(&String, &Vec<Face>)> = portraits.iter().collect();
            characters.sort_by_key(|(name, _)| !name.starts_with(own));
            for row in characters.chunks(COLUMNS) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for (other, faces) in row {
                        let usual = faces.iter().find(|face| face.name == "normal").unwrap_or(&faces[0]);
                        let current = name.as_ref() == Some(*other);
                        if card(ui, &short(other), current, |ui, rect| picture(ui, usual, rect)) {
                            let right = *other != "madeline";
                            line.speaker = Some(Speaker::new(other, right, &usual.name));
                        }
                    }
                });
            }
        });
        let Some(speaker) = &mut line.speaker else { return };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let faces = portraits.get(&speaker.name).map(Vec::as_slice).unwrap_or_default();
            let shown = readable(&speaker.expression);
            let menu = egui::ComboBox::from_id_source("face").width(width - 60.0).selected_text(shown);
            menu.show_ui(ui, |ui| {
                ui.set_min_width((CARD.x + 4.0) * COLUMNS as f32);
                for row in faces.chunks(COLUMNS) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        for face in row {
                            let current = speaker.expression == face.name;
                            if card(ui, &readable(&face.name), current, |ui, rect| picture(ui, face, rect)) {
                                speaker.expression = face.name.clone();
                            }
                        }
                    });
                }
            });
            let side = if speaker.right { "Right" } else { "Left" };
            let button = ui.add_sized([52.0, 28.0], egui::Button::new(side));
            if button.on_hover_text(t("Side of the box the face is on")).clicked() {
                speaker.right = !speaker.right;
            }
        });
    });
    chosen.changed = line.speaker != before;
    chosen
}

/// A picture with a name under it, in a menu that it closes.
fn card(ui: &mut Ui, name: &str, current: bool, picture: impl FnOnce(&Ui, Rect)) -> bool {
    let (rect, card) = ui.allocate_exact_size(CARD, Sense::click());
    if !ui.is_rect_visible(rect) {
        return false;
    }
    let fill = match (current, card.hovered()) {
        (true, _) => RAISED,
        (false, true) => HOVERED,
        _ => Color32::TRANSPARENT,
    };
    let edge = if current { Stroke::new(1.5, TEXT) } else { Stroke::none() };
    ui.painter().rect(rect, 6.0, fill, edge);
    picture(ui, Rect::from_min_size(rect.min + vec2((CARD.x - PICTURE) / 2.0, 2.0), Vec2::splat(PICTURE)));
    let color = if current || card.hovered() { TEXT } else { TEXT_SECONDARY };
    let mut job = egui::text::LayoutJob::simple(name.to_string(), FontId::proportional(10.0), color, CARD.x);
    job.halign = Align::Center;
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let name = ui.fonts().layout_job(job);
    ui.painter().galley(rect.center_bottom() - vec2(0.0, 17.0), name);
    card.clicked()
}

fn paint(ui: &Ui, texture: &TextureHandle, rect: Rect) {
    let mut mesh = Mesh::with_texture(texture.id());
    mesh.add_rect_with_uv(rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
    ui.painter().add(Shape::mesh(mesh));
}

/// `webcam_theo` is Webcam theo.
fn readable(name: &str) -> String {
    let mut letters = name.chars().map(|c| if c == '_' { ' ' } else { c });
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}

/// The window that makes a character.
pub fn show(editor: &mut CelesteMapEditor, ctx: &egui::Context, mut draft: Box<Draft>) {
    let mut made = None;
    let open = dialog(ctx, "New character", 420.0, |ui| {
        if editor.project().is_none() {
            return needs_mod(editor, ui, "Characters");
        }
        let character = &mut draft.character;
        form::row(ui, "Name", "", |ui| ui.add(field(&mut character.name).hint_text(t("Lou"))));
        form::row(ui, "Voice", "The sound of their words, and the box they are in", |ui| {
            let shown = VOICES[character.voice].1;
            egui::ComboBox::from_id_source("voice").width(132.0).selected_text(shown).show_ui(ui, |ui| {
                for (index, (_, label, _)) in VOICES.iter().enumerate() {
                    ui.selectable_value(&mut character.voice, index, *label);
                }
            });
        });
        ui.add_space(4.0);
        if character.faces.is_empty() {
            ui.label(RichText::new(t("One image per face, square if possible. The first is the usual one")).color(TEXT_MUTED));
        }
        let mut removed = None;
        for (index, face) in character.faces.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(PICTURE), Sense::hover());
                ui.painter().rect_filled(rect, 4.0, RAISED);
                if let Some(picture) = draft.pictures.get(index) {
                    paint(ui, picture, rect);
                }
                if index == 0 {
                    ui.add_sized([232.0, 28.0], egui::Label::new("Normal"));
                } else {
                    ui.add_sized([232.0, 28.0], field(&mut face.name));
                }
                if icon_button(ui, icons::DELETE, "Remove", "").clicked() {
                    removed = Some(index);
                }
            });
        }
        if let Some(index) = removed {
            character.faces.remove(index);
            drop(draft.pictures.remove(index));
        }
        if ui.button(t("Add faces…")).clicked() {
            let picked = rfd::FileDialog::new().add_filter("Image", &["png"]).pick_files().unwrap_or_default();
            for face in read_faces(&picked) {
                let picture = ui.ctx().load_texture("new face", face.image.clone(), TextureFilter::Linear);
                draft.pictures.push(picture);
                character.faces.push(face);
            }
        }
        if !draft.problem.is_empty() {
            ui.label(RichText::new(&draft.problem).color(ACCENT));
        }
        ui.add_space(8.0);
        let ready = !character.name.trim().is_empty() && !character.faces.is_empty();
        if ui.add_enabled(ready, primary_button("Add character")).clicked() {
            match editor.add_character(character) {
                Ok(id) => made = Some(id),
                Err(problem) => draft.problem = problem,
            }
        }
    });
    if let Some(id) = made {
        if let Some(line) = editor.writing.lines.get_mut(draft.line) {
            line.speaker = Some(Speaker::new(&id, true, "normal"));
            editor.writing.changed = true;
            editor.keep_text();
        }
        return;
    }
    if open && editor.dialog.is_none() {
        editor.dialog = Some(Dialog::Character(draft));
    }
}
