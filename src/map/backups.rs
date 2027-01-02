//! Copies of maps made while they are being worked on.

use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::language::{self, n, t};
use crate::map::file::MapFile;

const KEPT: usize = 60;
const UNSAVED: &str = "unsaved.json";

pub struct Backups {
    folder: PathBuf,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Backup {
    pub path: PathBuf,
    /// Seconds since 1970.
    pub time: u64,
}

/// Work that was not saved when the editor stopped.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Unsaved {
    pub map: PathBuf,
    pub backup: PathBuf,
}

impl Backups {
    pub fn new(folder: PathBuf) -> Self {
        Self { folder }
    }

    /// Writes a copy and remembers that it holds more than the file itself.
    pub fn keep(&self, map: &MapFile) -> io::Result<()> {
        let folder = self.folder_of(&map.path);
        fs::create_dir_all(&folder)?;
        let backup = folder.join(format!("{}.bin", now()));
        map.write_copy(&backup)?;
        self.prune(&map.path)?;
        let unsaved = Unsaved { map: map.path.clone(), backup };
        fs::write(self.folder.join(UNSAVED), serde_json::to_string(&unsaved)?)
    }

    pub fn list(&self, map: &Path) -> Vec<Backup> {
        let mut found: Vec<Backup> = fs::read_dir(self.folder_of(map))
            .into_iter()
            .flatten()
            .filter_map(|entry| Some(entry.ok()?.path()))
            .filter_map(|path| {
                let time = path.file_stem()?.to_str()?.parse().ok()?;
                Some(Backup { path, time })
            })
            .collect();
        found.sort_by_key(|backup| std::cmp::Reverse(backup.time));
        found
    }

    pub fn unsaved(&self) -> Option<Unsaved> {
        let json = fs::read_to_string(self.folder.join(UNSAVED)).ok()?;
        let unsaved: Unsaved = serde_json::from_str(&json).ok()?;
        unsaved.backup.is_file().then_some(unsaved)
    }

    /// Everything is saved, or given up on purpose.
    pub fn forget_unsaved(&self) {
        let _ = fs::remove_file(self.folder.join(UNSAVED));
    }

    fn prune(&self, map: &Path) -> io::Result<()> {
        self.list(map).into_iter().skip(KEPT).try_for_each(|old| fs::remove_file(old.path))
    }

    fn folder_of(&self, map: &Path) -> PathBuf {
        let mut hasher = DefaultHasher::new();
        map.hash(&mut hasher);
        let name = map.file_stem().unwrap_or_default().to_string_lossy();
        self.folder.join(format!("{name}-{:08x}", hasher.finish() as u32))
    }
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

/// How long ago, in the largest unit that fits.
pub fn age(time: u64, now: u64) -> String {
    let seconds = now.saturating_sub(time);
    let (count, unit) = match seconds {
        0..=59 => return t("just now").to_string(),
        60..=3599 => (seconds / 60, n("{} minute ago|{} minutes ago")),
        3600..=86399 => (seconds / 3600, n("{} hour ago|{} hours ago")),
        _ => (seconds / 86400, n("{} day ago|{} days ago")),
    };
    language::count(unit, count as usize)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::document::Document;

    #[test]
    fn unsaved_work_is_found_again() {
        let folder = std::env::temp_dir().join(format!("summit-backups-{}", std::process::id()));
        let backups = Backups::new(folder.clone());
        let map = MapFile::new(Path::new("/maps/city.bin"), Document::empty("city"), None);
        assert!(backups.unsaved().is_none());

        backups.keep(&map).unwrap();
        let unsaved = backups.unsaved().unwrap();
        assert_eq!(unsaved.map, map.path);
        assert_eq!(backups.list(&map.path)[0].path, unsaved.backup);
        assert!(MapFile::open(&unsaved.backup, None).is_ok());

        backups.forget_unsaved();
        assert!(backups.unsaved().is_none());
        assert_eq!(backups.list(&map.path).len(), 1, "older versions stay available");
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn ages_are_readable() {
        assert_eq!(age(100, 130), "just now");
        assert_eq!(age(0, 60), "1 minute ago");
        assert_eq!(age(0, 7300), "2 hours ago");
    }
}
