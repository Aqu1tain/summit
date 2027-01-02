//! Writing what is said, line by line, with who says it.

use eframe::egui::{vec2, Frame, RichText, TextEdit, Ui};

use crate::language::t;
use crate::app::chapters::CHECKPOINT;
use crate::app::characters;
use crate::app::texts::name_of_setting;
use crate::app::workspace::{Dialog, NewProject};
use crate::app::CelesteMapEditor;
use crate::map::dialog::Line;
use crate::ui::{chapters, faces, form, icons, tilesets};
use crate::ui::theme::{HEADER, TEXT_MUTED};
use crate::ui::widgets::{field, icon_button, section};

/// Objects that show their text as it is, without anyone speaking.
const WRITTEN: [&str; 3] = ["everest/memorial", "everest/coreMessage", "everest/customCoreMessage"];

/// Under the settings of an object that has something to say.
pub fn show(editor: &mut CelesteMapEditor, ui: &mut Ui, item: &serde_json::Value) {
    if item["__name"] == CHECKPOINT {
        checkpoint(editor, ui);
        return;
    }
    let Some(setting) = name_of_setting(item) else { return };
    section(ui, "Text", true, |ui| {
        if editor.project().is_none() {
            ui.label(RichText::new(t("Texts are kept in a mod, and this map is in none")).color(TEXT_MUTED));
            if ui.button(t("Put in a mod…")).clicked() {
                editor.dialog = Some(Dialog::NewProject(NewProject { with_map: true, ..Default::default() }));
            }
            return;
        }
        // Some objects pick one of several names, the first is the one written here.
        let key = item[setting].as_str().unwrap_or_default().split(',').next().unwrap_or_default().trim();
        if key.is_empty() {
            if ui.button(t("Write a text")).clicked() {
                editor.name_text(setting);
            }
            return;
        }
        editor.open_text(key);
        chapters::language(editor, ui);
        editor.open_text(key);
        if editor.writing.untranslated {
            ui.label(RichText::new(t("In English until you change it")).color(TEXT_MUTED));
        }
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

/// The name players see on the card of the chapter, kept with the texts of the mod.
fn checkpoint(editor: &mut CelesteMapEditor, ui: &mut Ui) {
    let Some(chapter) = editor.own_chapter() else {
        tilesets::needs_mod(editor, ui, "Names of checkpoints");
        return;
    };
    let Some(key) = editor.current_room().map(|room| chapter.checkpoint_key(&room.name)) else { return };
    let mut name = editor.name_in_mod(&key).unwrap_or_default();
    let english = editor.english_name(&key).unwrap_or_else(|| t("Unnamed").to_string());
    form::row(ui, "Name", "Shown when choosing where to start the chapter", |ui| {
        if ui.add(field(&mut name).hint_text(english)).changed() {
            editor.set_name_in_mod(&key, &name);
        }
    });
    chapters::language(editor, ui);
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
    let own = editor.project().map(|project| characters::prefix(&project.name())).unwrap_or_default();
    let writing = &mut editor.writing;
    let (mut left, mut picked, mut removed, mut newcomer) = (false, false, None, None);
    for (index, line) in writing.lines.iter_mut().enumerate() {
        ui.push_id(("line", index), |ui| {
            Frame::none().fill(HEADER).rounding(6.0).inner_margin(8.0).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let delete = 32.0;
                    let size = vec2(ui.available_width() - delete, 60.0);
                    let chosen = ui.allocate_ui(size, |ui| {
                        ui.horizontal(|ui| faces::speaker(ui, editor.assets.as_mut(), &own, line)).inner
                    });
                    picked |= chosen.inner.changed;
                    if chosen.inner.adds_character {
                        newcomer = Some(index);
                    }
                    if icon_button(ui, icons::DELETE, "Remove line", "").clicked() {
                        removed = Some(index);
                    }
                });
                let typed = ui.add(text_box(&mut line.text).desired_rows(2).hint_text(t("What is said")));
                writing.changed |= typed.changed();
                left |= typed.lost_focus();
            });
        });
    }
    if let Some(index) = removed {
        writing.lines.remove(index);
    }
    if ui.button(t("Add line")).clicked() {
        let speaker = writing.lines.last().and_then(|line| line.speaker.clone());
        writing.lines.push(Line { speaker, text: String::new() });
    }
    writing.changed |= picked || removed.is_some();
    if let Some(line) = newcomer {
        editor.dialog = Some(Dialog::Character(Box::new(faces::Draft::new(line))));
    }
    left || picked || removed.is_some()
}

fn text_box(text: &mut String) -> TextEdit<'_> {
    TextEdit::multiline(text).margin(vec2(8.0, 6.0)).desired_width(f32::INFINITY)
}
