//! The menus of the editor, shown by the system on macOS and in the window elsewhere.

use eframe::egui::{self, vec2, Align2, Rounding, Sense, Stroke, TextStyle, Ui, Vec2};

use crate::language::{self, t};
use crate::app::layout::{Layout, Panel};
use crate::app::recent;
use crate::app::workspace::{Dialog, PlayFrom};
use crate::app::{Action, CelesteMapEditor, ViewOptions};
use crate::ui::dialogs::{
    export_mod, pick_celeste_dir, pick_map, pick_recording, pick_reference, save_map, save_map_as,
    save_picture,
};
use crate::ui::theme::{HAIRLINE, HOVERED, TEXT, TEXT_MUTED};
use crate::ui::{tilesets, tools};
use crate::ui::widgets::paint_keys;

const ZOOM_STEP: f32 = 1.2;
const RECENT: usize = 6;
const ROW: f32 = 28.0;
const LINE: f32 = 13.0;
const WIDTH: f32 = 264.0;
const EDGE: f32 = 6.0;
const TEXT_INSET: f32 = 12.0;
const CHECK_COLUMN: f32 = 20.0;

pub type Run = Box<dyn Fn(&mut CelesteMapEditor, &egui::Context)>;

pub struct Item {
    pub label: String,
    /// How to do it from the keyboard, like `Shift Cmd G`.
    pub keys: String,
    pub enabled: bool,
    pub checked: Option<bool>,
    pub run: Run,
}

pub enum Entry {
    Item(Item),
    Line,
}

pub struct Menu {
    pub title: &'static str,
    pub entries: Vec<Entry>,
}

pub fn all(editor: &CelesteMapEditor) -> Vec<Menu> {
    let mut menus = vec![Menu { title: t("File"), entries: file(editor) }];
    if editor.map.is_some() {
        menus.push(Menu { title: t("Edit"), entries: edit(editor) });
    }
    menus.push(Menu { title: t("View"), entries: view(editor) });
    if editor.map.is_some() {
        menus.push(Menu { title: t("Play"), entries: play(editor) });
    }
    if editor.map.is_some() {
        menus.push(Menu { title: t("Window"), entries: window(editor) });
    }
    menus.push(Menu { title: t("Help"), entries: help() });
    menus
}

pub fn item(
    label: impl Into<String>,
    enabled: bool,
    run: impl Fn(&mut CelesteMapEditor, &egui::Context) + 'static,
) -> Entry {
    let keys = String::new();
    let label = t(&label.into()).to_string();
    Entry::Item(Item { label, keys, enabled, checked: None, run: Box::new(run) })
}

/// Shows how to do the same from the keyboard.
pub fn with(keys: impl Into<String>, mut entry: Entry) -> Entry {
    if let Entry::Item(item) = &mut entry {
        item.keys = keys.into();
    }
    entry
}

fn check(
    label: &str,
    checked: bool,
    run: impl Fn(&mut CelesteMapEditor, &egui::Context) + 'static,
) -> Entry {
    let (keys, run) = (String::new(), Box::new(run));
    Entry::Item(Item { label: t(label).to_string(), keys, enabled: true, checked: Some(checked), run })
}

