use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use eframe::egui;
use log::warn;
use serde_json::Value;

use crate::data::animations::{self, Loops, TileSprites};
use crate::data::celeste_atlas::Atlas;
use crate::data::mods::Mods;
use crate::data::portraits::{portraits, FaceImages, Portraits};
use crate::data::tile_xml::{load_tilesets, parse_tilesets, Tilesets};
use crate::map::chapters::{list_chapters, Chapter};
use crate::map::document::child;
use crate::plugins::{Plugins, TilesetNames};

const CONTENT_LOCATIONS: [&str; 6] = [
    "",
    "Content",
    "Contents/MacOS/Content",
    "Contents/Resources/Content",
    "Celeste.app/Contents/MacOS/Content",
    "Celeste.app/Contents/Resources/Content",
];
const GAMEPLAY_META: &str = "Graphics/Atlases/Gameplay.meta";

pub struct CelesteAssets {
    pub content_dir: PathBuf,
    pub atlas: Rc<Atlas>,
    pub mods: Rc<Mods>,
    pub plugins: Option<Plugins>,
    pub fg_tilesets: Tilesets,
    pub bg_tilesets: Tilesets,
    pub chapters: Vec<Chapter>,
    pub loops: Loops,
    pub tile_sprites: TileSprites,
    pub portraits: Portraits,
    pub faces: FaceImages,
    game_tilesets: [Tilesets; 2],
}

impl CelesteAssets {
    pub fn load(install_dir: &Path, ctx: &egui::Context) -> io::Result<Self> {
        let content_dir = find_content_dir(install_dir).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                format!("No Celeste content in {}", install_dir.display()),
            )
        })?;
        let graphics = content_dir.join("Graphics");
        let mods = Rc::new(Mods::load(&mods_dir(&content_dir)));
        let atlas = Atlas::load("Gameplay", &graphics.join("Atlases"), mods.clone(), ctx)?;
        let atlas = Rc::new(atlas);
        let fg_tilesets = load_tilesets(&graphics.join("ForegroundTiles.xml"))?;
        let bg_tilesets = load_tilesets(&graphics.join("BackgroundTiles.xml"))?;
        let names = [tileset_names(&fg_tilesets), tileset_names(&bg_tilesets)];
        let plugins = Plugins::load(mods.clone(), atlas.clone(), names)
            .map_err(|e| warn!("Plugins are off: {e}"))
            .ok();

        let sprites = std::iter::once(fs::read(graphics.join("Sprites.xml")).ok())
            .chain(mods.iter().map(|m| m.read("Graphics/Sprites.xml")));
        let sprites: Vec<Vec<u8>> = sprites.flatten().collect();
        let tile_sprites = fs::read(graphics.join("AnimatedTiles.xml")).unwrap_or_default();

        Ok(Self {
            loops: animations::loops(sprites.iter().map(Vec::as_slice)),
            tile_sprites: animations::tile_sprites(&tile_sprites),
            portraits: read_portraits(&content_dir, &mods),
            faces: FaceImages::new(graphics.join("Atlases/Portraits"), mods.clone()),
            atlas,
            mods,
            plugins,
            game_tilesets: [fg_tilesets.clone(), bg_tilesets.clone()],
            fg_tilesets,
            bg_tilesets,
            chapters: list_chapters(&content_dir.join("Maps")),
            content_dir,
        })
    }

    pub fn load_installed(ctx: &egui::Context) -> Option<Self> {
        let install_dir = saved_install_dir()
            .into_iter()
            .chain(default_install_dirs())
            .find(|dir| find_content_dir(dir).is_some())?;

        Self::load(&install_dir, ctx)
            .map_err(|e| warn!("Failed to load Celeste assets: {e}"))
            .ok()
    }

    /// Switches to the tilesets a map asks for, or back to those of the game.
    pub fn use_tilesets_of(&mut self, map: &Value) -> Result<(), String> {
        let meta = child(map, "meta");
        let mut problem = Ok(());
        let mut load = |key: &str, default: &Tilesets| {
            let path = meta.and_then(|meta| meta[key].as_str()).filter(|path| !path.is_empty());
            let Some(path) = path.map(|path| path.replace('\\', "/")) else {
                return default.clone();
            };
            let Some(xml) = self.mods.read(&path) else {
                problem = Err(format!("{path} was not found in the installed mods"));
                return default.clone();
            };
            parse_tilesets(xml.as_slice()).unwrap_or_else(|e| {
                problem = Err(format!("{path} is not valid: {e}"));
                default.clone()
            })
        };
        let fg = load("ForegroundTiles", &self.game_tilesets[0]);
        let bg = load("BackgroundTiles", &self.game_tilesets[1]);
        (self.fg_tilesets, self.bg_tilesets) = (fg, bg);
        let path = meta.and_then(|meta| meta["AnimatedTiles"].as_str()).filter(|path| !path.is_empty());
        if let Some(xml) = path.and_then(|path| self.mods.read(&path.replace('\\', "/"))) {
            self.tile_sprites.extend(animations::tile_sprites(&xml));
        }
        problem
    }

    pub fn reload_portraits(&mut self) {
        self.portraits = read_portraits(&self.content_dir, &self.mods);
        self.faces.forget();
    }

    pub fn maps_dir(&self) -> PathBuf {
        self.content_dir.join("Maps")
    }

    pub fn mods_dir(&self) -> PathBuf {
        mods_dir(&self.content_dir)
    }
}

