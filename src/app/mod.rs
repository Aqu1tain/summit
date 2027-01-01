pub mod camera;
pub mod catalog;
pub mod clipboard;
mod edit;
pub mod favorites;
pub mod selection;

use std::path::{Path, PathBuf};

use eframe::egui::{self, Pos2, Rect};
use log::warn;
use serde_json::Value;

use crate::app::camera::Camera;
use crate::app::catalog::{Catalog, Shape};
use crate::app::favorites::Favorites;
use crate::app::selection::Selection;
use crate::config::keybindings::{InputBinding, KeyBindings};
use crate::data::assets::{save_install_dir, CelesteAssets};
use crate::map::file::MapFile;
use crate::map::items::{Layer, TileLayer};
use crate::map::room::Room;
use crate::ui::tools::{self, Gesture, Tool};
use crate::ui::{canvas, dialogs, library, panels, start, theme};

const ZOOM_STEP: f32 = 1.2;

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
        }
    }
}

/// Something that would lose unsaved changes.
pub enum Action {
    Open(PathBuf),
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
    pub gesture: Option<Gesture>,
    pub selection: Selection,
    pub tile_layer: TileLayer,
    tiles: [char; 2],
    pub brush_size: i32,
    pub outline_only: bool,
    pub pixel_precision: bool,
    pub placing: Option<Placing>,
    pub library_layer: Layer,
    pub search: String,
    pub search_focus: bool,
    pub favorites: Favorites,

    pub show_key_bindings: bool,
    pub error: Option<String>,
    pub pending: Option<Action>,
    quitting: bool,
}

impl Default for CelesteMapEditor {
    fn default() -> Self {
        Self {
            map: None,
            current_room: 0,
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
            gesture: None,
            selection: Selection::default(),
            tile_layer: TileLayer::Foreground,
            tiles: ['3', '1'],
            brush_size: 1,
            outline_only: false,
            pixel_precision: false,
            placing: None,
            library_layer: Layer::Entities,
            search: String::new(),
            search_focus: false,
            favorites: Favorites::default(),
            show_key_bindings: false,
            error: None,
            pending: None,
            quitting: false,
        }
    }
}

impl CelesteMapEditor {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply(&cc.egui_ctx);
        let mut editor = Self {
            key_bindings: KeyBindings::load(),
            favorites: Favorites::load(),
            ..Self::default()
        };
        editor.use_assets(CelesteAssets::load_installed(&cc.egui_ctx));
        editor
    }

    fn use_assets(&mut self, assets: Option<CelesteAssets>) {
        self.catalog = assets.as_ref().map(Catalog::load).unwrap_or_default();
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
        self.tiles[self.tile_layer as usize]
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
        let result = self.map.as_mut().map_or(Ok(()), MapFile::save);
        self.report("Map not saved", result)
    }

    pub fn save_as(&mut self, path: &Path) -> bool {
        let result = self.map.as_mut().map_or(Ok(()), |map| map.save_as(path));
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

    pub fn load_assets(&mut self, install_dir: &Path, ctx: &egui::Context) {
        let loaded =
            CelesteAssets::load(install_dir, ctx).map(|assets| self.use_assets(Some(assets)));
        if self.report("Celeste not loaded", loaded) {
            let saved = save_install_dir(install_dir);
            self.report("Celeste folder not remembered", saved);
        }
    }

    /// Keeps the press that dismisses a menu from also editing the map.
    pub fn block_canvas(&mut self, overlay_open: bool, ctx: &egui::Context) {
        let still_pressed = ctx.input().pointer.any_down();
        let overlay_open = overlay_open || self.pending.is_some();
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
        match action {
            Action::Open(path) => self.open(&path),
            Action::Quit => self.quitting = true,
        }
    }

    fn open(&mut self, path: &Path) {
        let opened = MapFile::open(path, self.assets.as_ref()).map(|map| self.show_map(map));
        self.report("Map not opened", opened);
    }

    pub fn show_map(&mut self, map: MapFile) {
        self.current_room = map.rooms_by_name().first().copied().unwrap_or_default();
        self.map = Some(map);
        self.selection = Selection::default();
        self.gesture = None;
        self.focus_requested = true;
        self.reveal_requested = true;
    }

    pub fn report(&mut self, failure: &str, result: std::io::Result<()>) -> bool {
        self.error = result.err().map(|e| {
            warn!("{failure}: {e}");
            format!("{failure}: {e}")
        });
        self.error.is_none()
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.wants_keyboard_input() || self.pending.is_some() {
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
        self.handle_shortcuts(ctx);
        panels::menu_bar(self, ctx);
        panels::error_bar(self, ctx);
        panels::status_bar(self, ctx);
        panels::room_list(self, ctx);
        library::side_panel(self, ctx);
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(theme::CANVAS))
            .show(ctx, |ui| match self.map {
                Some(_) => canvas::show(self, ui),
                None => start::show(self, ui),
            });
        if self.show_key_bindings {
            dialogs::key_bindings(self, ctx);
        }
        dialogs::unsaved_changes(self, ctx);
    }
}

impl eframe::App for CelesteMapEditor {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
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
