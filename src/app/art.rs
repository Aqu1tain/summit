//! Images made for the mod being worked on: tilesets and decals, and what they do in the game.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime};

use eframe::egui::{Color32, ColorImage};

use crate::language::say;
use crate::app::catalog::Catalog;
use crate::app::CelesteMapEditor;
use crate::data::art_files::{self, Property, TilesetLine};
use crate::data::celeste_atlas::decode_png;
use crate::map::document::child_or_insert;
use crate::map::items::{Layer, TileLayer};
use crate::project::{file_name, Project};
use crate::ui::tools::Tool;

const IMAGES: &str = "Graphics/Atlases/Gameplay";
const REGISTRY: &str = "DecalRegistry.xml";
/// Letters that maps can use for tiles, the most readable first.
const LETTERS: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz123456789!#$%()+-./:;=?@[]^_`{|}~";
const LOOK_EVERY: f32 = 1.0;

/// A change of colors, from -1 to 1 each, hue being a whole turn of them.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Recolor {
    pub hue: f32,
    pub saturation: f32,
    pub light: f32,
}

/// When the images of the mod were last changed, to show what is drawn in another program.
#[derive(Default)]
pub struct Watch {
    looked: Option<Instant>,
    times: HashMap<PathBuf, SystemTime>,
}

impl CelesteMapEditor {
    /// The map setting that names the file of a layer, and the usual name of that file.
    fn tiles_setting(layer: TileLayer) -> (&'static str, &'static str) {
        match layer {
            TileLayer::Foreground => ("ForegroundTiles", "ForegroundTiles.xml"),
            TileLayer::Background => ("BackgroundTiles", "BackgroundTiles.xml"),
        }
    }

    /// The file describing the tilesets of a layer, by its path in the mod, and what it says.
    /// A map without one of its own gets a copy of the one it uses.
    fn tiles_file(&self, project: &Project, layer: TileLayer) -> io::Result<(String, String)> {
        let (setting, name) = Self::tiles_setting(layer);
        let used = self.map_settings()[setting].as_str().unwrap_or_default().replace('\\', "/");
        if !used.is_empty() && project.folder.join(&used).is_file() {
            let xml = fs::read_to_string(project.folder.join(&used))?;
            return Ok((used, xml));
        }
        let assets = self.assets.as_ref().ok_or_else(|| io::Error::other("The Celeste folder is needed"))?;
        let xml = match used.is_empty() {
            true => fs::read(assets.content_dir.join("Graphics").join(name))?,
            false => assets.mods.read(&used).ok_or_else(|| io::Error::other(say("{} was not found", &[&used])))?,
        };
        let own = format!("Graphics/{}/{name}", project.name());
        let xml = String::from_utf8_lossy(&xml).into_owned();
        // A file left by another map of the mod already has its tilesets.
        let xml = fs::read_to_string(project.folder.join(&own)).unwrap_or(xml);
        Ok((own, xml))
    }

    /// Tilesets with an image in the mod, as the file of the layer describes them.
    pub fn own_tilesets(&self, layer: TileLayer) -> Vec<TilesetLine> {
        let Some(project) = self.project() else { return Vec::new() };
        let Ok((_, xml)) = self.tiles_file(&project, layer) else { return Vec::new() };
        let folder = project.folder.join(IMAGES).join("tilesets");
        let mut lines = art_files::tilesets(&xml);
        lines.retain(|line| folder.join(format!("{}.png", line.path)).is_file());
        lines
    }

    /// Rules to give to a tileset made from another: its own, or those it follows itself.
    pub fn rules_of(&self, layer: TileLayer, id: char) -> char {
        let lines = self.project().and_then(|project| self.tiles_file(&project, layer).ok());
        let lines = lines.map(|(_, xml)| art_files::tilesets(&xml)).unwrap_or_default();
        lines.iter().find(|line| line.id == id).and_then(|line| line.copy).unwrap_or(id)
    }

