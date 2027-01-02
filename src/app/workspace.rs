//! Everything around the map being edited: tests, checks, backups, references and prefabs.

use std::collections::{BTreeSet, HashMap};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use eframe::egui::{self, Rect};
use serde_json::{json, Value};

use crate::language::say;
use crate::app::camera::Camera;
use crate::app::favorites::Favorites;
use crate::app::groups::Groups;
use crate::app::layout::Panel;
use crate::app::preferences::Kept;
use crate::app::recent::Recent;
use crate::app::clipboard::placed_at;
use crate::app::{Action, CelesteMapEditor};
use crate::data::assets::CelesteAssets;
use crate::map::backups::{now, Backup, Backups, Unsaved};
use crate::map::document::{child, children, Document};
use crate::map::file::{read_map, write_map, MapFile};
use crate::map::items::{self, tidy_number, Layer, Part};
use crate::map::prefabs::{self, Prefab};
use crate::map::problems::{self, Fix, Known, Problem};
use crate::map::{chapters, rooms, styles};
use crate::play::recording::{self, Recording};
use crate::play::{find_game, Playtest, Start, Status};
use crate::project::Project;
use crate::ui::tools::Tool;
use crate::ui::{faces, tilesets};
use crate::ui::transitions::Draft;

const CHECK_AFTER: Duration = Duration::from_millis(600);
/// Spent on each frame, which leaves time for the rest at 120 frames per second.
const REVIEW_TIME: Duration = Duration::from_millis(4);
const BACKUP_EVERY: Duration = Duration::from_secs(60);

pub enum Dialog {
    KeyBindings,
    Shortcuts,
    NewProject(NewProject),
    Palette(Palette),
    Language,
    Versions,
    MapSettings,
    /// The chapters of the mod, read again when there is nothing to show yet.
    Chapters(Option<Box<crate::ui::chapters::Draft>>),
    Recover(Unsaved),
    SavePrefab(String),
    PickBackground,
    /// The gallery of transitions, or the one being made.
    Transition(Option<Box<Draft>>),
    /// A tileset being made or changed.
    Tileset(Box<tilesets::Draft>),
    /// A character being made, for a line of the text being written.
    Character(Box<faces::Draft>),
}

#[derive(Default)]
pub struct NewProject {
    pub title: String,
    pub author: String,
    /// Starts from the map that is open rather than from an empty room.
    pub with_map: bool,
}

#[derive(Default)]
pub struct Palette {
    pub query: String,
    pub index: usize,
}

/// Another map to look at and take from, which cannot be changed.
pub struct Reference {
    pub map: MapFile,
    pub room: usize,
    pub camera: Camera,
    /// Whether it is the one on screen, `map` being then the one being edited.
    pub shown: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PlayFrom {
    Room,
    Cursor,
    Beginning,
}

#[derive(Default)]
pub struct Playing {
    pub test: Option<Playtest>,
    pub recordings: Vec<Recording>,
    folder: Option<PathBuf>,
}

#[derive(Default)]
pub struct Checks {
    pub known: Known,
    pub problems: Vec<Problem>,
    pub open: bool,
    checked: Option<Document>,
    changed: Option<(Document, Instant)>,
}

impl Checks {
    pub fn new(assets: Option<&CelesteAssets>) -> Self {
        let mut known = Known::default();
        let plugins = assets.and_then(|assets| assets.plugins.as_ref());
        for layer in [Layer::Entities, Layer::Triggers] {
            let Some((plugins, kind)) = plugins.zip(layer.kind()) else { continue };
            for (name, mods) in plugins.known(kind) {
                known.names.insert((layer, name.clone()));
                if !mods.is_empty() {
                    known.origins.insert((layer, name), mods);
                }
            }
        }
        Self { known, ..Self::default() }
    }

