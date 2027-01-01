use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use eframe::egui;
use log::warn;

use crate::data::celeste_atlas::Atlas;
use crate::data::tile_xml::{load_tilesets, Tilesets};
use crate::map::chapters::{list_chapters, Chapter};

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
    pub atlas: Atlas,
    pub fg_tilesets: Tilesets,
    pub bg_tilesets: Tilesets,
    pub chapters: Vec<Chapter>,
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

        Ok(Self {
            atlas: Atlas::load("Gameplay", &graphics.join("Atlases"), ctx)?,
            fg_tilesets: load_tilesets(&graphics.join("ForegroundTiles.xml"))?,
            bg_tilesets: load_tilesets(&graphics.join("BackgroundTiles.xml"))?,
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

    pub fn maps_dir(&self) -> PathBuf {
        self.content_dir.join("Maps")
    }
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
    Some(dirs::config_dir()?.join("summit").join("celeste_path.txt"))
}

fn default_install_dirs() -> Vec<PathBuf> {
    let home = dirs::home_dir().unwrap_or_default();
    vec![
        home.join("Library/Application Support/Steam/steamapps/common/Celeste"),
        home.join(".local/share/Steam/steamapps/common/Celeste"),
        PathBuf::from("C:/Program Files (x86)/Steam/steamapps/common/Celeste"),
    ]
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