    /// Writes a tileset in the mod and picks it. `image` is what it looks like.
    pub fn add_tileset(
        &mut self,
        layer: TileLayer,
        name: &str,
        image: &ColorImage,
        line: TilesetLine,
    ) -> Result<char, String> {
        let project = self.project().ok_or("Tilesets are kept in a mod")?;
        let name = file_name(name);
        if name.is_empty() {
            return Err("The tileset needs a name".to_string());
        }
        let (file, xml) = self.tiles_file(&project, layer).map_err(|e| e.to_string())?;
        let used: Vec<char> = art_files::tilesets(&xml).iter().map(|line| line.id).collect();
        let id = LETTERS.chars().find(|letter| !used.contains(letter)).ok_or("There is no letter left for it")?;
        let path = format!("{}/{name}", project.name());
        let picture = project.folder.join(IMAGES).join("tilesets").join(format!("{path}.png"));
        if picture.exists() {
            return Err(say("{} already exists", &[&name]));
        }
        let xml = art_files::with_tileset(&xml, &TilesetLine { id, path, ..line });
        write_png(&picture, image)
            .and_then(|()| write_file(&project.folder.join(&file), &xml))
            .map_err(|e| e.to_string())?;
        self.use_tiles_file(layer, &file);
        self.tile_layer = layer;
        self.set_tile(id);
        if !self.tool.paints_tiles() {
            self.tool = Tool::Brush;
        }
        Ok(id)
    }

    pub fn change_tileset(&mut self, layer: TileLayer, line: &TilesetLine) {
        self.rewrite_tiles(layer, |xml| art_files::with_tileset(xml, line));
    }

    /// Takes a tileset out of the list. Its image stays in the mod.
    pub fn remove_tileset(&mut self, layer: TileLayer, id: char) {
        self.rewrite_tiles(layer, |xml| art_files::without_tileset(xml, id));
        if self.tile() == id {
            self.set_tile(if layer == TileLayer::Foreground { '3' } else { '1' });
        }
    }

    fn rewrite_tiles(&mut self, layer: TileLayer, change: impl FnOnce(&str) -> String) {
        let Some(project) = self.project() else { return };
        let written = self.tiles_file(&project, layer).and_then(|(file, xml)| {
            write_file(&project.folder.join(&file), &change(&xml))?;
            Ok(file)
        });
        match written {
            Ok(file) => self.use_tiles_file(layer, &file),
            Err(problem) => self.error = Some(format!("Tileset not kept: {problem}")),
        }
    }

    fn use_tiles_file(&mut self, layer: TileLayer, file: &str) {
        let (setting, _) = Self::tiles_setting(layer);
        if self.map_settings()[setting] != *file {
            let file = file.to_string();
            self.edit("Use the tilesets of the mod", |document| {
                child_or_insert(document.root_mut(), "meta")[setting] = file.into();
            });
        }
        self.reload_tilesets();
    }

    /// How many cells of the map are made of a tileset.
    pub fn cells_of(&self, layer: TileLayer, id: char) -> usize {
        let rooms = self.map.iter().flat_map(|map| &map.rooms);
        rooms.map(|room| room.tiles(layer).count(id)).sum()
    }

    /// Path of a decal without `decals/` nor its number, when its image is in the mod.
    pub fn own_decal(&self, texture: &str) -> Option<String> {
        let name = texture.trim_end_matches(".png").replace('\\', "/");
        let project = self.project()?;
        let file = project.folder.join(IMAGES).join("decals").join(format!("{name}.png"));
        file.is_file().then(|| name.trim_end_matches(|c: char| c.is_ascii_digit()).to_string())
    }

    /// Copies images in the mod, those that only differ by a number being one that moves.
    /// Returns what maps call the first one.
    pub fn import_decals(&mut self, files: &[PathBuf]) -> Option<String> {
        let names = self.import_images("decals", files);
        self.know_decals(names)
    }

    /// Copies images in a folder of the mod. Returns their paths in the folder of their kind.
    pub(super) fn import_images(&mut self, kind: &str, files: &[PathBuf]) -> Vec<String> {
        let Some(project) = self.project() else {
            self.error = Some("Images are kept in a mod, and this map is in none".to_string());
            return Vec::new();
        };
        let mut names = Vec::new();
        for file in files {
            let Some(image) = read_image(file) else {
                self.error = Some(say("{} is not an image", &[&file.display()]));
                continue;
            };
            let name = file_name(&file.file_stem().unwrap_or_default().to_string_lossy());
            let path = format!("{}/{name}", project.name());
            let target = project.folder.join(IMAGES).join(kind).join(format!("{path}.png"));
            if !name.is_empty() && self.report("Image not kept", write_png(&target, &image)) {
                names.push(path);
            }
        }
        names
    }