    /// Looks for problems once the map has been left alone for a moment.
    fn update(&mut self, document: &Document, assets: Option<&CelesteAssets>) -> bool {
        if self.checked.as_ref().is_some_and(|checked| checked.is_same(document)) {
            return false;
        }
        let since = match &self.changed {
            Some((changed, since)) if changed.is_same(document) => *since,
            _ => {
                self.changed = Some((document.clone(), Instant::now()));
                return true;
            }
        };
        if self.checked.is_some() && since.elapsed() < CHECK_AFTER {
            return true;
        }
        self.problems = problems::find(document, &self.known, assets);
        self.checked = Some(document.clone());
        self.changed = None;
        false
    }

    pub fn check_again(&mut self) {
        self.checked = None;
    }
}

#[derive(Default)]
pub struct Safety {
    backups: Option<Backups>,
    kept: Option<Document>,
    last: Option<Instant>,
}

impl Safety {
    pub fn forget_unsaved(&mut self) {
        if let Some(backups) = &self.backups {
            backups.forget_unsaved();
        }
    }

    pub fn versions(&self, map: &Path) -> Vec<Backup> {
        self.backups.as_ref().map(|backups| backups.list(map)).unwrap_or_default()
    }

    fn update(&mut self, map: &MapFile) -> io::Result<()> {
        let Some(backups) = self.backups.as_ref().filter(|_| map.is_modified()) else {
            return Ok(());
        };
        let recent = self.last.is_some_and(|last| last.elapsed() < BACKUP_EVERY);
        let same = self.kept.as_ref().is_some_and(|kept| kept.is_same(map.document()));
        if recent || same || map.history.is_open() {
            return Ok(());
        }
        self.last = Some(Instant::now());
        self.kept = Some(map.document().clone());
        backups.keep(map)
    }
}

impl CelesteMapEditor {
    /// Reads what was kept from earlier sessions, and keeps the rest there.
    pub fn use_folder(&mut self, folder: Option<PathBuf>) {
        let Some(folder) = folder else { return };
        let backups = Backups::new(folder.join("backups"));
        self.dialog = backups.unsaved().map(Dialog::Recover);
        self.safety.backups = Some(backups);
        self.prefabs = prefabs::load_all(&folder.join("prefabs"));
        self.groups = Groups::load(folder.join("groups.json"));
        self.favorites = Favorites::load(folder.join("favorites.json"));
        let (kept, preferences) = Kept::load(folder.join("preferences.json"));
        (self.kept, self.view) = (kept, preferences.view);
        self.scroll_moves = preferences.scroll_moves;
        self.simple = preferences.simple;
        self.language = preferences.language;
        self.drops_change_room = preferences.drops_change_room;
        self.placed = preferences.placed;
        self.layout = preferences.layout.repaired();
        self.recent = Recent::load(folder.join("recent.json"));
        self.playing.folder = Some(folder);
    }

    /// Where Summit keeps its own files.
    pub fn folder(&self) -> Option<PathBuf> {
        self.playing.folder.clone()
    }

    /// Work that goes on between the actions of the user.
    pub fn keep_up(&mut self, ctx: &egui::Context) {
        let assets = self.assets.as_ref();
        if self.map.as_mut().is_some_and(|map| map.review(assets, REVIEW_TIME)) {
            ctx.request_repaint();
        }
        if self.watch_images() {
            ctx.request_repaint_after(Duration::from_secs(1));
        }
        let Some(map) = &self.map else { return };
        if self.checks.update(map.document(), self.assets.as_ref()) {
            ctx.request_repaint_after(CHECK_AFTER);
        }
        if !self.read_only() {
            let kept = self.safety.update(map);
            if kept.is_err() {
                self.report("Backup not written", kept);
            }
            if self.has_unsaved_changes() {
                ctx.request_repaint_after(BACKUP_EVERY);
            }
        }
        self.follow_test(ctx);
    }

    pub fn read_only(&self) -> bool {
        self.reference.as_ref().is_some_and(|reference| reference.shown)
    }

    // Tests