fn file(editor: &CelesteMapEditor) -> Vec<Entry> {
    let has_map = editor.map.is_some();
    let current = editor.map.as_ref().map(|map| &map.path);
    let recent = editor.recent.maps().filter(|map| Some(*map) != current).take(RECENT);
    let keys = &editor.key_bindings;
    let mut entries = vec![
        with("Cmd N", item("New project…", true, |editor, _| {
            editor.dialog = Some(Dialog::NewProject(Default::default()));
        })),
        with(format!("Cmd {}", keys.open), item("Open…", true, |editor, _| pick_map(editor))),
        Entry::Line,
        with(format!("Cmd {}", keys.save), item("Save", has_map, |editor, _| {
            save_map(editor);
        })),
        item("Save as…", has_map, |editor, _| {
            save_map_as(editor);
        }),
        item("Export mod…", has_map, |editor, _| export_mod(editor)),
        item("Picture of the room…", has_map, |editor, _| save_picture(editor, false)),
        item("Picture of the map…", has_map, |editor, _| save_picture(editor, true)),
        Entry::Line,
        item("Chapters and mod…", has_map, |editor, _| editor.dialog = Some(Dialog::Chapters(None))),
        item("Map settings…", has_map, |editor, _| editor.dialog = Some(Dialog::MapSettings)),
        item("New tileset…", has_map, |editor, _| tilesets::make(editor)),
        item("Transition…", has_map, |editor, _| editor.dialog = Some(Dialog::Transition(None))),
        item("Earlier versions…", has_map, |editor, _| editor.dialog = Some(Dialog::Versions)),
        item("Reference map…", has_map, |editor, _| pick_reference(editor)),
        item("Background from another map…", has_map, |editor, _| {
            editor.dialog = Some(Dialog::PickBackground);
        }),
        Entry::Line,
        with("Cmd W", item("Close map", has_map, |editor, _| editor.request(Action::Close))),
        Entry::Line,
        item("Celeste folder…", true, pick_celeste_dir),
    ];
    if !editor.has_system_menus() {
        entries.push(Entry::Line);
        entries.push(item("Quit", true, |editor, _| editor.request(Action::Quit)));
    }
    let recent = recent.map(|map| {
        let (name, folder) = recent::labels(map);
        let map = map.clone();
        item(format!("{name}  ({folder})"), true, move |editor, _| {
            editor.request(Action::Open(map.clone()));
        })
    });
    let after_open = 2;
    entries.splice(after_open..after_open, recent.collect::<Vec<_>>());
    entries
}

fn edit(editor: &CelesteMapEditor) -> Vec<Entry> {
    let history = editor.map.as_ref().map(|map| &map.history);
    let named = |verb: &str, label: Option<&str>, run: fn(&mut CelesteMapEditor, &egui::Context)| match label {
        Some(label) => item(language::with_step(verb, label), true, run),
        None => item(verb, false, run),
    };
    let selected = !editor.selection.is_empty();
    vec![
        with("Cmd Z", named("Undo", history.and_then(|h| h.undo_label()), |editor, _| editor.undo())),
        with("Shift Cmd Z", named("Redo", history.and_then(|h| h.redo_label()), |editor, _| editor.redo())),
        Entry::Line,
        with("Cmd C", item("Copy", selected, tools::copy)),
        with("Cmd D", item("Duplicate", selected, |editor, _| tools::duplicate(editor))),
        with("Delete", item("Delete", selected, |editor, _| tools::delete_selection(editor))),
        with("Cmd A", item("Select all", true, |editor, _| tools::select_all(editor))),
        item("Select all alike", selected, |editor, _| {
            editor.select_similar();
        }),
        Entry::Line,
        with("Cmd G", item("Group", selected, |editor, _| editor.group_selection())),
        with("Shift Cmd G", item("Ungroup", selected, |editor, _| editor.ungroup_selection())),
        Entry::Line,
        with("R", item("Rotate", selected, |editor, _| tools::transform(editor, "rotate", 1.0))),
        with("Shift H", item("Flip across", selected, |editor, _| tools::transform(editor, "flip", 0.0))),
        with("Shift V", item("Flip down", selected, |editor, _| tools::transform(editor, "flip", 1.0))),
        with("F", item("Change decal side", selected, |editor, _| editor.swap_decals())),
        with("N", item("Add node", selected, |editor, _| tools::add_node(editor))),
        Entry::Line,
        item("Move to the room below", editor.room_under_selection().is_some(), |editor, _| {
            if let Some(room) = editor.room_under_selection() {
                editor.move_to_room(room);
            }
        }),
        check("Dropped objects change room", editor.drops_change_room, |editor, _| {
            editor.drops_change_room = !editor.drops_change_room;
        }),
        Entry::Line,
        item("Duplicate room", true, |editor, _| editor.duplicate_rooms()),
        item("Fix problems", !editor.checks.problems.is_empty(), |editor, _| editor.checks.open = true),
        with("X", check("Move by pixels", editor.pixel_precision, |editor, _| {
            editor.pixel_precision = !editor.pixel_precision;
        })),
    ]
}