    /// Copies a decal of the game or of another mod, all its images with it, to change what it does.
    pub fn copy_decal(&mut self, texture: &str) -> Option<String> {
        let (project, atlas) = (self.project()?, self.assets.as_ref()?.atlas.clone());
        let name = texture.trim_end_matches(".png").replace('\\', "/");
        let base = name.trim_end_matches(|c: char| c.is_ascii_digit());
        let digits = name.len() - base.len();
        let short = file_name(base.rsplit('/').next().unwrap_or(base));
        let frames = (0..).map(|i| if digits == 0 { String::new() } else { format!("{i:0digits$}") });
        let frames = frames.take(if digits == 0 { 1 } else { 200 });
        let mut names = Vec::new();
        for number in frames {
            let Some(image) = atlas.pixels(&format!("decals/{base}{number}")) else { break };
            let path = format!("{}/{short}{number}", project.name());
            let target = project.folder.join(IMAGES).join("decals").join(format!("{path}.png"));
            if !self.report("Decal not copied", write_png(&target, &image)) {
                return None;
            }
            names.push(path);
        }
        self.know_decals(names)
    }

    fn know_decals(&mut self, names: Vec<String>) -> Option<String> {
        let first = names.iter().min().cloned();
        let assets = self.assets.as_ref()?;
        names.iter().for_each(|name| assets.atlas.forget(&format!("decals/{name}")));
        // Only the first image of those that move is listed.
        let listed = names.into_iter().filter(|name| {
            let number = name.len() - name.trim_end_matches(|c: char| c.is_ascii_digit()).len();
            number < 2 || name[name.len() - number..].bytes().all(|digit| digit == b'0')
        });
        assets.atlas.know_decals(listed);
        self.catalog = Catalog::load(assets);
        first
    }

    pub fn decal_properties(&self, path: &str) -> Vec<Property> {
        let file = self.project().map(|project| project.folder.join(REGISTRY));
        let xml = file.and_then(|file| fs::read_to_string(file).ok()).unwrap_or_default();
        art_files::decal(&xml, path)
    }

    pub fn change_decal(&mut self, path: &str, properties: &[Property]) {
        let Some(project) = self.project() else { return };
        let file = project.folder.join(REGISTRY);
        let written = match fs::read_to_string(&file) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            xml => write_file(&file, &art_files::with_decal(&xml.unwrap_or_default(), path, properties)),
        };
        self.report("Decal not changed", written);
    }

    /// Shows again the images of the mod that were drawn over in another program.
    pub fn watch_images(&mut self) -> bool {
        let Some(project) = self.project() else { return false };
        if self.watch.looked.is_some_and(|looked| looked.elapsed().as_secs_f32() < LOOK_EVERY) {
            return !self.watch.times.is_empty();
        }
        self.watch.looked = Some(Instant::now());
        let root = project.folder.join(IMAGES);
        let mut changed = false;
        for folder in ["tilesets", "decals", "bgs"] {
            let images = fs::read_dir(root.join(folder).join(project.name())).into_iter().flatten().flatten();
            for image in images {
                let Ok(time) = image.metadata().and_then(|data| data.modified()) else { continue };
                let before = self.watch.times.insert(image.path(), time);
                if before.is_none_or(|before| before == time) {
                    continue;
                }
                let path = image.path().with_extension("");
                let path = path.strip_prefix(&root).unwrap_or(&path).to_string_lossy().replace('\\', "/");
                self.assets.iter().for_each(|assets| assets.atlas.forget(&path));
                changed = true;
            }
        }
        if let Some(assets) = self.assets.as_ref().filter(|_| changed) {
            self.catalog.forget_previews();
            if let Some(map) = &mut self.map {
                map.reload_assets(Some(assets));
            }
        }
        !self.watch.times.is_empty()
    }

    /// Opens an image of the mod in the program that usually does.
    pub fn open_image(&mut self, kind: &str, path: &str) {
        let Some(project) = self.project() else { return };
        let file = project.folder.join(IMAGES).join(kind).join(format!("{path}.png"));
        self.report("Image not opened", open_outside(&file));
    }

    /// Puts a decal just brought in the mod in hand.
    pub fn place_decal(&mut self, name: &str) {
        let layer = if self.library_layer == Layer::BgDecals { Layer::BgDecals } else { Layer::FgDecals };
        if let Some(index) = self.catalog.named(layer, name) {
            self.library_layer = layer;
            self.place_entry(index);
        }
    }
}

