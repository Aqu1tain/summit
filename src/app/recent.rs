//! Maps opened lately, latest first.

use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

use eframe::egui::{self, ColorImage, TextureFilter, TextureHandle};
use serde::{Deserialize, Serialize};

const KEPT: usize = 12;

#[derive(Serialize, Deserialize)]
struct Entry {
    map: PathBuf,
    /// Room that was being worked on.
    room: Option<String>,
}

#[derive(Default)]
pub struct Recent {
    maps: Vec<Entry>,
    file: Option<PathBuf>,
    /// Pictures of the maps, `None` for those that have no picture.
    pictures: HashMap<PathBuf, Option<TextureHandle>>,
}

impl Recent {
    pub fn load(file: PathBuf) -> Self {
        let maps = fs::read_to_string(&file).ok().and_then(|json| serde_json::from_str(&json).ok());
        let mut maps: Vec<Entry> = maps.unwrap_or_default();
        maps.retain(|entry| entry.map.is_file());
        Self { maps, file: Some(file), pictures: HashMap::new() }
    }

    pub fn maps(&self) -> impl Iterator<Item = &PathBuf> {
        self.maps.iter().map(|entry| &entry.map)
    }

    pub fn room_of(&self, map: &Path) -> Option<&str> {
        self.maps.iter().find(|entry| entry.map == map)?.room.as_deref()
    }

    /// Where the picture of a map goes, next to the list.
    pub fn picture(&self, map: &Path) -> Option<PathBuf> {
        let mut hasher = DefaultHasher::new();
        map.hash(&mut hasher);
        let folder = self.file.as_ref()?.with_file_name("previews");
        fs::create_dir_all(&folder).ok()?;
        Some(folder.join(format!("{:016x}.png", hasher.finish())))
    }

    pub fn show_picture(&mut self, map: &Path, ctx: &egui::Context) -> Option<TextureHandle> {
        let path = self.picture(map)?;
        let load = |path: &PathBuf| {
            let pixels = image::open(path).ok()?.to_rgba8();
            let size = [pixels.width() as usize, pixels.height() as usize];
            let pixels = ColorImage::from_rgba_unmultiplied(size, pixels.as_raw());
            Some(ctx.load_texture("preview", pixels, TextureFilter::Linear))
        };
        self.pictures.entry(path).or_insert_with_key(load).clone()
    }

    pub fn forget_picture(&mut self, picture: &Path) {
        self.pictures.remove(picture);
    }

    /// Puts a map first, with the room to come back to when there is one.
    pub fn add(&mut self, map: &Path, room: Option<&str>) {
        let room = room.or_else(|| self.room_of(map)).map(String::from);
        self.maps.retain(|entry| entry.map != map);
        self.maps.insert(0, Entry { map: map.to_path_buf(), room });
        self.maps.truncate(KEPT);
        let Some(file) = &self.file else { return };
        let written = serde_json::to_string_pretty(&self.maps).map(|json| fs::write(file, json));
        if !matches!(written, Ok(Ok(()))) {
            log::warn!("Recent maps were not kept");
        }
    }
}

/// Name of a map and the folder it is in, to tell two of them apart.
pub fn labels(map: &Path) -> (String, String) {
    let text = |part: Option<&std::ffi::OsStr>| part.unwrap_or_default().to_string_lossy().into_owned();
    let folder = map.parent().map(|folder| {
        let is_game = folder.ends_with("Content/Maps");
        if is_game { "Celeste".to_string() } else { text(folder.file_name()) }
    });
    (text(map.file_stem()), folder.unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_map_comes_first_and_only_once() {
        let folder = std::env::temp_dir().join(format!("summit-recent-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let map = |name: &str| {
            let path = folder.join(name);
            fs::write(&path, "").unwrap();
            path
        };
        let (a, b) = (map("a.bin"), map("b.bin"));
        let mut recent = Recent::load(folder.join("recent.json"));
        recent.add(&a, Some("b-04"));
        recent.add(&b, None);
        recent.add(&a, None);
        recent.add(&folder.join("gone.bin"), None);
        let again = Recent::load(folder.join("recent.json"));
        assert_eq!(again.maps().collect::<Vec<_>>(), [&a, &b]);
        assert_eq!((again.room_of(&a), again.room_of(&b)), (Some("b-04"), None));
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn maps_of_the_game_are_told_apart() {
        let map = Path::new("/Celeste/Content/Maps/1-ForsakenCity.bin");
        assert_eq!(labels(map), ("1-ForsakenCity".into(), "Celeste".into()));
        assert_eq!(labels(Path::new("/Mods/Forest/a.bin")), ("a".into(), "Forest".into()));
    }
}
