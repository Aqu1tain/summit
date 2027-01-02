use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, BufReader, Read};
use std::path::{Path, PathBuf};

use log::warn;
use zip::ZipArchive;

const MANIFESTS: [&str; 2] = ["everest.yaml", "everest.yml"];

/// Installed mods, seen as read-only folders whether they are zipped or not.
#[derive(Default)]
pub struct Mods {
    mods: Vec<Mod>,
    /// The mod being worked on, which may be newer than the list and goes before it.
    own: RefCell<Option<PathBuf>>,
}

pub struct Mod {
    /// Folder or archive name, with dots replaced so that Lua can require from it.
    pub id: String,
    pub path: PathBuf,
    pub manifest: Vec<Module>,
    source: Source,
    files: BTreeMap<String, usize>,
}

/// An entry of `everest.yaml`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Module {
    pub name: String,
    pub version: String,
    pub dependencies: Vec<(String, String)>,
}

enum Source {
    Folder,
    Archive(RefCell<ZipArchive<BufReader<File>>>),
}

impl Mods {
    pub fn load(mods_dir: &Path) -> Self {
        let mut paths: Vec<PathBuf> = fs::read_dir(mods_dir)
            .into_iter()
            .flatten()
            .filter_map(|entry| Some(entry.ok()?.path()))
            .filter(|path| path.is_dir() || path.extension().is_some_and(|e| e == "zip"))
            .collect();
        paths.sort();

        let open = |path: PathBuf| match Mod::open(&path) {
            Ok(opened) => Some(opened),
            Err(e) => {
                warn!("Skipped mod {}: {e}", path.display());
                None
            }
        };
        Self { mods: paths.into_iter().filter_map(open).collect(), own: RefCell::default() }
    }

    pub fn iter(&self) -> impl Iterator<Item = &Mod> {
        self.mods.iter()
    }

    pub fn get(&self, id: &str) -> Option<&Mod> {
        self.mods.iter().find(|m| m.id == id)
    }

    /// First mod providing the file, as the game would resolve it.
    pub fn read(&self, file: &str) -> Option<Vec<u8>> {
        self.read_own(file).or_else(|| self.mods.iter().find_map(|m| m.read(file)))
    }

    pub fn read_own(&self, file: &str) -> Option<Vec<u8>> {
        self.own.borrow().as_ref().and_then(|folder| fs::read(folder.join(file)).ok())
    }

    pub fn work_in(&self, folder: Option<PathBuf>) {
        *self.own.borrow_mut() = folder;
    }

    /// The mod containing a path on disk, such as an opened map.
    pub fn owner(&self, path: &Path) -> Option<&Mod> {
        self.mods.iter().find(|m| path.starts_with(&m.path))
    }

    pub fn module(&self, name: &str) -> Option<&Module> {
        self.mods.iter().flat_map(|m| &m.manifest).find(|module| module.name == name)
    }
}

impl Mod {
    fn open(path: &Path) -> io::Result<Self> {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let (source, files) = if path.is_dir() {
            let mut files = Vec::new();
            list_folder(path, "", &mut files)?;
            (Source::Folder, files.into_iter().map(|file| (file, 0)).collect())
        } else {
            let archive = ZipArchive::new(BufReader::new(File::open(path)?))?;
            let files = (0..archive.len())
                .filter_map(|i| Some((archive.name_for_index(i)?.replace('\\', "/"), i)))
                .filter(|(name, _)| !name.ends_with('/'))
                .collect();
            (Source::Archive(RefCell::new(archive)), files)
        };

        let mut opened = Self {
            id: name.replace('.', "_"),
            path: path.to_path_buf(),
            manifest: Vec::new(),
            source,
            files,
        };
        opened.manifest = MANIFESTS
            .iter()
            .find_map(|file| opened.read(file))
            .map(|yaml| parse_manifest(&String::from_utf8_lossy(&yaml)))
            .unwrap_or_default();
        Ok(opened)
    }

    pub fn read(&self, file: &str) -> Option<Vec<u8>> {
        match &self.source {
            Source::Folder => fs::read(self.path.join(file)).ok(),
            Source::Archive(archive) => {
                let index = *self.files.get(file)?;
                let mut content = Vec::new();
                archive.borrow_mut().by_index(index).ok()?.read_to_end(&mut content).ok()?;
                Some(content)
            }
        }
    }