    pub fn play(&mut self, from: PlayFrom) {
        self.keep_text();
        let Some(assets) = &self.assets else {
            self.error = Some("Tests need the Celeste folder".to_string());
            return;
        };
        let Some(map) = self.map.as_ref().filter(|map| !map.rooms.is_empty()) else { return };
        let (room, position) = match from {
            PlayFrom::Beginning => (map.first_room(), None),
            PlayFrom::Room => (self.current_room, None),
            PlayFrom::Cursor => {
                let cursor = self.pointer.and_then(|p| Some((p, map.room_at(p)?)));
                let Some((p, room)) = cursor else { return };
                let at = p - map.rooms[room].bounds.min;
                (room, Some((at.x.round(), at.y.round())))
            }
        };
        let start = Start { room: map.rooms[room].name.clone(), position };
        let game = find_game(&assets.content_dir);
        let mut document = map.document().clone();
        if self.is_game_map() {
            chapters::keep_rules(&mut document, &map.name());
        }
        let test = Playtest::start(&document, &map.name(), start, &assets.mods_dir(), game);
        match test {
            Ok(test) => {
                self.finish_test();
                self.playing.test = Some(test);
                self.error = None;
            }
            Err(e) => drop(self.report("Test not started", Err(e))),
        }
    }

    fn follow_test(&mut self, ctx: &egui::Context) {
        let Some(test) = &mut self.playing.test else { return };
        test.update();
        if let Status::Failed(reason) = &test.status {
            self.error = Some(format!("Test not started: {reason}"));
            self.playing.test = None;
            return;
        }
        if test.is_over() {
            self.finish_test();
            bring_to_front();
            return;
        }
        ctx.request_repaint_after(Duration::from_millis(100));
    }

    pub fn finish_test(&mut self) {
        let Some(test) = self.playing.test.take() else { return };
        if test.recording.samples.len() < 2 {
            return;
        }
        if let Some(folder) = self.recordings_folder() {
            let saved = test.recording.save(&folder).map(drop);
            self.report("Recording not saved", saved);
        }
        self.load_recordings();
        self.layout.show(Panel::Test);
        let last = test.recording.samples.last().map(|sample| sample.room.clone());
        let room = self.map.iter().flat_map(|map| &map.rooms).position(|room| Some(&room.name) == last.as_ref());
        if let Some(room) = room {
            self.go_to_room(room);
            self.focus_requested = true;
        }
    }

    fn recordings_folder(&self) -> Option<PathBuf> {
        Some(self.playing.folder.as_ref()?.join("playtests"))
    }

    pub fn load_recordings(&mut self) {
        let folder = self.recordings_folder();
        let map = self.map.as_ref().map(MapFile::name);
        self.playing.recordings = folder
            .zip(map)
            .map(|(folder, map)| recording::list(&folder, &map))
            .unwrap_or_default();
    }

    /// Adds a recording sent by someone who tried the map.
    pub fn import_recording(&mut self, path: &Path) {
        let Some(map) = self.map.as_ref().map(MapFile::name) else { return };
        let imported = Recording::open(path).and_then(|mut recording| {
            recording.map = map;
            let folder = self.recordings_folder().ok_or_else(|| io::Error::other("No folder"))?;
            recording.save(&folder).map(drop)
        });
        if self.report("Recording not imported", imported) {
            self.load_recordings();
            self.view.tests = true;
        }
    }

    // Problems

    pub fn show_problem(&mut self, problem: &Problem) {
        let Some(room) = problem.room else { return };
        self.go_to_room(room);
        self.focus_requested = true;
        self.tool = if problem.item.is_some() { Tool::Select } else { self.tool };
        let parts = problem.item.map(|item| Part { item, node: None });
        self.selection.set(room, parts.into_iter().collect());
    }

