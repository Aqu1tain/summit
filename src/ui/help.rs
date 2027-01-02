//! Every shortcut at a glance.

use eframe::egui::{self, vec2, RichText, Ui};

use crate::language::t;
use crate::app::workspace::Dialog;
use crate::app::CelesteMapEditor;
use crate::ui::theme::{TEXT, TEXT_SECONDARY};
use crate::ui::tools::Tool;
use crate::ui::widgets::{dialog, keys_width, show_keys};

const COLUMN: f32 = 288.0;
const GAP: f32 = 32.0;
const LINE: f32 = 24.0;

type Section = (&'static str, &'static [(&'static str, &'static str)]);

const COLUMNS: [&[Section]; 3] = [
    &[("Draw", &[
        ("Right drag", "Erase"),
        ("Right click", "What can be done here"),
        ("I", "Pick what is under the mouse"),
        ("T", "Switch front and back tiles"),
        ("- +", "Brush size"),
        ("Shift", "Outline only"),
        ("Alt", "Square or circle"),
        ("Alt click", "Fill: replace in the whole room"),
    ])],
    &[
        ("Objects", &[
            ("Cmd F", "Find an object to place"),
            ("1 to 9", "Favorites"),
            ("Esc", "Put back what is being placed"),
            ("Shift drag", "Place a trail"),
            ("Double click", "Select all alike"),
            ("Alt drag", "Move a copy"),
            ("Cmd D", "Duplicate, same step again"),
            ("Arrows", "Move by a tile"),
            ("X", "Move by pixels"),
            ("R", "Rotate"),
            ("Shift H", "Flip across"),
            ("Shift V", "Flip down"),
            ("F", "Front or back decal"),
            ("N", "Add a node"),
            ("Cmd G", "Group"),
            ("Shift Cmd G", "Ungroup"),
            ("Cmd A", "Select all"),
        ]),
    ],
    &[
        ("Move around", &[
            ("Space", "Hold to pan"),
            ("Alt Arrows", "Next room over"),
            ("Z", "Fit the selection or the room"),
            ("C", "See as the player"),
            ("H", "Hide the panels"),
            ("Tab", "Reference map"),
        ]),
        ("Test", &[
            ("F5", "Play this room"),
            ("Shift F5", "Play from the beginning"),
            ("F6", "Play from the mouse"),
        ]),
        ("Map", &[
            ("Cmd K", "Any command, room or object"),
            ("Cmd W", "Close and go back to the start"),
            ("Cmd Z", "Undo"),
            ("Shift Cmd Z", "Redo"),
            ("?", "This list"),
        ]),
    ],
];

pub fn show(editor: &mut CelesteMapEditor, ctx: &egui::Context) {
    let width = COLUMN * 3.0 + GAP * 2.0;
    let open = dialog(ctx, "Keyboard shortcuts", width, |ui| {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing = vec2(GAP, 0.0);
            for (i, sections) in COLUMNS.iter().enumerate() {
                ui.vertical(|ui| {
                    ui.set_width(COLUMN);
                    if i == 0 {
                        title(ui, "Tools");
                        for tool in Tool::ALL {
                            line(ui, &format!("{:?}", tool.key()), tool.label());
                        }
                        line(ui, "S", "Last tool");
                        ui.add_space(16.0);
                    }
                    for (name, lines) in *sections {
                        title(ui, name);
                        for (keys, what) in *lines {
                            line(ui, keys, what);
                        }
                        ui.add_space(16.0);
                    }
                });
            }
        });
    });
    if open {
        editor.dialog = Some(Dialog::Shortcuts);
    }
}

fn title(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(t(text)).color(TEXT));
    ui.add_space(4.0);
}

fn line(ui: &mut Ui, keys: &str, what: &str) {
    ui.allocate_ui(vec2(COLUMN, LINE), |ui| {
        ui.set_min_size(vec2(COLUMN, LINE));
        ui.horizontal(|ui| {
            ui.label(RichText::new(t(what)).color(TEXT_SECONDARY));
            ui.add_space((ui.available_width() - keys_width(ui, keys) - GAP).max(0.0));
            show_keys(ui, keys);
        });
    });
}