    pub fn files_under<'a>(&'a self, folder: &'a str) -> impl Iterator<Item = &'a str> {
        self.files
            .range(folder.to_string()..)
            .map(|(name, _)| name.as_str())
            .take_while(move |name| name.starts_with(folder))
    }

    pub fn contains(&self, file: &str) -> bool {
        self.files.contains_key(file)
    }

    pub fn name(&self) -> &str {
        self.manifest.first().map_or(&self.id, |module| &module.name)
    }
}

fn list_folder(root: &Path, prefix: &str, files: &mut Vec<String>) -> io::Result<()> {
    for entry in fs::read_dir(root.join(prefix))? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let path = if prefix.is_empty() { name } else { format!("{prefix}/{name}") };
        if entry.path().is_dir() {
            list_folder(root, &path, files)?;
        } else {
            files.push(path);
        }
    }
    Ok(())
}

/// Reads the subset of YAML that `everest.yaml` files are made of.
pub fn parse_manifest(yaml: &str) -> Vec<Module> {
    let mut modules: Vec<Module> = Vec::new();
    let mut in_dependencies = false;

    for line in yaml.trim_start_matches('\u{feff}').lines() {
        let content = line.trim_start();
        if content.is_empty() || content.starts_with('#') {
            continue;
        }
        let indent = line.len() - content.len();
        let (starts_item, content) = match content.strip_prefix("- ") {
            Some(rest) => (true, rest.trim_start()),
            None => (false, content),
        };
        let Some((key, value)) = content.split_once(':') else { continue };
        let value = value.split(" #").next().unwrap_or_default();
        let value = value.trim().trim_matches(['"', '\'']).to_string();

        if starts_item && indent == 0 {
            modules.push(Module::default());
            in_dependencies = false;
        }
        let Some(module) = modules.last_mut() else { continue };
        match key.trim() {
            "Dependencies" => in_dependencies = true,
            "OptionalDependencies" => in_dependencies = false,
            "Name" if in_dependencies => module.dependencies.push((value, String::new())),
            "Version" if in_dependencies => {
                if let Some(dependency) = module.dependencies.last_mut() {
                    dependency.1 = value;
                }
            }
            "Name" if module.name.is_empty() => module.name = value,
            "Version" if module.version.is_empty() => module.version = value,
            _ => {}
        }
    }
    modules
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_manifest_names_and_dependencies() {
        let yaml = "- Name: MyMap\n  Version: 1.2.0\n  Dependencies:\n    - Name: Everest\n      Version: 1.4.0\n    - Name: \"FrostHelper\"\n      Version: 1.50.0\n  OptionalDependencies:\n    - Name: Other\n      Version: 1.0.0\n";
        assert_eq!(
            parse_manifest(yaml),
            [Module {
                name: "MyMap".into(),
                version: "1.2.0".into(),
                dependencies: vec![
                    ("Everest".into(), "1.4.0".into()),
                    ("FrostHelper".into(), "1.50.0".into()),
                ],
            }]
        );
    }

    #[test]
    fn folders_and_archives_look_the_same() {
        use std::io::Write;
        let root = std::env::temp_dir().join(format!("summit-mods-{}", std::process::id()));
        fs::create_dir_all(root.join("Folder/Loenn/entities")).unwrap();
        fs::write(root.join("Folder/Loenn/entities/a.lua"), "return 1").unwrap();
        fs::write(root.join("Folder/everest.yaml"), "- Name: FolderMod\n").unwrap();
        let mut zip = zip::ZipWriter::new(File::create(root.join("Zip.v1.zip")).unwrap());
        zip.start_file("Loenn/entities/b.lua", zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(b"return 2").unwrap();
        zip.finish().unwrap();

        let mods = Mods::load(&root);
        assert_eq!(mods.get("Folder").unwrap().name(), "FolderMod");
        assert_eq!(mods.read("Loenn/entities/a.lua").unwrap(), b"return 1");
        assert_eq!(mods.read("Loenn/entities/b.lua").unwrap(), b"return 2");
        let archive = mods.get("Zip_v1_zip").unwrap();
        assert_eq!(archive.files_under("Loenn/").collect::<Vec<_>>(), ["Loenn/entities/b.lua"]);
        drop(mods);
        fs::remove_dir_all(root).unwrap();
    }
}