    pub fn fix_problem(&mut self, problem: &Problem) {
        let Some(fix) = &problem.fix else { return };
        let room = problem.room.unwrap_or_default();
        match fix {
            Fix::AddSpawn => {
                self.edit("Add spawn", |document| {
                    let Some(level) = document.level_mut(room) else { return };
                    let (x, y) = problems::spawn_position(level);
                    items::add(level, Layer::Entities, json!({
                        "__name": "player", "isDefaultSpawn": false, "x": x, "y": y,
                    }));
                });
            }
            Fix::Renumber => {
                self.edit("Renumber", |document| document.level_mut(room).map(problems::renumber));
            }
            Fix::RenameRoom => {
                self.edit("Rename room", |document| {
                    let name = document.levels[room]["name"].as_str().unwrap_or_default();
                    let free = rooms::free_name(document, name.trim_start_matches("lvl_"));
                    if let Some(level) = document.level_mut(room) {
                        level["name"] = format!("lvl_{free}").into();
                    }
                });
            }
            Fix::RemoveItem => {
                let Some(item) = problem.item else { return };
                self.edit("Remove object", |document| {
                    let level = document.level_mut(room)?;
                    items::remove(level, &[Part { item, node: None }]);
                    Some(())
                });
                self.forget_missing();
            }
            Fix::AddDependency { name, version } => {
                let Some(project) = self.project() else { return };
                let added = project.add_dependency(name, version);
                self.report("Dependency not added", added);
            }
        }
        self.checks.check_again();
    }

    // Projects

    pub fn project(&self) -> Option<Project> {
        Project::of_map(&self.map.as_ref()?.path, &self.assets.as_ref()?.mods_dir())
    }

    /// Files of the mod of the map go before those of other mods.
    pub fn work_in_project_of(&mut self, map: &Path) {
        let Some(assets) = &mut self.assets else { return };
        let project = Project::of_map(map, &assets.mods_dir());
        assets.mods.work_in(project.map(|project| project.folder));
        assets.reload_portraits();
        self.watch = Default::default();
    }

    /// Dependencies the manifest lacks, with the versions installed here.
    pub fn missing_dependencies(&self) -> Vec<(String, String)> {
        let Some((project, map)) = self.project().zip(self.map.as_ref()) else { return Vec::new() };
        self.missing_for(&project, problems::used_mods(map.document(), &self.checks.known))
    }

    /// Those of every map, as they are saved.
    fn missing_in_mod(&self, project: &Project) -> Vec<(String, String)> {
        let documents = project.maps().into_iter().filter_map(|map| Some(Document::new(read_map(&map).ok()?)));
        let used = documents.flat_map(|document| problems::used_mods(&document, &self.checks.known));
        self.missing_for(project, used.collect())
    }

    fn missing_for(&self, project: &Project, used: BTreeSet<String>) -> Vec<(String, String)> {
        let version = |name: &str| {
            let module = self.assets.as_ref().and_then(|assets| assets.mods.module(name));
            module.map_or_else(|| "1.0.0".to_string(), |module| module.version.clone())
        };
        let missing = project.missing_dependencies(&used).into_iter();
        missing.map(|name| (name.clone(), version(&name))).collect()
    }

    pub fn create_project(&mut self, form: &NewProject) -> bool {
        let Some(mods_dir) = self.assets.as_ref().map(CelesteAssets::mods_dir) else {
            self.error = Some("Projects need the Celeste folder".to_string());
            return false;
        };
        match Project::create(&mods_dir, &form.author, &form.title) {
            Ok((_, map)) => {
                let content = self.map.as_ref().filter(|_| form.with_map).map(|map| {
                    let mut document = map.document().clone();
                    if self.is_game_map() {
                        chapters::keep_rules(&mut document, &map.name());
                    }
                    document.to_value()
                });
                let written = content.map_or(Ok(()), |content| write_map(&content, &map));
                if !self.report("Map not copied in the mod", written) {
                    return false;
                }
                self.request(Action::Open(map));
                true
            }
            Err(e) => {
                self.report("Project not created", Err(e));
                false
            }
        }
    }

