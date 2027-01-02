pub mod art;
pub mod camera;
pub mod catalog;
pub mod categories;
pub mod chapters;
pub mod characters;
pub mod clipboard;
pub mod contents;
mod edit;
pub mod families;
pub mod flights;
pub mod groups;
pub mod guide;
pub mod layout;
pub mod plans;
pub mod preferences;
pub mod recent;
pub mod shortcuts;
pub mod shots;
pub mod favorites;
pub mod selection;
pub mod texts;
pub mod transitions;
pub mod workspace;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use eframe::egui::{self, Key, Modifiers, Pos2, Rect};
use log::warn;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::language::{self, t};
use crate::play::profile;
use crate::app::camera::Camera;
use crate::app::catalog::{Catalog, Shape};
use crate::app::categories::Category;
use crate::app::contents::Contents;
use crate::app::art::Watch;
use crate::app::flights::Known;
use crate::app::shots::Shots;
use crate::app::favorites::Favorites;
use crate::app::groups::Groups;
use crate::app::guide::Guide;
use crate::app::layout::{Layout, Side as WindowSide};
use crate::app::plans::Plans;
use crate::app::preferences::{Kept, Preferences};
use crate::app::recent::Recent;
use crate::app::selection::Selection;
use crate::app::shortcuts::{Area, LastCopy};
use crate::app::texts::Writing;
use crate::config::keybindings::{InputBinding, KeyBindings};
use crate::app::workspace::{Checks, Dialog, Playing, Reference, Safety};
use crate::data::uploads;
use crate::data::assets::{config_dir, save_install_dir, CelesteAssets};
use crate::map::chapters::keep_rules;
use crate::map::file::{read_map, MapFile};
use crate::map::items::{Layer, TileLayer};
use crate::map::prefabs::Prefab;
use crate::map::room::Room;
use crate::map::styles::Side;
use crate::ui::picture::Picture;
use crate::ui::tools::{self, Gesture, Tool};
use crate::ui::transitions::Gallery;
#[cfg(target_os = "macos")]
use crate::ui::system_menus::{self, SystemMenus};
use crate::ui::docks::{self, Docks};
use crate::ui::context::{self, Opened};
use crate::ui::{canvas, dialogs, lesson, panels, start, theme, tilesets, toolbar};

const ZOOM_STEP: f32 = 1.2;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ViewOptions {
    pub all_rooms: bool,
    pub fg_tiles: bool,
    pub bg_tiles: bool,
    pub fg_decals: bool,
    pub bg_decals: bool,
    pub entities: bool,
    pub triggers: bool,
    pub grid: bool,
    pub labels: bool,
    pub hitboxes: bool,
    pub plans: bool,
    /// Lines from switches to what they open.
    pub links: bool,
    /// What the game would frame around the cursor, decor included.
    pub player: bool,
    pub tests: bool,
    /// Where the selected object can send the player.
    pub flights: bool,
}

impl Default for ViewOptions {
    fn default() -> Self {
        Self {
            all_rooms: true,
            fg_tiles: true,
            bg_tiles: true,
            fg_decals: true,
            bg_decals: true,
            entities: true,
            triggers: true,
            grid: true,
            labels: true,
            hitboxes: false,
            plans: true,
            links: true,
            player: false,
            tests: false,
            flights: false,
        }
    }
}

/// Something that would lose unsaved changes.
pub enum Action {
    Open(PathBuf),
    /// Goes back to the start screen.
    Close,
    /// Opens the guided first room.
    Learn,
    Quit,
}

/// The object that the next click puts in the room.
#[derive(Clone)]
pub struct Placing {
    pub name: String,
    pub layer: Layer,
    pub shape: Shape,
    pub nodes: usize,
    pub item: Value,
}

pub struct CelesteMapEditor {
    pub map: Option<MapFile>,
    pub current_room: usize,
    /// Rooms selected together, when there are several.
    pub chosen_rooms: Vec<usize>,
    pub groups: Groups,
    pub contents: Contents,
    pub plans: Plans,
    pub shots: Shots,
    watch: Watch,
    pub flights: Known,
    pub assets: Option<CelesteAssets>,
    pub catalog: Catalog,
    pub key_bindings: KeyBindings,
    pub view: ViewOptions,
    pub camera: Camera,
    pub canvas_rect: Rect,
    pub canvas_blocked: bool,
    pub focus_requested: bool,
    pub reveal_requested: bool,
    /// Cursor position in map pixels, when over the canvas.
    pub pointer: Option<Pos2>,
    pub last_pointer: Option<Pos2>,

