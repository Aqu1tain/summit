use std::fs;
use std::io;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const SLOTS: usize = 9;

/// Objects kept under the number keys, with their settings.
#[derive(Default)]
pub struct Favorites {
    slots: Vec<Option<Favorite>>,
    /// Where they are kept, if anywhere.
    file: Option<PathBuf>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Favorite {
    pub name: String,
    pub layer: String,
    pub item: Value,
}

impl Favorites {
    pub fn load(file: PathBuf) -> Self {
        let slots = fs::read_to_string(&file).ok().and_then(|json| serde_json::from_str(&json).ok());
        Self { slots: slots.unwrap_or_default(), file: Some(file) }
    }

    pub fn get(&self, slot: usize) -> Option<&Favorite> {
        self.slots.get(slot)?.as_ref()
    }

    pub fn set(&mut self, slot: usize, favorite: Option<Favorite>) -> io::Result<()> {
        self.slots.resize(SLOTS, None);
        self.slots[slot] = favorite;
        let Some(file) = &self.file else { return Ok(()) };
        if let Some(folder) = file.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::write(file, serde_json::to_string_pretty(&self.slots)?)
    }
}
