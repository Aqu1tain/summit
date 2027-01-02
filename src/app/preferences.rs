//! What stays the same from a session to the next.

use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::app::layout::Layout;
use crate::app::ViewOptions;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub view: ViewOptions,
    /// Scrolling moves the view and pinching zooms, which suits trackpads.
    pub scroll_moves: bool,
    pub drops_change_room: bool,
    pub layout: Layout,
    /// Only what most maps need is on display.
    pub simple: bool,
    /// Chosen in Summit, the one of the game otherwise.
    pub language: Option<String>,
    pub placed: Vec<(String, String)>,
}

#[derive(Default)]
pub struct Kept {
    file: Option<PathBuf>,
    last: Preferences,
}

impl Kept {
    pub fn load(file: PathBuf) -> (Self, Preferences) {
        let read = fs::read_to_string(&file).ok().and_then(|json| serde_json::from_str(&json).ok());
        // Those who never opened Summit start with less in front of them.
        let newcomer = || Preferences { simple: !file.exists(), ..Default::default() };
        let preferences: Preferences = read.unwrap_or_else(newcomer);
        (Self { file: Some(file), last: preferences.clone() }, preferences)
    }

    /// Writes the preferences when they are no longer the ones kept.
    pub fn update(&mut self, now: &Preferences) {
        let Some(file) = self.file.as_ref().filter(|_| self.last != *now) else { return };
        self.last = now.clone();
        let written = serde_json::to_string_pretty(now).map(|json| fs::write(file, json));
        if !matches!(written, Ok(Ok(()))) {
            log::warn!("Preferences were not kept");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preferences_come_back_and_unknown_ones_are_ignored() {
        let folder = std::env::temp_dir().join(format!("summit-preferences-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let file = folder.join("preferences.json");
        let (mut kept, mut preferences) = Kept::load(file.clone());
        assert!(preferences.simple, "newcomers see less");
        preferences.view.grid = false;
        preferences.scroll_moves = true;
        kept.update(&preferences);
        assert_eq!(Kept::load(file.clone()).1, preferences);

        fs::write(&file, r#"{ "later": 1, "view": { "grid": false } }"#).unwrap();
        let read = Kept::load(file).1;
        assert!(!read.view.grid && read.view.entities && !read.simple);
        fs::remove_dir_all(folder).unwrap();
    }
}