    pub tool: Tool,
    /// Tools used last, the current one first.
    pub last_tools: [Tool; 2],
    pub area: Option<Area>,
    pub last_copy: Option<LastCopy>,
    pub gesture: Option<Gesture>,
    pub selection: Selection,
    pub tile_layer: TileLayer,
    tiles: [char; 2],
    pub brush_size: i32,
    pub outline_only: bool,
    pub regular_shape: bool,
    pub pixel_precision: bool,
    /// Objects dropped over another room go in it, rather than asking.
    pub drops_change_room: bool,
    /// Names of the objects placed lately, by layer, latest first.
    pub placed: Vec<(String, String)>,
    /// Objects just dropped over another room, until something else is done.
    pub dropped: Option<Selection>,
    pub placing: Option<Placing>,
    pub library_layer: Layer,
    /// What the objects to place are for, all of them when there is none.
    pub category: Option<Category>,
    pub search: String,
    pub search_focus: bool,
    pub favorites: Favorites,

    pub dialog: Option<Dialog>,
    pub guide: Option<Guide>,
    /// What a right click opened.
    pub context: Option<Opened>,
    /// What was copied last, which menus can paste.
    pub copied: Option<String>,
    pub reference: Option<Reference>,
    pub playing: Playing,
    pub checks: Checks,
    pub safety: Safety,
    pub prefabs: BTreeMap<String, Prefab>,
    pub writing: Writing,
    /// Which of the languages of the game the texts of the mod are written in.
    pub texts_in: usize,
    pub gallery: Gallery,
    pub style: Option<(Side, usize)>,
    pub error: Option<String>,
    /// A word on what just worked, shown for a moment.
    pub notice: Option<(String, Instant)>,
    pub recent: Recent,
    pub scroll_moves: bool,
    /// Only the tools and settings that most maps need are on display.
    pub simple: bool,
    /// The language chosen in Summit, the one of the game otherwise.
    pub language: Option<String>,
    pub layout: Layout,
    pub docks: Docks,
    /// Leaves the whole window to the map and the tools.
    pub panels_hidden: bool,
    pub room_search: String,
    kept: Kept,
    pub picture: Option<Picture>,
    /// A picture of the map is to be kept for the start screen.
    pub preview_due: bool,
    pub pending: Option<Action>,
    quitting: bool,
    #[cfg(target_os = "macos")]
    pub system_menus: Option<SystemMenus>,
}

impl Default for CelesteMapEditor {
    fn default() -> Self {
        Self {
            map: None,
            current_room: 0,
            chosen_rooms: Vec::new(),
            groups: Groups::default(),
            contents: Contents::default(),
            plans: Plans::default(),
            shots: Shots::default(),
            watch: Watch::default(),
            flights: Known::default(),
            assets: None,
            catalog: Catalog::default(),
            key_bindings: KeyBindings::default(),
            view: ViewOptions::default(),
            camera: Camera::default(),
            canvas_rect: Rect::NOTHING,
            canvas_blocked: false,
            focus_requested: false,
            reveal_requested: false,
            pointer: None,
            last_pointer: None,
            tool: Tool::default(),
            last_tools: [Tool::default(); 2],
            area: None,
            last_copy: None,
            gesture: None,
            selection: Selection::default(),
            tile_layer: TileLayer::Foreground,
            tiles: ['3', '1'],
            brush_size: 1,
            outline_only: false,
            regular_shape: false,
            pixel_precision: false,
            drops_change_room: false,
            placed: Vec::new(),
            dropped: None,
            placing: None,
            library_layer: Layer::Entities,
            category: None,
            search: String::new(),
            search_focus: false,
            favorites: Favorites::default(),
            dialog: None,
            guide: None,
            context: None,
            copied: None,
            reference: None,
            playing: Playing::default(),
            checks: Checks::default(),
            safety: Safety::default(),
            prefabs: BTreeMap::new(),
            writing: Writing::default(),
            texts_in: 0,
            gallery: Gallery::default(),
            style: None,
            error: None,
            notice: None,
            recent: Recent::default(),
            scroll_moves: false,
            simple: false,
            language: None,
            layout: Layout::default(),
            docks: Docks::default(),
            panels_hidden: false,
            room_search: String::new(),
            kept: Kept::default(),
            picture: None,
            preview_due: false,
            pending: None,
            quitting: false,
            #[cfg(target_os = "macos")]
            system_menus: None,
        }
    }
}

