//! Mods: the folders that maps live in, and the archives they are shared as.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use zip::write::SimpleFileOptions;
use zip::ZipWriter;

use crate::language::{say, without_accents};
use crate::data::mods::{parse_manifest, Module};
use crate::map::chapters::Side;
use crate::map::dialog;
use crate::map::document::{child_or_insert, Document};
use crate::map::file::{read_map, write_map};
use crate::map::rooms::{add, SCREEN_SIZE};

const MANIFEST: &str = "everest.yaml";
const EVEREST: (&str, &str) = ("EverestCore", "1.4465.0");

/// What the game reads names in when a language lacks them.
pub const ENGLISH: &str = "English";

/// A chapter of the mod, with the map of each side it has.
#[derive(Debug, Clone, PartialEq)]
pub struct Chapter {
    /// What the game calls it, such as `Ana/Night Climb/1-Night Climb`.
    pub id: String,
    pub sides: Vec<(Side, PathBuf)>,
}

impl Chapter {
    pub fn map(&self, side: Side) -> Option<&PathBuf> {
        self.sides.iter().find(|(other, _)| *other == side).map(|(_, path)| path)
    }

    /// The name of a checkpoint is looked up by the room it is in.
    pub fn checkpoint_key(&self, room: &str) -> String {
        dialog::key(&format!("{}_{room}", self.id))
    }
}

/// A mod folder being worked on.
#[derive(Debug, Clone, PartialEq)]
pub struct Project {
    pub folder: PathBuf,
}