    /// Saves, declares what is missing and packs the mod.
    pub fn export_project(&mut self, target: &Path) {
        let Some(project) = self.project() else { return };
        if self.has_unsaved_changes() && !self.save() {
            return;
        }
        let exported = self
            .missing_in_mod(&project)
            .iter()
            .try_for_each(|(name, version)| project.add_dependency(name, version))
            .and_then(|()| project.export(target));
        self.report("Mod not exported", exported);
    }

    // References and versions

    pub fn open_reference(&mut self, path: &Path) {
        let opened = MapFile::open(path, self.assets.as_ref());
        match opened {
            Ok(map) => self.show_reference(map),
            Err(e) => drop(self.report("Map not opened", Err(e))),
        }
    }

    fn show_reference(&mut self, map: MapFile) {
        if self.read_only() {
            self.toggle_reference();
        }
        let room = map.first_room();
        self.reference = Some(Reference { map, room, camera: Camera::default(), shown: false });
        self.toggle_reference();
        self.focus_requested = true;
    }

    /// Switches between the map being edited and the reference.
    pub fn toggle_reference(&mut self) {
        self.cancel_gesture();
        let Some((reference, map)) = self.reference.as_mut().zip(self.map.as_mut()) else { return };
        std::mem::swap(&mut reference.map, map);
        std::mem::swap(&mut reference.room, &mut self.current_room);
        std::mem::swap(&mut reference.camera, &mut self.camera);
        reference.shown = !reference.shown;
        self.selection.clear();
        self.checks.check_again();
        self.reveal_requested = true;
    }

    pub fn close_reference(&mut self) {
        if self.read_only() {
            self.toggle_reference();
        }
        self.reference = None;
    }

    /// Puts back the room on display from the reference, or adds it when it is gone.
    pub fn restore_room(&mut self) {
        let Some(level) = self.level(self.current_room).cloned() else { return };
        self.close_reference();
        let name = level["name"].clone();
        let restored = self.edit("Restore room", |document| {
            match document.levels.iter().position(|level| level["name"] == name) {
                Some(room) => {
                    document.levels[room] = std::sync::Arc::new(level);
                    room
                }
                None => rooms::insert(document, level),
            }
        });
        if let Some(room) = restored {
            self.go_to_room(room);
            self.focus_requested = true;
        }
    }

    pub fn restore_map(&mut self) {
        let Some(document) = self.map.as_ref().map(|map| map.document().clone()) else { return };
        self.close_reference();
        self.edit("Restore version", |current| *current = document);
        self.forget_missing();
    }

    pub fn recover(&mut self, unsaved: &Unsaved) {
        let recovered = read_map(&unsaved.backup).map(|data| {
            let assets = self.assets.as_ref();
            self.show_map(MapFile::new(&unsaved.map, Document::new(data), assets));
        });
        self.report("Work not recovered", recovered);
    }

    // Decor

    pub fn import_background(&mut self, path: &Path) {
        let imported = read_map(path).map(|data| {
            let source = Document::new(data);
            self.edit("Import background", |document| styles::import(document, &source));
            self.style = None;
        });
        self.report("Background not imported", imported);
    }

    // Prefabs

    pub fn save_prefab(&mut self, name: &str) {
        let Some(objects) = self.selected_objects() else { return };
        self.store_prefab(Prefab::new(name, objects));
    }

    fn store_prefab(&mut self, prefab: Prefab) {
        if let Some(folder) = &self.playing.folder {
            let saved = prefab.save(&folder.join("prefabs"));
            self.report("Prefab not saved", saved);
        }
        self.prefabs.insert(prefab.name.clone(), prefab);
    }

    pub fn place_prefab(&mut self, name: &str) {
        let Some(prefab) = self.prefabs.get(name) else { return };
        let Some(room) = self.current_room() else { return };
        let middle = self.camera.to_map(self.canvas_rect.center()) - room.bounds.min;
        let copy = now() * 1000 + self.map.as_ref().map_or(0, |m| m.history.past().len() as u64);
        let objects = placed_at(prefab.instantiate(copy), middle, 8.0);
        self.add_objects("Place prefab", self.current_room, objects);
    }