/// An entry that turns an option of the view on and off.
macro_rules! option {
    ($editor:ident, $label:literal, $option:ident) => {
        check($label, $editor.view.$option, |editor, _| {
            let ViewOptions { $option, .. } = &mut editor.view;
            *$option = !*$option;
        })
    };
}

fn view(editor: &CelesteMapEditor) -> Vec<Entry> {
    vec![
        option!(editor, "All rooms", all_rooms),
        option!(editor, "Foreground tiles", fg_tiles),
        option!(editor, "Background tiles", bg_tiles),
        option!(editor, "Foreground decals", fg_decals),
        option!(editor, "Background decals", bg_decals),
        option!(editor, "Entities", entities),
        option!(editor, "Triggers", triggers),
        option!(editor, "Grid", grid),
        option!(editor, "Room names", labels),
        Entry::Line,
        with("C", option!(editor, "Player view", player)),
        option!(editor, "Hitboxes", hitboxes),
        option!(editor, "Plans", plans),
        option!(editor, "Links between objects", links),
        option!(editor, "Jumps from the selection", flights),
        Entry::Line,
        check("Simple mode", editor.simple, |editor, _| editor.simple = !editor.simple),
        check("Scrolling moves the view", editor.scroll_moves, |editor, _| {
            editor.scroll_moves = !editor.scroll_moves;
        }),
        with(editor.key_bindings.zoom_in.to_string(), item("Zoom in", true, |editor, _| zoom(editor, ZOOM_STEP))),
        with(editor.key_bindings.zoom_out.to_string(), item("Zoom out", true, |editor, _| {
            zoom(editor, 1.0 / ZOOM_STEP)
        })),
        item("Actual size", true, |editor, _| {
            editor.camera.zoom_to(1.0, editor.canvas_rect.center());
        }),
        with("Z", item("Fit selection or room", true, |editor, _| editor.show_work())),
        item("Fit map", true, |editor, _| editor.show_map_whole()),
    ]
}

fn play(editor: &CelesteMapEditor) -> Vec<Entry> {
    let testing = editor.playing.test.is_some();
    vec![
        with("F5", item("Play this room", true, |editor, _| editor.play(PlayFrom::Room))),
        with("Shift F5", item("Play from the beginning", true, |editor, _| editor.play(PlayFrom::Beginning))),
        with("F6", item("Play from the mouse", true, |editor, _| editor.play(PlayFrom::Cursor))),
        item("Stop test", testing, |editor, _| editor.finish_test()),
        Entry::Line,
        check("Test results", editor.view.tests, |editor, _| {
            editor.view.tests = !editor.view.tests;
            editor.load_recordings();
        }),
        item("Import test…", true, |editor, _| pick_recording(editor)),
    ]
}

/// Panels that are shown, and how to bring the closed ones back.
fn window(editor: &CelesteMapEditor) -> Vec<Entry> {
    let toggle = |panel: Panel| {
        check(panel.title(), editor.layout.is_open(panel), move |editor, _| {
            // Behind the others, a panel is brought to the front rather than closed.
            match editor.layout.group(panel).front() == Some(panel) {
                true => editor.layout.close(panel),
                false => editor.layout.show(panel),
            }
        })
    };
    let mut entries: Vec<Entry> = Panel::ALL.into_iter().map(toggle).collect();
    entries.push(Entry::Line);
    entries.push(with("H", check("Hide panels", editor.panels_hidden, |editor, _| {
        editor.panels_hidden = !editor.panels_hidden;
    })));
    entries.push(item("Reset panels", true, |editor, _| editor.layout = Layout::default()));
    entries
}