impl Project {
    /// Creates a mod with a first room, ready to be played. Returns it with its map.
    pub fn create(mods_dir: &Path, author: &str, title: &str) -> io::Result<(Self, PathBuf)> {
        if author.trim().is_empty() || title.trim().is_empty() {
            return Err(io::Error::other("A project needs a title and an author"));
        }
        // Names are shown as they were typed, files only have letters that the game can look up.
        let shown = title.trim();
        let (author, title) = (plain_name(author, "Author"), plain_name(title, "Map"));
        let folder = mods_dir.join(&title);
        if folder.exists() {
            return Err(io::Error::other(say("{} already exists in the Mods folder", &[&title])));
        }
        let maps = folder.join("Maps").join(&author).join(&title);
        fs::create_dir_all(&maps)?;

        let module = Module {
            name: title.clone(),
            version: "1.0.0".to_string(),
            dependencies: vec![(EVEREST.0.to_string(), EVEREST.1.to_string())],
        };
        fs::write(folder.join(MANIFEST), manifest(&module))?;

        let map_name = format!("1-{title}");
        let set_key = dialog::key(&format!("{author}/{title}"));
        let map_key = dialog::key(&format!("{author}/{title}/{map_name}"));
        let project = Self { folder };
        project.write_texts(ENGLISH, &format!("{set_key}= {shown}\n{map_key}= {shown}\n"))?;

        let map = maps.join(format!("{map_name}.bin"));
        write_first_room(Document::empty(&map_name), "a-00", &map)?;
        Ok((project, map))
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

    pub fn set_version(&self, version: &str) -> io::Result<()> {
        let path = self.folder.join(MANIFEST);
        let yaml = fs::read_to_string(&path)?;
        fs::write(path, with_version(&yaml, version))
    }

    /// What the game calls a map, such as `Ana/Night Climb/1-Night Climb`.
    pub fn id_of(&self, map: &Path) -> String {
        let path = map.strip_prefix(self.folder.join("Maps")).unwrap_or(map).with_extension("");
        path.components().map(|part| part.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/")
    }

    /// Chapters in the folder of a map, which the game shows together.
    pub fn chapters(&self, beside: &Path) -> Vec<Chapter> {
        let folder = beside.parent().unwrap_or(beside);
        let maps = fs::read_dir(folder).into_iter().flatten().filter_map(|entry| Some(entry.ok()?.path()));
        let maps = maps.filter(|path| path.extension().is_some_and(|extension| extension == "bin"));
        let mut named: Vec<_> = maps
            .filter_map(|path| {
                let Named { order, name, side } = parse_stem(path.file_stem()?.to_str()?);
                Some(((order, name), side, path))
            })
            .collect();
        named.sort();
        let mut chapters: Vec<(_, Chapter)> = Vec::new();
        for (name, side, path) in named {
            match chapters.last_mut().filter(|(other, _)| *other == name) {
                Some((_, chapter)) => chapter.sides.push((side, path)),
                None => chapters.push((name, Chapter { id: self.id_of(&path), sides: vec![(side, path)] })),
            }
        }
        chapters.into_iter().map(|(_, chapter)| chapter).collect()
    }

    /// Adds a chapter after those next to a map, with a first room. Returns its map.
    pub fn add_chapter(&self, beside: &Path, title: &str) -> io::Result<PathBuf> {
        let orders = self.chapters(beside).into_iter().flat_map(|chapter| chapter.sides);
        let orders = orders.filter_map(|(_, path)| parse_stem(path.file_stem()?.to_str()?).order);
        let stem = format!("{}-{}", orders.max().unwrap_or(0) + 1, plain_name(title, "Map"));
        let map = beside.with_file_name(format!("{stem}.bin"));
        write_first_room(Document::empty(&stem), "a-00", &map)?;
        let content = self.texts(ENGLISH)?;
        let key = dialog::key(&self.id_of(&map));
        self.write_texts(ENGLISH, &dialog::write_name(&content, &key, title))?;
        Ok(map)
    }

    /// Adds the B-side or C-side of a chapter, which looks like its first side. Returns its map.
    pub fn add_side(&self, chapter: &Chapter, side: Side) -> io::Result<PathBuf> {
        let (_, first) = chapter.sides.first().ok_or_else(|| io::Error::other("Chapter not found"))?;
        let Named { order, name, .. } = parse_stem(&first.file_stem().unwrap_or_default().to_string_lossy());
        let order = order.map(|order| format!("{order}-")).unwrap_or_default();
        let stem = format!("{order}{name}-{side:?}");
        let map = first.with_file_name(format!("{stem}.bin"));
        if map.exists() {
            return Err(io::Error::other(say("{} already exists", &[&stem])));
        }
        let mut document = Document::new(read_map(first)?);
        document.levels.clear();
        document.root_mut()["package"] = stem.as_str().into();
        child_or_insert(document.root_mut(), "Filler")["__children"] = serde_json::json!([]);
        // Rooms of another side must not share the names of its checkpoints.
        write_first_room(document, &format!("{}-00", format!("{side:?}").to_lowercase()), &map)?;
        Ok(map)
    }

    /// Every map of the mod.
    pub fn maps(&self) -> Vec<PathBuf> {
        let (mut maps, mut folders) = (Vec::new(), vec![self.folder.join("Maps")]);
        while let Some(folder) = folders.pop() {
            for path in fs::read_dir(folder).into_iter().flatten().filter_map(|entry| Some(entry.ok()?.path())) {
                match path.is_dir() {
                    true => folders.push(path),
                    false if path.extension().is_some_and(|extension| extension == "bin") => maps.push(path),
                    false => {}
                }
            }
        }
        maps.sort();
        maps
    }

    /// The image of a chapter, where the game looks for it when its map names none.
    pub fn icon_file(&self, chapter: &Chapter) -> PathBuf {
        self.folder.join("Graphics/Atlases/Gui/areas").join(format!("{}.png", chapter.id.to_lowercase()))
    }

    pub fn texts_file(&self, language: &str) -> PathBuf {
        self.folder.join("Dialog").join(format!("{language}.txt"))
    }

    /// Texts of the mod in a language, as the game names it. Empty when there are none.
    pub fn texts(&self, language: &str) -> io::Result<String> {
        read_texts(&self.texts_file(language))
    }

    pub fn write_texts(&self, language: &str, content: &str) -> io::Result<()> {
        write_texts(&self.texts_file(language), content)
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

pub fn read_texts(file: &Path) -> io::Result<String> {
    match fs::read_to_string(file) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        content => content,
    }
}

pub fn write_texts(file: &Path, content: &str) -> io::Result<()> {
    fs::create_dir_all(file.parent().unwrap_or(file))?;
    let draft = file.with_extension("txt.tmp");
    fs::write(&draft, content)?;
    fs::rename(draft, file)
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

/// A name for a file, out of the letters that the game can look names up by.
fn plain_name(text: &str, otherwise: &str) -> String {
    let name: String = without_accents(text).chars().filter(char::is_ascii).collect();
    let name = file_name(&name);
    if name.chars().any(|c| c.is_ascii_alphanumeric()) { name } else { otherwise.to_string() }
}

fn write_first_room(mut document: Document, name: &str, map: &Path) -> io::Result<()> {
    add(&mut document, name, eframe::egui::Rect::from_min_size(Default::default(), SCREEN_SIZE));
    write_map(&document.to_value(), map)
}

/// The version of the first module, the one of the mod.
fn with_version(yaml: &str, version: &str) -> String {
    let mut lines: Vec<String> = yaml.lines().map(String::from).collect();
    let own = lines.iter().position(|line| line.trim_end().ends_with("Dependencies:")).unwrap_or(lines.len());
    let at = lines[..own].iter().position(|line| line.trim_start().starts_with("Version:"));
    match at {
        Some(at) => {
            let indent = lines[at].len() - lines[at].trim_start().len();
            lines[at] = format!("{}Version: {version}", " ".repeat(indent));
        }
        None => lines.insert(own.min(1), format!("  Version: {version}")),
    }
    lines.join("\n") + "\n"
}

/// What the name of a map says, as Everest reads it.
#[derive(Debug, PartialEq)]
struct Named {
    order: Option<u32>,
    name: String,
    side: Side,
}

/// Reads `1-Night Climb`, `1-Night Climb-B` and `1H-Night Climb`.
fn parse_stem(stem: &str) -> Named {
    let side_of = |letter: &str| match letter {
        "A" => Some(Side::A),
        "B" | "H" => Some(Side::B),
        "C" | "X" => Some(Side::C),
        _ => None,
    };
    let (mut order, mut name, mut side) = (None, stem, None);
    if let Some((start, rest)) = stem.split_once('-').filter(|(_, rest)| !rest.is_empty()) {
        let digits = start.trim_end_matches(|c: char| !c.is_ascii_digit());
        let letter = &start[digits.len()..];
        if let Some(number) = digits.parse::<u32>().ok().filter(|_| letter.is_empty() || side_of(letter).is_some()) {
            (order, name, side) = (Some(number), rest, side_of(letter));
        }
    }
    if let Some((rest, letter)) = name.rsplit_once('-').filter(|(rest, _)| !rest.is_empty()) {
        if let Some(found) = side_of(letter) {
            (name, side) = (rest, side.or(Some(found)));
        }
    }
    // `1-B` is the B-side of a map called 1.
    if let Some((number, found)) = order.zip(side_of(name)).filter(|_| side.is_none()) {
        return Named { order: None, name: number.to_string(), side: found };
    }
    Named { order, name: name.to_string(), side: side.unwrap_or(Side::A) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::mods::Mods;
    use crate::map::file::read_map;

    #[test]
    fn names_of_maps_are_read_as_everest_does() {
        let named = |order, name: &str, side| Named { order, name: name.into(), side };
        assert_eq!(parse_stem("1-Night Climb"), named(Some(1), "Night Climb", Side::A));
        assert_eq!(parse_stem("1-Night Climb-B"), named(Some(1), "Night Climb", Side::B));
        assert_eq!(parse_stem("1X-Night Climb"), named(Some(1), "Night Climb", Side::C));
        assert_eq!(parse_stem("Night-Climb"), named(None, "Night-Climb", Side::A));
        assert_eq!(parse_stem("Night"), named(None, "Night", Side::A));
        assert_eq!(parse_stem("1-B"), named(None, "1", Side::B));
    }

    #[test]
    fn chapters_and_sides_are_added_next_to_each_other() {
        let mods = mods_dir("chapters");
        let (project, first) = Project::create(&mods, "Zoé", "L'été à Paris").unwrap();
        assert_eq!(first, mods.join("Lete a Paris/Maps/Zoe/Lete a Paris/1-Lete a Paris.bin"));
        let name = |key: &str| dialog::read_name(&project.texts(ENGLISH).unwrap(), key);
        assert_eq!(name("Zoe_Lete_a_Paris_1_Lete_a_Paris").as_deref(), Some("L'été à Paris"));

        let second = project.add_chapter(&first, "夜").unwrap();
        assert_eq!(second, first.with_file_name("2-Map.bin"));
        assert_eq!(name("Zoe_Lete_a_Paris_2_Map").as_deref(), Some("夜"));

        let chapter = project.chapters(&first).remove(0);
        let side = project.add_side(&chapter, Side::B).unwrap();
        assert!(project.add_side(&chapter, Side::B).is_err(), "nothing is overwritten");
        let chapters = project.chapters(&side);
        assert_eq!(chapters.iter().map(|chapter| chapter.sides.len()).collect::<Vec<_>>(), [2, 1]);
        assert_eq!(chapters[0].id, "Zoe/Lete a Paris/1-Lete a Paris");
        assert_eq!(chapters[0].map(Side::B), Some(&side));
        assert_eq!(chapters[0].checkpoint_key("a-03"), "Zoe_Lete_a_Paris_1_Lete_a_Paris_a_03");
        assert_eq!(project.maps().len(), 3);
        fs::remove_dir_all(mods).unwrap();
    }

    #[test]
    fn a_side_looks_like_the_first_one() {
        let mods = mods_dir("side");
        let (project, first) = Project::create(&mods, "Ana", "Night").unwrap();
        let mut document = Document::new(read_map(&first).unwrap());
        child_or_insert(document.root_mut(), "meta")["ColorGrade"] = "oldsite".into();
        write_map(&document.to_value(), &first).unwrap();
        let side = project.add_side(&project.chapters(&first)[0], Side::B).unwrap();
        let made = Document::new(read_map(&side).unwrap());
        assert_eq!(made.levels.len(), 1);
        assert_eq!(made.levels[0]["name"], "lvl_b-00");
        assert_eq!(crate::map::document::child(&made.root, "meta").unwrap()["ColorGrade"], "oldsite");
        fs::remove_dir_all(mods).unwrap();
    }

    #[test]
    fn the_version_of_the_mod_is_the_one_changed() {
        let yaml = "- Name: Mine\n  Version: 1.0.0\n  Dependencies:\n    - Name: Everest\n      Version: 1.4\n";
        assert_eq!(with_version(yaml, "1.1.0"), yaml.replace("1.0.0", "1.1.0"));
        assert_eq!(with_version("- Name: Mine\n", "2.0"), "- Name: Mine\n  Version: 2.0\n");
    }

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