/// Those of the mod being worked on are read last, even if it is newer than the others.
fn read_portraits(content_dir: &Path, mods: &Mods) -> Portraits {
    const FILE: &str = "Graphics/Portraits.xml";
    let of_game = fs::read(content_dir.join(FILE)).ok();
    let files = std::iter::once(of_game).chain(mods.iter().map(|m| m.read(FILE))).chain([mods.read_own(FILE)]);
    let files: Vec<Vec<u8>> = files.flatten().collect();
    portraits(files.iter().map(Vec::as_slice))
}

/// Where Summit keeps its own files.
pub fn config_dir() -> Option<PathBuf> {
    Some(dirs::config_dir()?.join("summit"))
}

pub fn save_install_dir(install_dir: &Path) -> io::Result<()> {
    let path = install_dir_file()
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "No config directory"))?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, install_dir.to_string_lossy().as_bytes())
}

fn saved_install_dir() -> Option<PathBuf> {
    let saved = fs::read_to_string(install_dir_file()?).ok()?;
    Some(PathBuf::from(saved.trim()))
}

fn install_dir_file() -> Option<PathBuf> {
    Some(config_dir()?.join("celeste_path.txt"))
}

fn default_install_dirs() -> Vec<PathBuf> {
    let home = dirs::home_dir().unwrap_or_default();
    vec![
        home.join("Library/Application Support/Steam/steamapps/common/Celeste"),
        home.join(".local/share/Steam/steamapps/common/Celeste"),
        PathBuf::from("C:/Program Files (x86)/Steam/steamapps/common/Celeste"),
    ]
}

/// On macOS the game and its mod loader do not always live in the same folder.
fn mods_dir(content_dir: &Path) -> PathBuf {
    let game_dir = content_dir.parent().unwrap_or(content_dir);
    ["Mods", "../Resources/Mods", "../MacOS/Mods"]
        .iter()
        .map(|location| game_dir.join(location))
        .find(|dir| dir.is_dir())
        .unwrap_or_else(|| game_dir.join("Mods"))
}

fn tileset_names(tilesets: &Tilesets) -> TilesetNames {
    tilesets.values().map(|tileset| (tileset.name(), tileset.id)).collect()
}

fn find_content_dir(install_dir: &Path) -> Option<PathBuf> {
    CONTENT_LOCATIONS
        .iter()
        .map(|location| install_dir.join(location))
        .find(|dir| dir.join(GAMEPLAY_META).is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_install(name: &str, location: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("summit-{}-{name}", std::process::id()));
        let meta = root.join(location).join(GAMEPLAY_META);
        fs::create_dir_all(meta.parent().unwrap()).unwrap();
        fs::write(meta, "").unwrap();
        root
    }

    #[test]
    fn finds_content_in_every_known_layout() {
        for (i, location) in CONTENT_LOCATIONS.iter().enumerate() {
            let root = fake_install(&format!("layout-{i}"), location);
            assert_eq!(find_content_dir(&root), Some(root.join(location)));
            fs::remove_dir_all(root).unwrap();
        }
    }

    #[test]
    fn rejects_folder_without_atlas() {
        assert_eq!(find_content_dir(&std::env::temp_dir().join("summit-nothing")), None);
    }
}
