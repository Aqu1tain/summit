//! The menus of the editor, shown by the system on macOS and in the window elsewhere.

use eframe::egui::{self, vec2, Align2, Rounding, Sense, Stroke, TextStyle, Ui};

use crate::app::recent;
use crate::app::workspace::Dialog;
use crate::app::{Action, CelesteMapEditor, ViewOptions};
use crate::ui::dialogs::{
    export_mod, pick_celeste_dir, pick_map, pick_recording, pick_reference, save_map, save_map_as,
    save_picture,
};
use crate::ui::theme::{HAIRLINE, HOVERED, TEXT, TEXT_MUTED};
use crate::ui::tools;

const ZOOM_STEP: f32 = 1.2;
const RECENT: usize = 6;
const ROW: f32 = 28.0;
const WIDTH: f32 = 208.0;
const EDGE: f32 = 6.0;
const TEXT_INSET: f32 = 12.0;
const CHECK_COLUMN: f32 = 20.0;

type Run = Box<dyn Fn(&mut CelesteMapEditor, &egui::Context)>;

pub struct Item {
    pub label: String,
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
    let mut menus = vec![Menu { title: "File", entries: file(editor) }];
    if editor.map.is_some() {
        menus.push(Menu { title: "Edit", entries: edit(editor) });
    }
    menus.push(Menu { title: "View", entries: view(editor) });
    menus
}

fn item(
    label: impl Into<String>,
    enabled: bool,
    run: impl Fn(&mut CelesteMapEditor, &egui::Context) + 'static,
) -> Entry {
    Entry::Item(Item { label: label.into(), enabled, checked: None, run: Box::new(run) })
}

fn check(
    label: &str,
    checked: bool,
    run: impl Fn(&mut CelesteMapEditor, &egui::Context) + 'static,
) -> Entry {
    let run = Box::new(run);
    Entry::Item(Item { label: label.to_string(), enabled: true, checked: Some(checked), run })
}

fn file(editor: &CelesteMapEditor) -> Vec<Entry> {
    let has_map = editor.map.is_some();
    let current = editor.map.as_ref().map(|map| &map.path);
    let recent = editor.recent.maps().filter(|map| Some(*map) != current).take(RECENT);
    let mut entries = vec![
        item("New project…", true, |editor, _| {
            editor.dialog = Some(Dialog::NewProject(Default::default()));
        }),
        item("Open…", true, |editor, _| pick_map(editor)),
        Entry::Line,
        item("Save", has_map, |editor, _| {
            save_map(editor);
        }),
        item("Save as…", has_map, |editor, _| {
            save_map_as(editor);
        }),
        item("Export mod…", has_map, |editor, _| export_mod(editor)),
        item("Picture of the room…", has_map, |editor, _| save_picture(editor, false)),
        item("Picture of the map…", has_map, |editor, _| save_picture(editor, true)),
        Entry::Line,
        item("Map settings…", has_map, |editor, _| editor.dialog = Some(Dialog::MapSettings)),
        item("Earlier versions…", has_map, |editor, _| editor.dialog = Some(Dialog::Versions)),
        item("Reference map…", has_map, |editor, _| pick_reference(editor)),
        Entry::Line,
        item("Celeste folder…", true, pick_celeste_dir),
        Entry::Line,
        item("Quit", true, |editor, _| editor.request(Action::Quit)),
    ];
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
        Some(label) => item(format!("{verb} {}", label.to_lowercase()), true, run),
        None => item(verb, false, run),
    };
    let selected = !editor.selection.is_empty();
    vec![
        named("Undo", history.and_then(|h| h.undo_label()), |editor, _| editor.undo()),
        named("Redo", history.and_then(|h| h.redo_label()), |editor, _| editor.redo()),
        Entry::Line,
        item("Copy", selected, |editor, ctx| tools::copy(editor, ctx)),
        item("Group", selected, |editor, _| editor.group_selection()),
        item("Ungroup", selected, |editor, _| editor.ungroup_selection()),
        item("Duplicate", selected, |editor, _| tools::duplicate(editor)),
        item("Delete", selected, |editor, _| tools::delete_selection(editor)),
        item("Select all", true, |editor, _| tools::select_all(editor)),
        Entry::Line,
        check("Move by pixels", editor.pixel_precision, |editor, _| {
            editor.pixel_precision = !editor.pixel_precision;
        }),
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
        option!(editor, "Player view", player),
        option!(editor, "Hitboxes", hitboxes),
        check("Test results", editor.view.tests, |editor, _| {
            editor.view.tests = !editor.view.tests;
            editor.load_recordings();
        }),
        item("Import test…", true, |editor, _| pick_recording(editor)),
        Entry::Line,
        check("Scrolling moves the view", editor.scroll_moves, |editor, _| {
            editor.scroll_moves = !editor.scroll_moves;
        }),
        item("Zoom in", true, |editor, _| zoom(editor, ZOOM_STEP)),
        item("Zoom out", true, |editor, _| zoom(editor, 1.0 / ZOOM_STEP)),
        item("Actual size", true, |editor, _| {
            editor.camera.zoom_to(1.0, editor.canvas_rect.center());
        }),
        item("Fit room", true, |editor, _| editor.focus_requested = true),
        Entry::Line,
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

fn entries(ui: &mut Ui, entries: Vec<Entry>) -> Option<Run> {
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
    let (rect, _) = ui.allocate_exact_size(vec2(WIDTH, 13.0), Sense::hover());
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
    row.clicked()
}