    /// Prefab and copy the selection belongs to.
    pub fn selected_prefab(&self) -> Option<(String, String)> {
        self.selected_items().first().and_then(|(_, item)| prefabs::origin(item))
    }

    /// Makes the selected copy the model, and brings the others up to date.
    pub fn update_prefab(&mut self) {
        let Some((name, copy)) = self.selected_prefab() else { return };
        let Some(old) = self.prefabs.get(&name).cloned() else { return };
        let Some(level) = self.level(self.selection.room) else { return };
        let new = Prefab::new(&name, prefabs::objects_of(level, &copy));
        self.edit("Update prefab", |document| prefabs::update_copies(document, &old, &new));
        self.store_prefab(new);
    }

    pub fn map_settings(&self) -> Value {
        let root = self.map.as_ref().map(|map| &map.document().root);
        root.and_then(|root| child(root, "meta")).cloned().unwrap_or_else(|| json!({}))
    }

    pub fn reload_tilesets(&mut self) {
        let Some((assets, map)) = self.assets.as_mut().zip(self.map.as_mut()) else { return };
        let loaded = assets.use_tilesets_of(&map.document().root);
        map.reload_assets(Some(assets));
        self.error = loaded.err();
    }

    /// Every use of the selected object's kind, in the whole map.
    pub fn select_similar(&mut self) -> usize {
        let Some((id, item)) = self.selected_items().first().map(|(id, i)| (*id, (*i).clone())) else {
            return 0;
        };
        let room = self.selection.room;
        let Some(level) = self.level(room) else { return 0 };
        let key = if id.layer.kind().is_some() { "__name" } else { "texture" };
        let found: Vec<Part> = children(child(level, id.layer.element()))
            .iter()
            .enumerate()
            .filter(|(_, other)| other[key] == item[key])
            .map(|(index, _)| Part { item: items::ItemId { index, ..id }, node: None })
            .collect();
        let count = found.len();
        self.selection.set(room, found);
        count
    }

    /// Rooms using each kind of object, most used first.
    pub fn uses_of(&self, name: &str) -> Vec<(usize, usize)> {
        let Some(map) = &self.map else { return Vec::new() };
        let mut uses: HashMap<usize, usize> = HashMap::new();
        for (room, level) in map.document().levels.iter().enumerate() {
            for layer in [Layer::Entities, Layer::Triggers] {
                let items = children(child(level, layer.element()));
                let count = items.iter().filter(|item| item["__name"] == name).count();
                if count > 0 {
                    *uses.entry(room).or_default() += count;
                }
            }
        }
        let mut uses: Vec<(usize, usize)> = uses.into_iter().collect();
        uses.sort_by_key(|&(room, count)| (std::cmp::Reverse(count), room));
        uses
    }

    pub fn focus_on(&mut self, rect: Rect) {
        self.camera.frame(rect, self.canvas_rect);
    }

    pub fn set_style_attribute(&mut self, key: &str, value: Value) {
        let Some((side, index)) = self.style else { return };
        let label = say("Change background {}", &[&key]);
        if let Some(map) = self.map.as_mut() {
            map.begin(&label);
            map.history.merge_with_previous();
        }
        self.edit(&label, |document| {
            if let Some(style) = styles::get_mut(document, side, index) {
                style[key] = match value.as_f64() {
                    Some(number) if value.is_f64() => tidy_number(number as f32),
                    _ => value,
                };
            }
        });
        self.commit();
    }
}

/// Shows the editor again once the game is left. Only macOS apps can ask for it here.
fn bring_to_front() {
    let program = std::env::current_exe().unwrap_or_default();
    let app = program.ancestors().find(|path| path.extension().is_some_and(|e| e == "app"));
    if let Some(app) = app {
        let _ = std::process::Command::new("open").arg(app).status();
    }
}
