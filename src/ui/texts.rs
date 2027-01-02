//! Writing what is said, line by line, with who says it.

use eframe::egui::{self, vec2, Frame, RichText, TextEdit, Ui};

use crate::app::texts::name_of_setting;
use crate::app::workspace::{Dialog, NewProject};
use crate::app::CelesteMapEditor;
use crate::data::portraits::Portraits;
use crate::map::dialog::{Line, Speaker};
use crate::ui::icons;
use crate::ui::theme::{HEADER, TEXT_MUTED};
use crate::ui::widgets::{icon_button, section};

/// Objects that show their text as it is, without anyone speaking.
const WRITTEN: [&str; 3] = ["everest/memorial", "everest/coreMessage", "everest/customCoreMessage"];
const NOBODY: &str = "Nobody";

/// Under the settings of an object that has something to say.
pub fn show(editor: &mut CelesteMapEditor, ui: &mut Ui, item: &serde_json::Value) {
    let Some(setting) = name_of_setting(item) else { return };
    section(ui, "Text", true, |ui| {
        if editor.project().is_none() {
            ui.label(RichText::new("Texts are kept in a mod, and this map is in none").color(TEXT_MUTED));
            if ui.button("Put in a mod…").clicked() {
                editor.dialog = Some(Dialog::NewProject(NewProject { with_map: true, ..Default::default() }));
            }
            return;
        }
        // Some objects pick one of several names, the first is the one written here.
        let key = item[setting].as_str().unwrap_or_default().split(',').next().unwrap_or_default().trim();
        if key.is_empty() {
            if ui.button("Write a text").clicked() {
                editor.name_text(setting);
            }
            return;
        }
        editor.open_text(key);
        let name = item["__name"].as_str().unwrap_or_default();
        let kept = match WRITTEN.contains(&name) {
            true => written(editor, ui),
            false => spoken(editor, ui),
        };
        if kept {
            editor.keep_text();
        }
    });
}

/// A single box. Returns whether it is time to keep the text.
fn written(editor: &mut CelesteMapEditor, ui: &mut Ui) -> bool {
    let lines = &mut editor.writing.lines;
    let mut text = lines.iter().map(|line| line.text.as_str()).collect::<Vec<_>>().join("\n");
    let typed = ui.add(text_box(&mut text).desired_rows(4));
    if typed.changed() {
        *lines = text.split('\n').map(|text| Line { speaker: None, text: text.into() }).collect();
        editor.writing.changed = true;
    }
    typed.lost_focus()
}

fn spoken(editor: &mut CelesteMapEditor, ui: &mut Ui) -> bool {
    let nobody = Portraits::new();
    let portraits = editor.assets.as_ref().map_or(&nobody, |assets| &assets.portraits);
    let writing = &mut editor.writing;
    let (mut left, mut picked, mut removed) = (false, false, None);
    for (index, line) in writing.lines.iter_mut().enumerate() {
        ui.push_id(("line", index), |ui| {
            Frame::none().fill(HEADER).rounding(6.0).inner_margin(8.0).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    picked |= speaker(ui, portraits, line);
                    if icon_button(ui, icons::DELETE, "Remove line", "").clicked() {
                        removed = Some(index);
                    }
                });
                let typed = ui.add(text_box(&mut line.text).desired_rows(2).hint_text("What is said"));
                writing.changed |= typed.changed();
                left |= typed.lost_focus();
            });
        });
    }
    if let Some(index) = removed {
        writing.lines.remove(index);
    }
    if ui.button("Add line").clicked() {
        let speaker = writing.lines.last().and_then(|line| line.speaker.clone());
        writing.lines.push(Line { speaker, text: String::new() });
    }
    writing.changed |= picked || removed.is_some();
    left || picked || removed.is_some()
}

fn text_box(text: &mut String) -> TextEdit<'_> {
    TextEdit::multiline(text).margin(vec2(8.0, 6.0)).desired_width(f32::INFINITY)
}

/// Who speaks, with which face and from which side.
fn speaker(ui: &mut Ui, portraits: &Portraits, line: &mut Line) -> bool {
    let before = line.speaker.clone();
    let name = line.speaker.as_ref().map(|speaker| speaker.name.clone());
    let half = (ui.available_width() - 28.0 - 52.0 - 8.0) / 2.0 - ui.spacing().button_padding.x * 2.0;
    let shown = name.as_deref().map_or(NOBODY.to_string(), readable);
    egui::ComboBox::from_id_source("speaker").width(half).selected_text(shown).show_ui(ui, |ui| {
        if ui.selectable_label(name.is_none(), NOBODY).clicked() {
            line.speaker = None;
        }
        for (other, faces) in portraits {
            if ui.selectable_label(name.as_deref() == Some(other), readable(other)).clicked() {
                let face = faces.iter().find(|face| *face == "normal").or(faces.first());
                let right = other != "madeline";
                line.speaker = Some(Speaker::new(other, right, face.map_or("", String::as_str)));
            }
        }
    });
    if let Some(speaker) = &mut line.speaker {
        let faces = portraits.get(&speaker.name).map(Vec::as_slice).unwrap_or_default();
        let shown = readable(&speaker.expression);
        egui::ComboBox::from_id_source("face").width(half).selected_text(shown).show_ui(ui, |ui| {
            for face in faces {
                ui.selectable_value(&mut speaker.expression, face.clone(), readable(face));
            }
        });
        let side = if speaker.right { "Right" } else { "Left" };
        let button = ui.add_sized([52.0, 28.0], egui::Button::new(side));
        if button.on_hover_text("Side of the box the face is on").clicked() {
            speaker.right = !speaker.right;
        }
    }
    line.speaker != before
}

/// `webcam_theo` is Webcam theo.
fn readable(name: &str) -> String {
    let mut letters = name.chars().map(|c| if c == '_' { ' ' } else { c });
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}
