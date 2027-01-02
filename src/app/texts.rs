//! What triggers and characters say, kept in the mod next to the map.

use std::fs;
use std::io;
use std::path::PathBuf;

use serde_json::Value;

use crate::app::CelesteMapEditor;
use crate::map::dialog::{self, Line};

/// Settings that name a text, by what plugins call them.
const NAMES: [&str; 4] = ["dialogId", "dialog_id", "dialogID", "dialog"];

/// The text being written, and the file it goes in.
#[derive(Default)]
pub struct Writing {
    file: PathBuf,
    pub key: String,
    pub lines: Vec<Line>,
    pub changed: bool,
}

/// The setting of an object that names its text.
pub fn name_of_setting(item: &Value) -> Option<&'static str> {
    NAMES.into_iter().find(|name| item[*name].is_string())
}

impl CelesteMapEditor {
    fn text_file(&self) -> Option<PathBuf> {
        Some(self.project()?.folder.join("Dialog").join("English.txt"))
    }

    /// Reads a text to change it. Returns whether there is a mod to keep it in.
    pub fn open_text(&mut self, key: &str) -> bool {
        let Some(file) = self.text_file() else { return false };
        if self.writing.key == key && self.writing.file == file {
            return true;
        }
        self.keep_text();
        let content = fs::read_to_string(&file).unwrap_or_default();
        let lines = dialog::read(&content, key).unwrap_or_default();
        self.writing = Writing { file, key: key.to_string(), lines, changed: false };
        true
    }

    /// Writes the text in the mod, where the game finds it even during a test.
    pub fn keep_text(&mut self) {
        if !std::mem::take(&mut self.writing.changed) {
            return;
        }
        let Writing { file, key, lines, .. } = &self.writing;
        let write = || -> io::Result<()> {
            let content = match fs::read_to_string(file) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                content => content.unwrap_or_default(),
            };
            fs::create_dir_all(file.parent().unwrap_or(file))?;
            let draft = file.with_extension("txt.tmp");
            fs::write(&draft, dialog::write(&content, key, lines))?;
            fs::rename(draft, file)
        };
        let written = write();
        if written.is_err() {
            self.report("Text not kept", written);
        }
    }

    /// A name for the text of the selected object, out of the room it is in.
    pub fn name_text(&mut self, setting: &str) {
        let Some(file) = self.text_file() else { return };
        let Some((map, room)) = self.map.as_ref().zip(self.current_room()) else { return };
        let content = fs::read_to_string(file).unwrap_or_default();
        let key = dialog::new_key(&content, &map.name(), &room.name);
        self.set_attribute(setting, key.clone().into());
        self.open_text(&key);
        self.writing.lines.push(Line::default());
    }
}
