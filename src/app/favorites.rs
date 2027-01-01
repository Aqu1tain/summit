use std::fs;
use std::io;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::data::assets::config_dir;

pub const SLOTS: usize = 9;

/// Objects kept under the number keys, with their settings.
#[derive(Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Favorites(Vec<Option<Favorite>>);

#[derive(Clone, Serialize, Deserialize)]
pub struct Favorite {
    pub name: String,
    pub layer: String,
    pub item: Value,
}

impl Favorites {
    pub fn load() -> Self {
        file()
            .and_then(|path| fs::read_to_string(path).ok())
            .and_then(|json| serde_json::from_str(&json).ok())
            .unwrap_or_default()
    }

    pub fn get(&self, slot: usize) -> Option<&Favorite> {
        self.0.get(slot)?.as_ref()
    }

    pub fn set(&mut self, slot: usize, favorite: Option<Favorite>) -> io::Result<()> {
        self.0.resize(SLOTS, None);
        self.0[slot] = favorite;
        let Some(path) = file() else { return Ok(()) };
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::write(path, serde_json::to_string_pretty(self)?)
    }
}

fn file() -> Option<PathBuf> {
    Some(config_dir()?.join("favorites.json"))
}
