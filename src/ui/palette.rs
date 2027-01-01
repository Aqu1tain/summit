use eframe::egui::{self, Align2, Key, RichText, ScrollArea, TextEdit, Vec2};

use crate::app::workspace::{Dialog, NewProject, Palette, PlayFrom};
use crate::app::{Action, CelesteMapEditor};
use crate::map::items::Layer;
use crate::ui::dialogs;
use crate::ui::theme::{window_frame, TEXT, TEXT_MUTED};
use crate::ui::tools::Tool;

const SHOWN: usize = 12;

type Run = Box<dyn FnOnce(&mut CelesteMapEditor)>;

struct Entry {
    label: String,
    detail: String,
    run: Run,
}

/// One box to reach any command, room or object by typing a few letters.
pub fn show(editor: &mut CelesteMapEditor, ctx: &egui::Context, mut palette: Palette) {
    let mut keep = true;
    let mut chosen = None;
    egui::Window::new("palette")
        .frame(window_frame(ctx))
        .title_bar(false)
        .resizable(false)
        .anchor(Align2::CENTER_TOP, Vec2::new(0.0, 96.0))
        .fixed_size([480.0, 420.0])
        .show(ctx, |ui| {
            let input = ui.add(
                TextEdit::singleline(&mut palette.query)
                    .hint_text("Command, room or object")
                    .desired_width(f32::INFINITY),
            );
            input.request_focus();
            if input.changed() {
                palette.index = 0;
            }
            let entries = entries(editor, &palette.query);
            let (down, up, enter, escape) = {
                let input = ui.input();
                (
                    input.key_pressed(Key::ArrowDown),
                    input.key_pressed(Key::ArrowUp),
                    input.key_pressed(Key::Enter),
                    input.key_pressed(Key::Escape),
                )
            };
            let last = entries.len().saturating_sub(1);
            if down {
                palette.index = (palette.index + 1).min(last);
            }
            if up {
                palette.index = palette.index.saturating_sub(1);
            }
            keep = !escape;
            ScrollArea::vertical().show(ui, |ui| {
                for (i, entry) in entries.into_iter().enumerate() {
                    let selected = i == palette.index;
                    let clicked = ui
                        .horizontal(|ui| {
                            let row = ui.selectable_label(selected, RichText::new(&entry.label).color(TEXT));
                            ui.label(RichText::new(&entry.detail).color(TEXT_MUTED));
                            row.clicked()
                        })
                        .inner;
                    if clicked || (selected && enter) {
                        chosen = Some(entry.run);
                    }
                }
            });
        });
    if let Some(run) = chosen {
        run(editor);
        return;
    }
    if keep {
        editor.dialog = Some(Dialog::Palette(palette));
    }
}

fn entries(editor: &CelesteMapEditor, query: &str) -> Vec<Entry> {
    let wanted = query.to_lowercase();
    let matches = |label: &str| {
        let label = label.to_lowercase();
        wanted.split_whitespace().all(|word| label.contains(word))
    };
    let mut found: Vec<Entry> =
        commands(editor).into_iter().filter(|entry| matches(&entry.label)).collect();
    if let Some(map) = editor.map.as_ref().filter(|_| !wanted.is_empty()) {
        let rooms = map.rooms_by_name().into_iter().filter(|&i| matches(&map.rooms[i].name));
        found.extend(rooms.take(SHOWN).map(|i| Entry {
            label: map.rooms[i].name.clone(),
            detail: "Room".to_string(),
            run: Box::new(move |editor| {
                editor.go_to_room(i);
                editor.focus_requested = true;
            }),
        }));
        for (layer, detail) in [(Layer::Entities, "Entity"), (Layer::Triggers, "Trigger")] {
            for index in editor.catalog.search(layer, query).into_iter().take(SHOWN / 2) {
                found.push(Entry {
                    label: editor.catalog.entries[index].name.clone(),
                    detail: format!("Place, {detail}"),
                    run: Box::new(move |editor| {
                        editor.library_layer = layer;
                        editor.place_entry(index);
                    }),
                });
            }
        }
    }
    found.truncate(SHOWN * 2);
    found
}

fn commands(editor: &CelesteMapEditor) -> Vec<Entry> {
    let mut entries = Vec::new();
    let mut add = |label: &str, detail: &str, run: fn(&mut CelesteMapEditor)| {
        entries.push(Entry {
            label: label.to_string(),
            detail: detail.to_string(),
            run: Box::new(run),
        });
    };
    if editor.map.is_some() {
        add("Play this room", "F5", |e| e.play(PlayFrom::Room));
        add("Play from the beginning", "Shift F5", |e| e.play(PlayFrom::Beginning));
        add("Save", "Cmd S", |e| {
            dialogs::save_map(e);
        });
        add("Save as", "", |e| {
            dialogs::save_map_as(e);
        });
        add("Undo", "Cmd Z", CelesteMapEditor::undo);
        add("Redo", "Shift Cmd Z", CelesteMapEditor::redo);
        add("Duplicate room", "", CelesteMapEditor::duplicate_rooms);
        add("Group", "Cmd G", CelesteMapEditor::group_selection);
        add("Ungroup", "Shift Cmd G", CelesteMapEditor::ungroup_selection);
        add("Change decal side", "F", CelesteMapEditor::swap_decals);
        add("Map settings", "", |e| e.dialog = Some(Dialog::MapSettings));
        add("Earlier versions", "", |e| e.dialog = Some(Dialog::Versions));
        add("Problems", "", |e| e.checks.open = true);
        add("Player view", "C", |e| e.view.player = !e.view.player);
        add("Hitboxes", "", |e| e.view.hitboxes = !e.view.hitboxes);
        add("Test results", "", |e| {
            e.load_recordings();
            e.view.tests = !e.view.tests;
        });
        add("Take background from another map", "", |e| e.dialog = Some(Dialog::PickBackground));
        add("Open a reference map", "", dialogs::pick_reference);
        add("Export mod", "", dialogs::export_mod);
    }
    add("New project", "Cmd N", |e| e.dialog = Some(Dialog::NewProject(NewProject::default())));
    add("Open map", "Cmd O", dialogs::pick_map);
    add("Key bindings", "", |e| e.dialog = Some(Dialog::KeyBindings));
    add("Quit", "", |e| e.request(Action::Quit));
    if editor.map.is_some() {
        for tool in Tool::ALL {
            entries.push(Entry {
                label: format!("{} tool", tool.label()),
                detail: format!("{:?}", tool.key()),
                run: Box::new(move |editor| editor.tool = tool),
            });
        }
    }
    entries
}
