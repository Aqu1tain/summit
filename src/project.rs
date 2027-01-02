//! Mods: the folders that maps live in, and the archives they are shared as.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use zip::write::SimpleFileOptions;
use zip::ZipWriter;

use crate::language::say;
use crate::data::mods::{parse_manifest, Module};
use crate::map::document::Document;
use crate::map::file::write_map;
use crate::map::rooms::{add, SCREEN_SIZE};

const MANIFEST: &str = "everest.yaml";
const EVEREST: (&str, &str) = ("EverestCore", "1.4465.0");

/// A mod folder being worked on.
#[derive(Debug, Clone, PartialEq)]
pub struct Project {
    pub folder: PathBuf,
}

impl Project {
    /// Creates a mod with a first room, ready to be played. Returns it with its map.
    pub fn create(mods_dir: &Path, author: &str, title: &str) -> io::Result<(Self, PathBuf)> {
        let (author, title) = (file_name(author), file_name(title));
        if author.is_empty() || title.is_empty() {
            return Err(io::Error::other("A project needs a title and an author"));
        }
        let folder = mods_dir.join(&title);
        if folder.exists() {
            return Err(io::Error::other(say("{} already exists in the Mods folder", &[&title])));
        }
        let maps = folder.join("Maps").join(&author).join(&title);
        fs::create_dir_all(&maps)?;
        fs::create_dir_all(folder.join("Dialog"))?;

        let module = Module {
            name: title.clone(),
            version: "1.0.0".to_string(),
            dependencies: vec![(EVEREST.0.to_string(), EVEREST.1.to_string())],
        };
        fs::write(folder.join(MANIFEST), manifest(&module))?;

        let map_name = format!("1-{title}");
        let set_key = dialog_key(&format!("{author}/{title}"));
        let map_key = dialog_key(&format!("{author}/{title}/{map_name}"));
        let dialog = format!("{set_key}= {title}\n{map_key}= {title}\n");
        fs::write(folder.join("Dialog").join("English.txt"), dialog)?;

        let mut document = Document::empty(&map_name);
        let first = eframe::egui::Rect::from_min_size(Default::default(), SCREEN_SIZE);
        add(&mut document, "a-00", first);
        let map = maps.join(format!("{map_name}.bin"));
        write_map(&document.to_value(), &map)?;
        Ok((Self { folder }, map))
    }

    /// The project a map belongs to, when it is in a mod folder.
    pub fn of_map(map: &Path, mods_dir: &Path) -> Option<Self> {
        let name = map.strip_prefix(mods_dir).ok()?.components().next()?;
        let folder = mods_dir.join(name);
        folder.is_dir().then_some(Self { folder })
    }

    pub fn name(&self) -> String {
        self.folder.file_name().unwrap_or_default().to_string_lossy().into_owned()
    }

    pub fn module(&self) -> Option<Module> {
        let yaml = fs::read_to_string(self.folder.join(MANIFEST)).ok()?;
        parse_manifest(&yaml).into_iter().next()
    }

    /// Mods the project uses without telling.
    pub fn missing_dependencies<'a>(
        &self,
        used: impl IntoIterator<Item = &'a String>,
    ) -> Vec<String> {
        let Some(module) = self.module() else { return Vec::new() };
        let declared = |name: &str| module.dependencies.iter().any(|(known, _)| known == name);
        used.into_iter().filter(|name| !declared(name) && **name != module.name).cloned().collect()
    }

    /// Adds to the manifest without touching what someone wrote in it.
    pub fn add_dependency(&self, name: &str, version: &str) -> io::Result<()> {
        let path = self.folder.join(MANIFEST);
        let yaml = fs::read_to_string(&path)?;
        fs::write(path, with_dependency(&yaml, name, version))
    }

    /// Packs the folder the way the game expects it, with the manifest at the top.
    pub fn export(&self, target: &Path) -> io::Result<()> {
        let draft = target.with_extension("zip.tmp");
        let mut zip = ZipWriter::new(File::create(&draft)?);
        add_folder(&mut zip, &self.folder, "")?;
        zip.finish()?;
        fs::rename(draft, target)
    }
}

