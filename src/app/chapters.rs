//! The mod around the map: its chapters with their sides, names and images.

use std::io;
use std::path::{Path, PathBuf};

use eframe::egui;
use serde_json::{json, Value};

use crate::app::art::{read_image, write_png};
use crate::app::CelesteMapEditor;
use crate::language::{self, LANGUAGES};
use crate::map::chapters::Side;
use crate::map::dialog;
use crate::map::document::{child, child_mut, children};
use crate::map::file::{read_map, write_map};
use crate::project::{Chapter, ENGLISH};
use crate::ui::theme;

pub const CHECKPOINT: &str = "checkpoint";

impl CelesteMapEditor {
    /// The language that the texts of the mod are written in now, as the game names its file.
    pub fn text_language(&self) -> &'static str {
        LANGUAGES[self.texts_in].name
    }

    pub fn write_texts_in(&mut self, language: usize, ctx: &egui::Context) {
        self.keep_text();
        self.texts_in = language;
        self.writing = Default::default();
        self.use_fonts(ctx);
    }

    /// Letters of the interface, and of the texts being written.
    pub fn use_fonts(&self, ctx: &egui::Context) {
        theme::use_fonts(ctx, &[language::current().id, LANGUAGES[self.texts_in].id]);
    }

    pub fn chapters(&self) -> Vec<Chapter> {
        let Some((project, map)) = self.project().zip(self.map.as_ref()) else { return Vec::new() };
        project.chapters(&map.path)
    }

    /// The chapter of the open map.
    pub fn own_chapter(&self) -> Option<Chapter> {
        let map = &self.map.as_ref()?.path;
        self.chapters().into_iter().find(|chapter| chapter.sides.iter().any(|(_, path)| path == map))
    }

    /// What the mod calls something in the language being written, if it does.
    pub fn name_in_mod(&self, key: &str) -> Option<String> {
        self.name_in(key, self.text_language())
    }

    pub fn english_name(&self, key: &str) -> Option<String> {
        self.name_in(key, ENGLISH)
    }

    fn name_in(&self, key: &str, language: &str) -> Option<String> {
        dialog::read_name(&self.project()?.texts(language).ok()?, key)
    }

    pub fn set_name_in_mod(&mut self, key: &str, name: &str) {
        let Some(project) = self.project() else { return };
        let language = self.text_language();
        let written = project
            .texts(language)
            .and_then(|content| project.write_texts(language, &dialog::write_name(&content, key, name)));
        self.report("Text not kept", written);
    }

    /// Checkpoints are named after their room, so a room that changes name takes theirs along.
    /// The old name stays for when this is undone.
    pub(super) fn carry_name_of_checkpoint(&mut self, new: &str) {
        let Some(room) = self.current_room() else { return };
        let entities = children(child(&room.level, "entities"));
        if new.is_empty() || !entities.iter().any(|entity| entity["__name"] == CHECKPOINT) {
            return;
        }
        let old = room.name.clone();
        let Some((project, chapter)) = self.project().zip(self.own_chapter()) else { return };
        let (old, new) = (chapter.checkpoint_key(&old), chapter.checkpoint_key(new));
        for language in &LANGUAGES {
            let Ok(content) = project.texts(language.name) else { continue };
            let Some(name) = dialog::read_name(&content, &old) else { continue };
            let written = project.write_texts(language.name, &dialog::write_name(&content, &new, &name));
            self.report("Text not kept", written);
        }
    }

    pub fn set_version(&mut self, version: &str) {
        let Some(project) = self.project() else { return };
        self.report("Version not changed", project.set_version(version.trim()));
    }

    pub fn add_chapter(&mut self, title: &str) -> bool {
        let Some((project, map)) = self.project().zip(self.map.as_ref()) else { return false };
        let added = project.add_chapter(&map.path, title.trim()).map(drop);
        self.report("Chapter not added", added)
    }

    pub fn add_side(&mut self, chapter: &Chapter, side: Side) -> bool {
        let Some(project) = self.project() else { return false };
        // The side takes after what is on screen, not after the last save.
        let is_open = self.map.as_ref().is_some_and(|map| Some(&map.path) == chapter.sides.first().map(|(_, path)| path));
        if is_open && self.has_unsaved_changes() && !self.save() {
            return false;
        }
        self.report("Chapter not added", project.add_side(chapter, side).map(drop))
    }

    /// Copies an image where the game looks for the one of the chapter.
    pub fn set_icon(&mut self, chapter: &Chapter, image: &Path) -> bool {
        let Some(project) = self.project() else { return false };
        let Some(pixels) = read_image(image) else {
            self.error = Some(language::say("{} is not an image", &[&image.display()]));
            return false;
        };
        let kept = write_png(&project.icon_file(chapter), &pixels).and_then(|()| self.use_own_icon(chapter));
        self.report("Image not kept", kept)
    }

    /// A map that names an image would keep showing it.
    fn use_own_icon(&mut self, chapter: &Chapter) -> io::Result<()> {
        let Some((_, path)) = chapter.sides.first() else { return Ok(()) };
        if self.map.as_ref().is_some_and(|map| map.path == *path) {
            if !self.map_settings()["Icon"].as_str().unwrap_or_default().is_empty() {
                self.edit("Change map settings", |document| leave_icon(document.root_mut()));
            }
            return Ok(());
        }
        let mut map = read_map(path)?;
        if leave_icon(&mut map) { write_map(&map, path) } else { Ok(()) }
    }

    /// Copies images in the mod. Returns what maps call them.
    pub fn import_backgrounds(&mut self, files: &[PathBuf]) -> Vec<String> {
        let names = self.import_images("bgs", files);
        let paths: Vec<String> = names.into_iter().map(|name| format!("bgs/{name}")).collect();
        if let Some(assets) = &self.assets {
            paths.iter().for_each(|path| assets.atlas.forget(path));
            assets.atlas.know_backgrounds(paths.iter().cloned());
        }
        paths
    }
}

/// Returns whether the map named an image.
fn leave_icon(root: &mut Value) -> bool {
    let Some(meta) = child_mut(root, "meta") else { return false };
    let named = !meta["Icon"].as_str().unwrap_or_default().is_empty();
    if named {
        meta["Icon"] = json!("");
    }
    named
}