pub(super) fn read_image(file: &Path) -> Option<ColorImage> {
    decode_png(&fs::read(file).ok()?)
}

fn open_outside(file: &Path) -> io::Result<()> {
    let mut command = if cfg!(target_os = "macos") {
        std::process::Command::new("open")
    } else if cfg!(target_os = "windows") {
        std::process::Command::new("explorer")
    } else {
        std::process::Command::new("xdg-open")
    };
    command.arg(file).spawn().map(drop)
}

pub(super) fn write_file(path: &Path, content: &str) -> io::Result<()> {
    fs::create_dir_all(path.parent().unwrap_or(path))?;
    let draft = path.with_extension("xml.tmp");
    fs::write(&draft, content)?;
    fs::rename(draft, path)
}

pub(super) fn write_png(path: &Path, image: &ColorImage) -> io::Result<()> {
    fs::create_dir_all(path.parent().unwrap_or(path))?;
    let bytes: Vec<u8> = image.pixels.iter().flat_map(|pixel| pixel.to_srgba_unmultiplied()).collect();
    let [width, height] = image.size.map(|side| side as u32);
    image::save_buffer(path, &bytes, width, height, image::ColorType::Rgba8).map_err(io::Error::other)
}

impl Recolor {
    pub fn apply(self, image: &ColorImage) -> ColorImage {
        if self == Self::default() {
            return image.clone();
        }
        let pixels = image.pixels.iter().map(|pixel| self.color(*pixel)).collect();
        ColorImage { size: image.size, pixels }
    }

    fn color(self, color: Color32) -> Color32 {
        let [r, g, b, alpha] = color.to_srgba_unmultiplied();
        let [r, g, b] = [r, g, b].map(|channel| f32::from(channel) / 255.0);
        let (most, least) = (r.max(g).max(b), r.min(g).min(b));
        let spread = most - least;
        let hue = match most {
            _ if spread == 0.0 => 0.0,
            m if m == r => ((g - b) / spread).rem_euclid(6.0),
            m if m == g => (b - r) / spread + 2.0,
            _ => (r - g) / spread + 4.0,
        };
        let hue = (hue / 6.0 + self.hue).rem_euclid(1.0) * 6.0;
        let saturation = if most == 0.0 { 0.0 } else { spread / most };
        let saturation = (saturation * (1.0 + self.saturation)).clamp(0.0, 1.0);
        // Darker goes to black, lighter to white, neither being reached at once.
        let value = if self.light < 0.0 { most * (1.0 + self.light) } else { most + (1.0 - most) * self.light };
        let channel = |n: f32| {
            let k = (n + hue) % 6.0;
            let level = value - value * saturation * k.min(4.0 - k).clamp(0.0, 1.0);
            (level * 255.0).round() as u8
        };
        Color32::from_rgba_unmultiplied(channel(5.0), channel(3.0), channel(1.0), alpha)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_turn_fade_and_get_darker() {
        let red = Color32::from_rgb(200, 40, 40);
        let turned = Recolor { hue: 1.0 / 3.0, ..Default::default() }.color(red);
        assert_eq!(turned, Color32::from_rgb(40, 200, 40));
        let grey = Recolor { saturation: -1.0, ..Default::default() }.color(red);
        assert_eq!(grey, Color32::from_rgb(200, 200, 200));
        let dark = Recolor { light: -0.5, ..Default::default() }.color(red);
        assert_eq!(dark, Color32::from_rgb(100, 20, 20));
        assert_eq!(Recolor::default().color(red), red);
        assert_eq!(Recolor { hue: 0.2, ..Default::default() }.color(Color32::TRANSPARENT).a(), 0);
    }

    #[test]
    fn letters_for_tiles_are_all_different_and_never_air() {
        let mut letters: Vec<char> = LETTERS.chars().collect();
        letters.sort();
        letters.dedup();
        assert_eq!(letters.len(), LETTERS.len());
        assert!(!LETTERS.contains(['0', '*', ',', '<', '&', '"']));
    }
}