impl CelesteMapEditor {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply(&cc.egui_ctx);
        let mut editor = Self {
            key_bindings: KeyBindings::load(),
            ..Self::default()
        };
        editor.use_assets(CelesteAssets::load_installed(&cc.egui_ctx));
        editor.use_folder(config_dir());
        editor.speak(&cc.egui_ctx);
        editor
    }

    /// Uses the chosen language, or else the one that the game is in.
    pub fn speak(&self, ctx: &egui::Context) {
        let of_game = || profile::language(&profile::player_saves(self.assets.as_ref()?.content_dir.parent()?));
        language::choose(&self.language.clone().or_else(of_game).unwrap_or_default());
        self.use_fonts(ctx);
    }

    fn use_assets(&mut self, assets: Option<CelesteAssets>) {
        self.catalog = assets.as_ref().map(Catalog::load).unwrap_or_default();
        self.checks = Checks::new(assets.as_ref());
        self.contents = Contents::default();
        self.plans.forget_pictures();
        self.assets = assets;
        if let Some(map) = &mut self.map {
            map.reload_assets(self.assets.as_ref());
        }
    }

    pub fn current_room(&self) -> Option<&Room> {
        self.map.as_ref()?.rooms.get(self.current_room)
    }

    pub fn go_to_room(&mut self, room: usize) {
        self.reveal_requested |= self.current_room != room;
        self.current_room = room;
    }

    /// Room and tile under the cursor, among the rooms on display.
    pub fn hovered_cell(&self) -> Option<(&Room, (usize, usize))> {
        let p = self.pointer?;
        let room = match self.view.all_rooms {
            true => self.map.as_ref()?.rooms.iter().find(|room| room.contains(p)),
            false => self.current_room(),
        }?;
        Some((room, room.fg.cell_at(p)?))
    }

    pub fn tile(&self) -> char {
        self.tile_of(self.tile_layer)
    }

    pub fn tile_of(&self, layer: TileLayer) -> char {
        self.tiles[layer as usize]
    }

    pub fn set_tile(&mut self, tile: char) {
        self.tiles[self.tile_layer as usize] = tile;
    }

    /// Runs the action, or asks first when it would lose unsaved changes.
    pub fn request(&mut self, action: Action) {
        if self.has_unsaved_changes() {
            self.pending = Some(action);
            return;
        }
        self.run(action);
    }

    pub fn resume_pending(&mut self) {
        if let Some(action) = self.pending.take() {
            self.run(action);
        }
    }

    pub fn save(&mut self) -> bool {
        self.keep_text();
        let result = self.map.as_mut().map_or(Ok(()), MapFile::save);
        self.saved(result)
    }

    pub fn save_as(&mut self, path: &Path) -> bool {
        if self.assets.as_ref().is_some_and(|assets| path.starts_with(assets.maps_dir())) {
            self.error = Some("That folder holds the game's own maps, pick another one".to_string());
            return false;
        }
        let chapter = self.is_game_map();
        let result = self.map.as_mut().map_or(Ok(()), |map| {
            let stem = map.name();
            if chapter {
                map.edit("Chapter rules", None, |document| keep_rules(document, &stem));
            }
            map.save_as(path)
        });
        self.saved(result)
    }

    fn saved(&mut self, result: std::io::Result<()>) -> bool {
        if result.is_ok() {
            self.safety.forget_unsaved();
            self.remember_room();
            self.preview_due = true;
            if let Some(path) = self.map.as_ref().map(|map| map.path.clone()) {
                self.work_in_project_of(&path);
            }
            self.tell("Saved");
        }
        self.report("Map not saved", result)
    }

    pub fn set_key_bindings(&mut self, bindings: KeyBindings) {
        if bindings == self.key_bindings {
            return;
        }
        let saved = bindings.save();
        self.key_bindings = bindings;
        self.report("Key bindings not saved", saved);
    }

    /// Keys chosen by the user never do anything else on top.
    pub fn is_bound(&self, key: Key, held: Modifiers) -> bool {
        let keys = &self.key_bindings;
        let bound = match held.command || held.ctrl {
            true => vec![keys.save, keys.open],
            false => vec![keys.pan, keys.place_block, keys.remove_block, keys.zoom_in, keys.zoom_out],
        };
        bound.contains(&InputBinding::Key(key))
    }

    pub fn load_assets(&mut self, install_dir: &Path, ctx: &egui::Context) {
        let loaded =
            CelesteAssets::load(install_dir, ctx).map(|assets| self.use_assets(Some(assets)));
        if self.report("Celeste not loaded", loaded) {
            let saved = save_install_dir(install_dir);
            self.report("Celeste folder not remembered", saved);
        }
    }

    /// Whether the menus are in the bar of the system rather than in the window.
    pub fn has_system_menus(&self) -> bool {
        #[cfg(target_os = "macos")]
        return self.system_menus.is_some();
        #[cfg(not(target_os = "macos"))]
        false
    }

    /// Keeps the press that dismisses a menu from also editing the map.
    pub fn block_canvas(&mut self, overlay_open: bool, ctx: &egui::Context) {
        let still_pressed = ctx.input().pointer.any_down();
        let overlay_open = overlay_open || self.pending.is_some() || self.dialog.is_some() || self.context.is_some();
        self.canvas_blocked = overlay_open || (self.canvas_blocked && still_pressed);
    }

    pub fn is_game_map(&self) -> bool {
        let Some((map, assets)) = self.map.as_ref().zip(self.assets.as_ref()) else { return false };
        map.path.starts_with(assets.maps_dir())
    }

    pub fn has_unsaved_changes(&self) -> bool {
        self.map.as_ref().is_some_and(|map| map.is_modified())
    }

    fn run(&mut self, action: Action) {
        self.keep_text();
        let recovery_offered = matches!(self.dialog, Some(Dialog::Recover(_)));
        if !recovery_offered {
            self.safety.forget_unsaved();
        }
        self.remember_room();
        match action {
            Action::Open(path) => self.open(&path),
            Action::Close => self.close(),
            Action::Learn => self.start_guide(),
            Action::Quit => self.quitting = true,
        }
    }

    /// Opens a map dropped on the window. Images become a tileset when drawing tiles, or else decals.
    fn open_dropped(&mut self, ctx: &egui::Context) {
        let dropped = ctx.input().raw.dropped_files.clone().into_iter().filter_map(|file| file.path);
        let (maps, others): (Vec<PathBuf>, Vec<PathBuf>) =
            dropped.partition(|path| path.extension().is_some_and(|e| e == "bin"));
        if let Some(path) = maps.into_iter().next() {
            self.request(Action::Open(path));
            return;
        }
        let is_image = |path: &PathBuf| path.extension().is_some_and(|e| e.eq_ignore_ascii_case("png"));
        let images: Vec<PathBuf> = others.into_iter().filter(is_image).collect();
        if images.is_empty() || self.map.is_none() {
            return;
        }
        if self.tool.paints_tiles() {
            tilesets::make_from(self, &images[0]);
        } else if let Some(name) = self.import_decals(&images) {
            self.place_decal(&name);
        }
    }

    fn open(&mut self, path: &Path) {
        let opened = read_map(path).map(|data| {
            self.work_in_project_of(path);
            let tilesets = self.assets.as_mut().map_or(Ok(()), |a| a.use_tilesets_of(&data));
            self.show_map(MapFile::opened(path, data, self.assets.as_ref()));
            let last = self.recent.room_of(path).map(String::from);
            let rooms = self.map.iter().flat_map(|map| &map.rooms);
            let last = last.and_then(|last| rooms.into_iter().position(|room| room.name == last));
            self.current_room = last.unwrap_or(self.current_room);
            self.recent.add(path, None);
            self.preview_due = true;
            tilesets
        });
        match opened {
            Ok(Err(problem)) => self.error = Some(problem),
            opened => drop(self.report("Map not opened", opened.map(drop))),
        }
    }

    fn close(&mut self) {
        self.finish_test();
        self.leave_map();
        self.map = None;
        self.checks.open = false;
        self.checks.problems.clear();
        self.checks.check_again();
    }

    /// Forgets what only makes sense for the map that was open.
    fn leave_map(&mut self) {
        self.chosen_rooms.clear();
        self.groups.leave_map();
        self.area = None;
        self.last_copy = None;
        self.reference = None;
        self.style = None;
        self.selection = Selection::default();
        self.gesture = None;
        self.keep_text();
        self.writing = Writing::default();
        self.room_search.clear();
    }

    pub fn show_map(&mut self, map: MapFile) {
        self.leave_map();
        (self.plans.held, self.plans.chosen) = (None, None);
        self.guide = None;
        self.current_room = map.first_room();
        self.map = Some(map);
        self.focus_requested = true;
        self.reveal_requested = true;
    }

    fn keep_preferences(&mut self) {
        // What is only useful for a while does not come back by surprise.
        let view = ViewOptions { player: false, tests: false, ..self.view.clone() };
        let layout = self.layout.clone();
        let (scroll_moves, drops_change_room) = (self.scroll_moves, self.drops_change_room);
        let placed = self.placed.clone();
        let (simple, language) = (self.simple, self.language.clone());
        self.kept.update(&Preferences { view, scroll_moves, drops_change_room, layout, simple, language, placed });
    }

    /// Notes the room being worked on, to come back to it.
    fn remember_room(&mut self) {
        let room = self.current_room().map(|room| room.name.clone());
        if let Some((map, room)) = self.map.as_ref().zip(room).filter(|_| !self.read_only()) {
            self.recent.add(&map.path.clone(), Some(&room));
        }
    }

    pub fn tell(&mut self, notice: &str) {
        self.notice = Some((t(notice).to_string(), Instant::now()));
    }

    pub fn report(&mut self, failure: &str, result: std::io::Result<()>) -> bool {
        self.error = result.err().map(|e| {
            warn!("{failure}: {e}");
            format!("{}: {}", t(failure), t(&e.to_string()))
        });
        self.error.is_none()
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.wants_keyboard_input() || self.pending.is_some() || self.dialog.is_some() {
            return;
        }
        let pressed = |binding: &InputBinding, with_command: bool| {
            let input = ctx.input();
            let command = input.modifiers.command || input.modifiers.ctrl;
            matches!(binding, InputBinding::Key(key) if input.key_pressed(*key))
                && command == with_command
        };

        if pressed(&self.key_bindings.zoom_in, false) {
            self.camera.zoom_by(ZOOM_STEP, self.canvas_rect.center());
        }
        if pressed(&self.key_bindings.zoom_out, false) {
            self.camera.zoom_by(1.0 / ZOOM_STEP, self.canvas_rect.center());
        }
        if pressed(&self.key_bindings.save, true) {
            dialogs::save_map(self);
        }
        if pressed(&self.key_bindings.open, true) {
            dialogs::pick_map(self);
        }
        if self.map.is_some() {
            tools::handle_keys(self, ctx);
        }
    }

    pub fn show(&mut self, ctx: &egui::Context) {
        let before_all = uploads::reserve(ctx);
        self.handle_shortcuts(ctx);
        if self.tool != self.last_tools[0] {
            self.last_tools = [self.tool, self.last_tools[0]];
        }
        self.open_dropped(ctx);
        self.keep_preferences();
        self.keep_up(ctx);
        panels::menu_bar(self, ctx);
        panels::error_bar(self, ctx);
        panels::status_bar(self, ctx);
        panels::notice(self, ctx);
        panels::problem_list(self, ctx);
        docks::side(self, ctx, WindowSide::Left);
        toolbar::show(self, ctx);
        docks::side(self, ctx, WindowSide::Right);
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(theme::CANVAS))
            .show(ctx, |ui| match self.map {
                Some(_) => canvas::show(self, ui),
                None => start::show(self, ui),
            });
        docks::floating(self, ctx);
        lesson::show(self, ctx);
        context::show(self, ctx);
        dialogs::show(self, ctx);
        dialogs::unsaved_changes(self, ctx);
        if let Some(assets) = &self.assets {
            assets.atlas.send_images(before_all);
        }
    }
}

impl eframe::App for CelesteMapEditor {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        #[cfg(target_os = "macos")]
        system_menus::update(self, ctx);
        self.show(ctx);
        if self.quitting {
            frame.close();
        }
    }

    fn on_close_event(&mut self) -> bool {
        if !self.quitting {
            self.request(Action::Quit);
        }
        self.quitting
    }
}
