//! Runs Lönn plugins: how entities look, which ones exist and how they can be edited.

mod files;
mod syntax;

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::ops::Range;
use std::rc::Rc;
use std::time::{Duration, Instant};

use log::{debug, warn};
use mlua::{
    Function, HookTriggers, Lua, LuaOptions, LuaSerdeExt, StdLib, Table, Value as LuaValue,
    Variadic, VmState,
};
use serde::Deserialize;
use serde_json::Value;

use crate::data::celeste_atlas::Atlas;
use crate::data::mods::Mods;
use crate::plugins::files::PluginFiles;

const HOST: &str = include_str!("../../assets/host/host.lua");
const RECORD_LENGTH: usize = 19;

pub struct Plugins {
    lua: Lua,
    host: Table,
    warnings: Rc<RefCell<BTreeMap<String, usize>>>,
    deadline: Deadline,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Entity,
    Trigger,
}

/// A room as the plugins see it.
pub struct PluginRoom(Table);

#[derive(Debug, Clone, Deserialize)]
pub struct Placement {
    pub id: String,
    pub name: String,
    pub description: String,
    #[serde(default, deserialize_with = "string_list")]
    pub mods: Vec<String>,
    pub shape: String,
    pub item: Value,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Field {
    pub key: String,
    pub label: String,
    pub help: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub minimum: Option<f64>,
    pub maximum: Option<f64>,
    pub editable: bool,
    pub options: Option<Vec<FieldOption>>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct FieldOption {
    pub label: String,
    pub value: Value,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Effect {
    pub id: String,
    pub name: String,
    pub data: Value,
    pub foreground: bool,
    pub background: bool,
    #[serde(default, deserialize_with = "string_list")]
    pub mods: Vec<String>,
}

/// What a plugin asked to draw, in order, for the item at `item`.
#[derive(Debug, Clone, PartialEq)]
pub struct Drawn {
    pub item: usize,
    pub depth: f32,
    pub color: [f32; 4],
    pub shape: Shape,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    Sprite { id: usize, region: [f32; 4], position: [f32; 2], rotation: f32, scale: [f32; 2], origin: [f32; 2] },
    Line { from: [f32; 2], to: [f32; 2], width: f32 },
    Circle { center: [f32; 2], radius: f32, filled: bool },
    Text { position: [f32; 2], text: String },
    /// Tiles with a border of two cells around them, only there to connect to.
    Tiles { position: [f32; 2], tiles: Vec<Vec<char>>, background: bool },
}

type Deadline = Rc<Cell<Option<Instant>>>;

const LOAD_TIME: Duration = Duration::from_secs(30);
const CALL_TIME: Duration = Duration::from_secs(1);
const CHECK_EVERY: u32 = 10_000;

pub type TilesetNames = Vec<(String, char)>;

impl Plugins {
    pub fn load(
        mods: Rc<Mods>,
        atlas: Rc<Atlas>,
        tilesets: [TilesetNames; 2],
    ) -> mlua::Result<Self> {
        let lua = interpreter();
        restrict(&lua)?;
        let deadline = stop_when_late(&lua)?;

        let warnings = Rc::new(RefCell::new(BTreeMap::new()));
        let files = Rc::new(PluginFiles::new(mods.clone()));
        install_files(&lua, files)?;
        install_queries(&lua, atlas, tilesets, warnings.clone())?;

        let host: Table = lua.load(HOST).set_name("host").eval()?;
        let list = lua.create_table()?;
        for plugin in mods.iter().filter(|m| m.files_under("Loenn/").next().is_some()) {
            let entry = lua.create_table()?;
            entry.set("folder", plugin.id.as_str())?;
            entry.set("path", plugin.path.to_string_lossy().into_owned())?;
            list.push(entry)?;
        }
        deadline.set(Some(Instant::now() + LOAD_TIME));
        host.get::<Function>("load")?.call::<()>(list)?;
        deadline.set(None);
        Ok(Self { lua, host, warnings, deadline })
    }

    /// Messages from plugins that failed, with how often they did.
    pub fn warnings(&self) -> Vec<(String, usize)> {
        self.warnings.borrow().iter().map(|(text, count)| (text.clone(), *count)).collect()
    }

    /// Every object that has a plugin, with the mods it comes from.
    pub fn known(&self, kind: Kind) -> Vec<(String, Vec<String>)> {
        let list: Option<Vec<Table>> = self.call("known", kind.key());
        let parse = |entry: Table| Some((entry.get("name").ok()?, entry.get("mods").ok()?));
        list.unwrap_or_default().into_iter().filter_map(parse).collect()
    }

    pub fn counts(&self) -> (usize, usize, usize) {
        self.call("counts", ()).unwrap_or_default()
    }

    pub fn room(&self, level: &Value) -> Option<PluginRoom> {
        let level = self.to_lua(level)?;
        self.call("decodeRoom", level).map(PluginRoom)
    }

    pub fn draw(&self, room: &PluginRoom, entities: Range<usize>) -> Vec<Drawn> {
        let arguments = (&room.0, entities.start + 1, entities.end);
        self.call("draw", arguments).map(parse_drawn).unwrap_or_default()
    }

    pub fn draw_one(&self, room: &PluginRoom, item: &Value) -> Vec<Drawn> {
        let Some(item) = self.item(item) else { return Vec::new() };
        self.call("drawOne", (&room.0, item)).map(parse_drawn).unwrap_or_default()
    }

    /// Rects of an item then of its nodes, relative to the room.
    pub fn selection(&self, room: &PluginRoom, kind: Kind, item: &Value) -> Vec<[f32; 4]> {
        let Some(item) = self.item(item) else { return Vec::new() };
        let flat: Vec<f32> =
            self.call("selection", (&room.0, kind.key(), item)).unwrap_or_default();
        flat.chunks_exact(4).map(|r| [r[0], r[1], r[2], r[3]]).collect()
    }

    /// Same as `selection`, for every item of the room.
    pub fn selections(&self, room: &PluginRoom, kind: Kind) -> Vec<Vec<[f32; 4]>> {
        let flat: Vec<f32> = self.call("selections", (&room.0, kind.key())).unwrap_or_default();
        let mut items = Vec::new();
        let mut rest = flat.as_slice();
        while let Some((&count, tail)) = rest.split_first() {
            let (rects, tail) = tail.split_at((count as usize * 4).min(tail.len()));
            items.push(rects.chunks_exact(4).map(|r| [r[0], r[1], r[2], r[3]]).collect());
            rest = tail;
        }
        items
    }

    /// Label and color of every trigger of the room.
    pub fn triggers(&self, room: &PluginRoom) -> Vec<(String, [f32; 3])> {
        let (texts, colors): (Vec<String>, Vec<f32>) =
            self.call("triggers", &room.0).unwrap_or_default();
        let colors = colors.chunks_exact(3).map(|c| [c[0], c[1], c[2]]);
        texts.into_iter().zip(colors).collect()
    }

    pub fn placements(&self, kind: Kind) -> Vec<Placement> {
        let list: Option<Vec<Table>> = self.call("placements", kind.key());
        let parse = |table: Table| {
            let id: String = table.get("id").unwrap_or_default();
            self.lua
                .from_value(LuaValue::Table(table))
                .map_err(|e| warn!("Skipped placement {id}: {e}"))
                .ok()
        };
        list.unwrap_or_default().into_iter().filter_map(parse).collect()
    }

    pub fn fields(&self, kind: Kind, item: &Value) -> Vec<Field> {
        let Some(item) = self.item(item) else { return Vec::new() };
        self.parse_list(self.call("fields", (kind.key(), item)))
    }

    pub fn effects(&self) -> Vec<Effect> {
        self.parse_list(self.call("effects", ()))
    }

    pub fn effect_fields(&self, style: &Value) -> Vec<Field> {
        let Some(style) = self.item(style) else { return Vec::new() };
        self.parse_list(self.call("effectFields", style))
    }

    pub fn node_limits(&self, kind: Kind, item: &Value) -> (i32, i32) {
        let limits = self.item(item).and_then(|item| self.call("nodeLimits", (kind.key(), item)));
        limits.unwrap_or_default()
    }

    pub fn resizable(&self, kind: Kind, item: &Value) -> [bool; 2] {
        let sides: Option<(bool, bool)> =
            self.item(item).and_then(|item| self.call("resizable", (kind.key(), item)));
        sides.map_or([false; 2], |(horizontal, vertical)| [horizontal, vertical])
    }

    pub fn minimum_size(&self, kind: Kind, item: &Value) -> [f32; 2] {
        let size: Option<(f32, f32)> =
            self.item(item).and_then(|item| self.call("minimumSize", (kind.key(), item)));
        size.map_or([8.0; 2], |(width, height)| [width, height])
    }

    /// Lets the plugin flip, rotate or otherwise change an item. `None` when it refuses.
    pub fn edit(
        &self,
        room: &PluginRoom,
        kind: Kind,
        item: &Value,
        action: &str,
        arguments: [LuaArgument; 2],
    ) -> Option<Value> {
        let item = self.item(item)?;
        let [a, b] = arguments.map(|argument| match argument {
            LuaArgument::Flag(flag) => LuaValue::Boolean(flag),
            LuaArgument::Number(number) => LuaValue::Number(number),
        });
        let (changed, item): (bool, Table) =
            self.call("edit", (&room.0, kind.key(), item, 0, action, a, b))?;
        if !changed {
            return None;
        }
        let encoded: LuaValue = self.call("encodeItem", item)?;
        self.lua.from_value(encoded).ok()
    }

    fn item(&self, item: &Value) -> Option<Table> {
        let item = self.to_lua(item)?;
        self.call("decodeItem", item)
    }

    fn to_lua(&self, value: &Value) -> Option<LuaValue> {
        let options = mlua::SerializeOptions::new()
            .serialize_none_to_null(false)
            .serialize_unit_to_null(false)
            .set_array_metatable(false);
        self.lua.to_value_with(value, options).ok()
    }

    fn parse_list<T: for<'de> Deserialize<'de>>(&self, list: Option<Vec<LuaValue>>) -> Vec<T> {
        let parse = |value| self.lua.from_value(value).map_err(|e| debug!("Plugin data: {e}")).ok();
        list.unwrap_or_default().into_iter().filter_map(parse).collect()
    }

    fn call<R: mlua::FromLuaMulti>(&self, name: &str, args: impl mlua::IntoLuaMulti) -> Option<R> {
        self.deadline.set(Some(Instant::now() + CALL_TIME));
        let result = self.host.get::<Function>(name).and_then(|f| f.call(args));
        self.deadline.set(None);
        result
            .map_err(|e| {
                let message = e.to_string();
                let first_line = message.lines().next().unwrap_or_default();
                *self.warnings.borrow_mut().entry(first_line.to_string()).or_default() += 1;
            })
            .ok()
    }
}

pub enum LuaArgument {
    Flag(bool),
    Number(f64),
}

impl Kind {
    pub fn key(self) -> &'static str {
        match self {
            Self::Entity => "entities",
            Self::Trigger => "triggers",
        }
    }
}

/// Left without its compiler, which would run loops without ever checking the time.
fn interpreter() -> Lua {
    let libraries = StdLib::TABLE
        | StdLib::STRING
        | StdLib::MATH
        | StdLib::BIT
        | StdLib::PACKAGE
        | StdLib::OS
        | StdLib::DEBUG;
    // SAFETY: `debug` is the only unsafe library here, plugins use it to find their own path.
    unsafe { Lua::unsafe_new_with(libraries, LuaOptions::default()) }
}

/// Plugins are stopped past the deadline, or one that never ends would freeze the editor.
/// The host gives each object a budget of its own with `__budget`.
fn stop_when_late(lua: &Lua) -> mlua::Result<Deadline> {
    let deadline = Deadline::default();
    let checked = deadline.clone();
    lua.set_global_hook(HookTriggers::new().every_nth_instruction(CHECK_EVERY), move |_, _| {
        match checked.get().is_some_and(|deadline| Instant::now() > deadline) {
            true => Err(mlua::Error::runtime("took too long and was stopped")),
            false => Ok(VmState::Continue),
        }
    })?;
    let granted = deadline.clone();
    let budget = move |_: &Lua, milliseconds: u64| {
        granted.set(Some(Instant::now() + Duration::from_millis(milliseconds)));
        Ok(())
    };
    lua.globals().set("__budget", lua.create_function(budget)?)?;
    Ok(deadline)
}

/// Plugins get no access to the disk, processes or native libraries.
fn restrict(lua: &Lua) -> mlua::Result<()> {
    lua.load(
        r#"
        os = {time = os.time, clock = os.clock, date = os.date}
        package.loadlib, package.cpath, package.path = nil, "", ""
        package.loaders = {package.loaders[1]}
        dofile, loadfile = nil, nil
        "#,
    )
    .exec()
}

fn install_files(lua: &Lua, files: Rc<PluginFiles>) -> mlua::Result<()> {
    let globals = lua.globals();

    let shared = files.clone();
    globals.set("__vfs_kind", lua.create_function(move |_, path: String| Ok(shared.kind(&path)))?)?;

    let shared = files.clone();
    let list = lua.create_function(move |_, (path, recursive): (String, bool)| {
        Ok(shared.list(&path, recursive))
    })?;
    globals.set("__vfs_list", list)?;

    let shared = files.clone();
    let read = lua.create_function(move |lua, path: String| {
        shared.read(&path).map(|content| lua.create_string(content)).transpose()
    })?;
    globals.set("__vfs_read", read)?;

    let searcher = lua.create_function(move |lua, name: String| {
        let path = name.replace('.', "/");
        let candidates = [format!("{path}.lua"), format!("{path}/init.lua"), format!("{path}/{path}.lua")];
        for file in &candidates {
            if let Some(source) = files.read(file) {
                return load_source(lua, &source, file).map(LuaValue::Function);
            }
        }
        lua.create_string(format!("\n\tno plugin file '{path}'")).map(LuaValue::String)
    })?;
    let loaders: Table = globals.get::<Table>("package")?.get("loaders")?;
    loaders.push(searcher)
}

/// The chunk name is the bare path, which is how plugins find out where they live.
fn load_source(lua: &Lua, source: &[u8], path: &str) -> mlua::Result<Function> {
    let source = source.strip_prefix(b"\xef\xbb\xbf").unwrap_or(source);
    let load = |source: &[u8]| lua.load(source).set_name(path).into_function();
    load(source).or_else(|original| {
        let translated = syntax::to_plain_lua(&String::from_utf8_lossy(source));
        load(translated.as_bytes()).map_err(|e| mlua::Error::runtime(format!("{original}\ntranslated: {e}")))
    })
}

fn install_queries(
    lua: &Lua,
    atlas: Rc<Atlas>,
    tilesets: [TilesetNames; 2],
    warnings: Rc<RefCell<BTreeMap<String, usize>>>,
) -> mlua::Result<()> {
    let globals = lua.globals();
    globals.set("__platform", if cfg!(target_os = "macos") { "OSX" } else { "Linux" })?;
    globals.set(
        "__utf8",
        lua.create_function(|_, code: u32| Ok(char::from_u32(code).map(String::from)))?,
    )?;

    let sprite = lua.create_function(move |_, path: String| {
        let Some(id) = atlas.sprite_id(&path) else { return Ok(Variadic::new()) };
        let sprite = atlas.sprite_by_id(id);
        let (size, trim, frame) = (sprite.size, sprite.trim, sprite.frame_size);
        Ok(Variadic::from_iter([
            id as f64,
            size.x as f64,
            size.y as f64,
            -trim.x as f64,
            -trim.y as f64,
            frame.x as f64,
            frame.y as f64,
        ]))
    })?;
    globals.set("__sprite", sprite)?;

    let names = lua.create_function(move |lua, layer: Option<String>| {
        let background = layer.as_deref() == Some("tilesBg");
        let lookup = lua.create_table()?;
        for (name, id) in &tilesets[background as usize] {
            lookup.set(name.as_str(), id.to_string())?;
        }
        Ok(lookup)
    })?;
    globals.set("__tileset_names", names)?;

    let warn = lua.create_function(move |_, message: String| {
        let line = message.lines().next().unwrap_or_default().to_string();
        *warnings.borrow_mut().entry(line).or_default() += 1;
        Ok(())
    })?;
    globals.set("__warn", warn)
}

fn parse_drawn((numbers, texts, grids): (Vec<f32>, Vec<String>, Vec<String>)) -> Vec<Drawn> {
    let parse = |record: &[f32]| {
        let v = &record[7..];
        let shape = match record[0] as u8 {
            1 => Shape::Sprite {
                id: v[0] as usize,
                region: [v[1], v[2], v[3], v[4]],
                position: [v[5], v[6]],
                rotation: v[7],
                scale: [v[8], v[9]],
                origin: [v[10], v[11]],
            },
            2 => Shape::Line { from: [v[0], v[1]], to: [v[2], v[3]], width: v[4] },
            3 => Shape::Text {
                text: texts.get((v[0] as usize).checked_sub(1)?)?.clone(),
                position: [v[1], v[2]],
            },
            4 => Shape::Tiles {
                tiles: parse_grid(grids.get((v[0] as usize).checked_sub(1)?)?, v[3] as usize),
                position: [v[1], v[2]],
                background: v[5] == 1.0,
            },
            _ => Shape::Circle { center: [v[0], v[1]], radius: v[2], filled: v[3] == 1.0 },
        };
        Some(Drawn {
            item: (record[1] as usize).checked_sub(1)?,
            depth: record[2],
            color: [record[3], record[4], record[5], record[6]],
            shape,
        })
    };
    numbers.chunks_exact(RECORD_LENGTH).filter_map(parse).collect()
}

fn parse_grid(cells: &str, width: usize) -> Vec<Vec<char>> {
    let cells: Vec<char> =
        cells.split('\u{1}').map(|cell| cell.chars().next().unwrap_or('0')).collect();
    cells.chunks(width.max(1)).map(<[char]>::to_vec).collect()
}

/// Empty Lua tables cannot tell whether they are lists.
fn string_list<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Vec<String>, D::Error> {
    let value = Value::deserialize(deserializer)?;
    let list = value.as_array().map(Vec::as_slice).unwrap_or_default();
    Ok(list.iter().filter_map(|v| v.as_str().map(String::from)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugins_that_never_end_are_stopped() {
        let lua = interpreter();
        stop_when_late(&lua).unwrap();
        let endless = "__budget(20) local ok = pcall(function() while true do end end) return ok";
        assert!(!lua.load(endless).eval::<bool>().unwrap());
        assert_eq!(lua.load("__budget(1000) return 1 + 1").eval::<i32>().unwrap(), 2);
    }

    #[test]
    fn placed_objects_keep_settings_that_are_off() {
        let plugins =
            Plugins::load(Rc::default(), Rc::default(), Default::default()).unwrap();
        let placements = plugins.placements(Kind::Entity);
        let spawn = placements.iter().find(|p| p.item["__name"] == "player").unwrap();
        assert_eq!(spawn.item["isDefaultSpawn"], false);
    }

    #[test]
    fn every_bundled_source_is_valid_once_translated() {
        let lua = Lua::new();
        let files = PluginFiles::new(Rc::default());
        let folders = ["entities", "triggers", "effects", "helpers", "structs", "utils", "consts"];
        let broken: Vec<String> = folders
            .iter()
            .flat_map(|folder| files.list(folder, true))
            .filter(|file| file.ends_with(".lua"))
            .filter_map(|file| {
                let source = files.read(&file).unwrap();
                load_source(&lua, &source, &file).err().map(|e| format!("{file}: {e}"))
            })
            .collect();
        assert!(broken.is_empty(), "{}", broken.join("\n"));
    }
}
