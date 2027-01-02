//! What triggers and characters say, kept in the mod next to the map.

use std::path::PathBuf;

use serde_json::Value;

use crate::app::CelesteMapEditor;
use crate::map::dialog::{self, Line};
use crate::project::{read_texts, write_texts, ENGLISH};

/// Settings that name a text, by what plugins call them.
const NAMES: [&str; 4] = ["dialogId", "dialog_id", "dialogID", "dialog"];

/// The text being written, and the file it goes in.
#[derive(Default)]
pub struct Writing {
    file: PathBuf,
    pub key: String,
    pub lines: Vec<Line>,
    pub changed: bool,
    /// What is shown comes from the English file, as the language being written lacks it.
    pub untranslated: bool,
}

/// The setting of an object that names its text.
pub fn name_of_setting(item: &Value) -> Option<&'static str> {
    NAMES.into_iter().find(|name| item[*name].is_string())
}

impl CelesteMapEditor {
    /// Reads a text to change it. Returns whether there is a mod to keep it in.
    pub fn open_text(&mut self, key: &str) -> bool {
        let Some(project) = self.project() else { return false };
        let file = project.texts_file(self.text_language());
        if self.writing.key == key && self.writing.file == file {
            return true;
        }
        self.keep_text();
        let lines_in = |language: &str| dialog::read(&project.texts(language).unwrap_or_default(), key);
        let own = lines_in(self.text_language());
        let untranslated = own.is_none() && self.text_language() != ENGLISH;
        // A translation starts from the English text, with who says what.
        let lines = own.or_else(|| lines_in(ENGLISH)).unwrap_or_default();
        self.writing = Writing { file, key: key.to_string(), lines, changed: false, untranslated };
        true
    }

    /// Writes the text in the mod, where the game finds it even during a test.
    pub fn keep_text(&mut self) {
        if !std::mem::take(&mut self.writing.changed) {
            return;
        }
        self.writing.untranslated = false;
        let Writing { file, key, lines, .. } = &self.writing;
        let written = read_texts(file).and_then(|content| write_texts(file, &dialog::write(&content, key, lines)));
        if written.is_err() {
            self.report("Text not kept", written);
        }
    }

    /// A name for the text of the selected object, out of the room it is in.
    pub fn name_text(&mut self, setting: &str) {
        let Some(project) = self.project() else { return };
        // The game falls back on English, which cannot lack a text.
        let file = project.texts_file(ENGLISH);
        let Some((map, room)) = self.map.as_ref().zip(self.current_room()) else { return };
        let content = read_texts(&file).unwrap_or_default();
        let key = dialog::new_key(&content, &map.name(), &room.name);
        self.set_attribute(setting, key.clone().into());
        self.open_text(&key);
        self.writing.lines.push(Line::default());
    }
}
