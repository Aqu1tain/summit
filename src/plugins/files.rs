use std::collections::BTreeSet;
use std::rc::Rc;

use include_dir::{include_dir, Dir};

use crate::data::mods::Mods;

static LOENN: Dir = include_dir!("$CARGO_MANIFEST_DIR/assets/loenn");

/// The files Lua can see: the bundled Lönn sources, and each mod under `$Mod$/`.
pub struct PluginFiles {
    mods: Rc<Mods>,
}

impl PluginFiles {
    pub fn new(mods: Rc<Mods>) -> Self {
        Self { mods }
    }

    pub fn read(&self, path: &str) -> Option<Vec<u8>> {
        match split_mod(path) {
            Some((id, file)) => self.mods.get(id)?.read(file),
            None => LOENN.get_file(path).map(|file| file.contents().to_vec()),
        }
    }

    pub fn kind(&self, path: &str) -> Option<&'static str> {
        if let Some((id, file)) = split_mod(path) {
            let source = self.mods.get(id)?;
            if source.contains(file) {
                return Some("file");
            }
            let folder = format!("{file}/");
            return (file.is_empty() || source.files_under(&folder).next().is_some())
                .then_some("directory");
        }
        if LOENN.get_file(path).is_some() {
            return Some("file");
        }
        LOENN.get_dir(path).map(|_| "directory")
    }

    pub fn list(&self, path: &str, recursive: bool) -> Vec<String> {
        let Some((id, folder)) = split_mod(path) else {
            return LOENN.get_dir(path).map(|dir| list_bundled(dir, recursive)).unwrap_or_default();
        };
        let Some(source) = self.mods.get(id) else { return Vec::new() };
        let prefix = format!("{}/", folder.trim_end_matches('/'));
        let names: BTreeSet<String> = source
            .files_under(&prefix)
            .map(|file| match recursive {
                true => file.to_string(),
                false => {
                    let name = file[prefix.len()..].split('/').next().unwrap_or_default();
                    format!("{prefix}{name}")
                }
            })
            .collect();
        names.into_iter().map(|file| format!("${id}$/{file}")).collect()
    }
}

fn split_mod(path: &str) -> Option<(&str, &str)> {
    let (id, rest) = path.strip_prefix('$')?.split_once('$')?;
    Some((id, rest.trim_start_matches('/')))
}

fn list_bundled(dir: &Dir, recursive: bool) -> Vec<String> {
    let mut files: Vec<String> =
        dir.files().map(|file| file.path().to_string_lossy().replace('\\', "/")).collect();
    if recursive {
        files.extend(dir.dirs().flat_map(|dir| list_bundled(dir, true)));
    }
    files
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mod_paths_are_split_from_bundled_ones() {
        assert_eq!(split_mod("$My_zip$/Loenn/a.lua"), Some(("My_zip", "Loenn/a.lua")));
        assert_eq!(split_mod("entities/a.lua"), None);
    }

    #[test]
    fn bundled_sources_are_listed() {
        let files = PluginFiles::new(Rc::default());
        assert!(files.list("entities", false).contains(&"entities/spinner.lua".to_string()));
        assert_eq!(files.kind("entities"), Some("directory"));
        assert!(files.read("LICENSE").is_some());
    }
}