fn add_folder(zip: &mut ZipWriter<File>, folder: &Path, prefix: &str) -> io::Result<()> {
    let mut entries: Vec<_> = fs::read_dir(folder)?.collect::<io::Result<_>>()?;
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || name.ends_with(".tmp") {
            continue;
        }
        let path = format!("{prefix}{name}");
        if entry.path().is_dir() {
            add_folder(zip, &entry.path(), &format!("{path}/"))?;
            continue;
        }
        zip.start_file(path, SimpleFileOptions::default())?;
        zip.write_all(&fs::read(entry.path())?)?;
    }
    Ok(())
}

fn manifest(module: &Module) -> String {
    let mut yaml = format!("- Name: {}\n  Version: {}\n  Dependencies:\n", module.name, module.version);
    for (name, version) in &module.dependencies {
        yaml += &format!("    - Name: {name}\n      Version: {version}\n");
    }
    yaml
}

fn with_dependency(yaml: &str, name: &str, version: &str) -> String {
    let lines: Vec<&str> = yaml.lines().collect();
    let header = lines.iter().position(|line| line.trim_end().ends_with("  Dependencies:"));
    let (at, indent, header) = match header {
        Some(at) => {
            let next = lines.get(at + 1).filter(|line| line.trim_start().starts_with("- "));
            let indent = next.map_or(4, |line| line.len() - line.trim_start().len());
            (at + 1, indent, "")
        }
        None => (lines.len(), 4, "  Dependencies:\n"),
    };
    let space = " ".repeat(indent);
    let entry = format!("{header}{space}- Name: {name}\n{space}  Version: {version}");
    let mut lines: Vec<String> = lines.into_iter().map(String::from).collect();
    lines.insert(at, entry);
    lines.join("\n") + "\n"
}

/// Letters, digits and a few safe signs, as the game reads folder names as identifiers.
pub fn file_name(text: &str) -> String {
    text.trim()
        .chars()
        .filter(|c| c.is_alphanumeric() || " -_".contains(*c))
        .collect::<String>()
        .trim()
        .to_string()
}

fn dialog_key(path: &str) -> String {
    path.replace(['/', '-', '+', ' '], "_")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::mods::Mods;
    use crate::map::file::read_map;

    fn mods_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("summit-project-{}-{name}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_new_project_can_be_played_and_shared() {
        let mods = mods_dir("new");
        let (project, map) = Project::create(&mods, "Ana", "Night Climb!").unwrap();
        assert_eq!(map, mods.join("Night Climb/Maps/Ana/Night Climb/1-Night Climb.bin"));
        assert_eq!(read_map(&map).unwrap()["__name"], "Map");
        assert_eq!(Project::of_map(&map, &mods), Some(project.clone()));
        assert!(Project::create(&mods, "Ana", "Night Climb").is_err(), "nothing is overwritten");

        let shared = mods_dir("shared");
        project.export(&shared.join("NightClimb.zip")).unwrap();
        let installed = Mods::load(&shared);
        let packed = installed.get("NightClimb_zip").unwrap();
        assert_eq!(packed.name(), "Night Climb");
        assert!(packed.contains("Maps/Ana/Night Climb/1-Night Climb.bin"));
        drop(installed);
        fs::remove_dir_all(mods).unwrap();
        fs::remove_dir_all(shared).unwrap();
    }

    #[test]
    fn dependencies_are_added_once_declared() {
        let mods = mods_dir("dependencies");
        let (project, _) = Project::create(&mods, "Ana", "Ice").unwrap();
        let used = ["FrostHelper".to_string(), "EverestCore".to_string()];
        assert_eq!(project.missing_dependencies(&used), ["FrostHelper"]);
        project.add_dependency("FrostHelper", "1.50.0").unwrap();
        assert!(project.missing_dependencies(&used).is_empty());
        fs::remove_dir_all(mods).unwrap();
    }

    #[test]
    fn manifests_keep_what_was_written_in_them() {
        let yaml = "- Name: A # mine\n  Version: 1.0.0\n  DLL: a.dll\n";
        let changed = with_dependency(yaml, "B", "2.0.0");
        assert!(changed.starts_with(yaml));
        assert_eq!(parse_manifest(&changed)[0].dependencies, [("B".into(), "2.0.0".into())]);
    }
}
