//! Maps opened lately, latest first.

use std::fs;
use std::path::{Path, PathBuf};

const KEPT: usize = 12;

#[derive(Default)]
pub struct Recent {
    maps: Vec<PathBuf>,
    file: Option<PathBuf>,
}

impl Recent {
    pub fn load(file: PathBuf) -> Self {
        let maps = fs::read_to_string(&file).ok().and_then(|json| serde_json::from_str(&json).ok());
        Self { maps: maps.unwrap_or_default(), file: Some(file) }
    }

    /// Those that are still there.
    pub fn maps(&self) -> impl Iterator<Item = &PathBuf> {
        self.maps.iter().filter(|map| map.is_file())
    }

    pub fn add(&mut self, map: &Path) {
        self.maps.retain(|known| known != map);
        self.maps.insert(0, map.to_path_buf());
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
        recent.add(&a);
        recent.add(&b);
        recent.add(&a);
        recent.add(&folder.join("gone.bin"));
        let again = Recent::load(folder.join("recent.json"));
        assert_eq!(again.maps().collect::<Vec<_>>(), [&a, &b]);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn maps_of_the_game_are_told_apart() {
        let map = Path::new("/Celeste/Content/Maps/1-ForsakenCity.bin");
        assert_eq!(labels(map), ("1-ForsakenCity".into(), "Celeste".into()));
        assert_eq!(labels(Path::new("/Mods/Forest/a.bin")), ("a".into(), "Forest".into()));
    }
}
