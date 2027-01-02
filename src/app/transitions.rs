//! How the screen goes black and comes back, for the whole map.

use std::fs;
use std::io;
use std::path::PathBuf;

use crate::app::CelesteMapEditor;
use crate::map::document::child_or_insert;
use crate::map::transitions::{decode, encode, Design, Image};

const MADE_HERE: &str = "MaxHelpingHand/CustomWipe:";
const FOLDER: &str = "MaxHelpingHandWipes";
const HELPER: &str = "MaxHelpingHand";

/// A transition of the mod, with the design it came from when it was made here.
pub struct Made {
    pub name: String,
    pub images: Vec<Image>,
    pub design: Option<Design>,
}

impl CelesteMapEditor {
    pub fn transition(&self) -> String {
        self.map_settings()["Wipe"].as_str().unwrap_or_default().to_string()
    }

    pub fn choose_transition(&mut self, value: &str) {
        let wipe = value.to_string();
        self.edit("Change transition", |document| {
            child_or_insert(document.root_mut(), "meta")["Wipe"] = wipe.into();
        });
    }

    /// What the map calls a transition made here.
    pub fn made_transition(&self, name: &str) -> Option<String> {
        Some(format!("{MADE_HERE}{}/{name}", self.project()?.name()))
    }

    pub fn can_make_transitions(&self) -> Result<(), &'static str> {
        if self.project().is_none() {
            return Err("New transitions are kept in a mod, and this map is in none");
        }
        let installed = self.assets.as_ref().and_then(|assets| assets.mods.module(HELPER)).is_some();
        installed.then_some(()).ok_or("New transitions need Maddie's Helping Hand, install it with Olympus")
    }

    /// Named after the mod too, as all mods share the same folder in the game.
    fn transitions_folder(&self) -> Option<PathBuf> {
        let project = self.project()?;
        Some(project.folder.join(FOLDER).join(project.name()))
    }

    pub fn made_transitions(&self) -> Vec<Made> {
        let folders = self.transitions_folder().and_then(|folder| fs::read_dir(folder).ok());
        let read = |folder: PathBuf| {
            let images = decode(&fs::read(folder.join("wipe-out.bin")).ok()?)?;
            let design = fs::read_to_string(folder.join("design.json")).ok();
            let design = design.and_then(|json| serde_json::from_str(&json).ok());
            Some(Made { name: folder.file_name()?.to_string_lossy().into_owned(), images, design })
        };
        let folders = folders.into_iter().flatten().flatten();
        let mut made: Vec<Made> = folders.filter_map(|folder| read(folder.path())).collect();
        made.sort_by(|a, b| a.name.cmp(&b.name));
        made
    }

    /// Writes a transition in the mod and uses it for the map.
    pub fn keep_transition(&mut self, name: &str, design: &Design) -> bool {
        let Some((folder, project)) = self.transitions_folder().zip(self.project()) else { return false };
        let name: String = name.trim().chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect();
        let write = || -> io::Result<()> {
            let folder = folder.join(&name);
            fs::create_dir_all(&folder)?;
            let mut images = design.closing();
            fs::write(folder.join("wipe-out.bin"), encode(&images))?;
            images.reverse();
            fs::write(folder.join("wipe-in.bin"), encode(&images))?;
            fs::write(folder.join("design.json"), serde_json::to_string_pretty(design)?)?;
            if !project.missing_dependencies(&[HELPER.to_string()]).is_empty() {
                let module = self.assets.as_ref().and_then(|assets| assets.mods.module(HELPER));
                let version = module.map_or("1.0.0", |module| module.version.as_str());
                project.add_dependency(HELPER, version)?;
            }
            Ok(())
        };
        let written = write();
        if !self.report("Transition not kept", written) {
            return false;
        }
        if let Some(value) = self.made_transition(&name) {
            self.choose_transition(&value);
        }
        true
    }
}