fn help() -> Vec<Entry> {
    vec![
        item("First steps", true, |editor, _| editor.request(Action::Learn)),
        with("?", item("Keyboard shortcuts", true, |editor, _| editor.dialog = Some(Dialog::Shortcuts))),
        with("Cmd K", item("Command palette", true, |editor, _| {
            editor.dialog = Some(Dialog::Palette(Default::default()));
        })),
        item("Language…", true, |editor, _| editor.dialog = Some(Dialog::Language)),
        item("Key bindings…", true, |editor, _| editor.dialog = Some(Dialog::KeyBindings)),
    ]
}

fn zoom(editor: &mut CelesteMapEditor, factor: f32) {
    editor.camera.zoom_by(factor, editor.canvas_rect.center());
}

/// Shows the menus in the window. Returns whether one is open.
pub fn show(editor: &mut CelesteMapEditor, ui: &mut Ui) -> bool {
    let mut open = false;
    let mut chosen = None;
    for menu in all(editor) {
        ui.menu_button(menu.title, |ui| {
            open = true;
            if let Some(run) = entries(ui, menu.entries) {
                chosen = Some(run);
            }
        });
    }
    if let Some(run) = chosen {
        run(editor, ui.ctx());
    }
    open
}

/// How large a list of entries is.
pub fn size(entries: &[Entry]) -> Vec2 {
    let heights = entries.iter().map(|entry| if matches!(entry, Entry::Line) { LINE } else { ROW });
    vec2(WIDTH, heights.sum::<f32>() + EDGE * 2.0)
}

pub fn entries(ui: &mut Ui, entries: Vec<Entry>) -> Option<Run> {
    ui.set_width(WIDTH);
    ui.spacing_mut().item_spacing.y = 0.0;
    ui.add_space(EDGE);
    let checks = entries.iter().any(|entry| matches!(entry, Entry::Item(Item { checked: Some(_), .. })));
    let inset = TEXT_INSET + if checks { CHECK_COLUMN } else { 0.0 };
    let mut chosen = None;
    for entry in entries {
        match entry {
            Entry::Line => line(ui),
            Entry::Item(item) if row(ui, &item, inset) => {
                chosen = Some(item.run);
                if item.checked.is_none() {
                    ui.close_menu();
                }
            }
            Entry::Item(_) => {}
        }
    }
    ui.add_space(EDGE);
    chosen
}

fn line(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(WIDTH, LINE), Sense::hover());
    let across = rect.shrink2(vec2(TEXT_INSET, 0.0)).x_range();
    ui.painter().hline(across, rect.center().y, Stroke::new(1.0, HAIRLINE));
}

fn row(ui: &mut Ui, item: &Item, inset: f32) -> bool {
    let sense = if item.enabled { Sense::click() } else { Sense::hover() };
    let (rect, row) = ui.allocate_exact_size(vec2(WIDTH, ROW), sense);
    if item.enabled && (row.hovered() || row.has_focus()) {
        let highlight = rect.shrink2(vec2(EDGE, 0.0));
        ui.painter().rect_filled(highlight, Rounding::same(4.0), HOVERED);
    }
    let color = if item.enabled { TEXT } else { TEXT_MUTED.linear_multiply(0.6) };
    let font = TextStyle::Body.resolve(ui.style());
    let left = rect.left_center();
    if item.checked == Some(true) {
        ui.painter().text(left + vec2(TEXT_INSET, 0.0), Align2::LEFT_CENTER, "✔", font.clone(), color);
    }
    ui.painter().text(left + vec2(inset, 0.0), Align2::LEFT_CENTER, &item.label, font, color);
    if item.enabled {
        paint_keys(ui.painter(), &item.keys, rect.right_center() - vec2(TEXT_INSET, 0.0));
    }
    row.clicked()
}
