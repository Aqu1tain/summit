use eframe::egui::{self, vec2, Align2, Key, ScrollArea, TextStyle, Vec2};

use crate::language::{name, say, t};
use crate::app::workspace::{Dialog, Palette};
use crate::app::CelesteMapEditor;
use crate::map::items::Layer;
use crate::ui::menus;
use crate::ui::theme::{window_frame, TEXT, TEXT_MUTED, TEXT_SECONDARY};
use crate::ui::tools::Tool;
use crate::ui::widgets::{keys_width, paint_keys, paint_text, row, search};

const WIDTH: f32 = 520.0;
const ROW_HEIGHT: f32 = 32.0;
const SHOWN: usize = 12;

type Run = Box<dyn FnOnce(&mut CelesteMapEditor, &egui::Context)>;

struct Entry {
    label: String,
    detail: String,
    keys: String,
    run: Run,
}

/// One box to reach any command, room or object by typing a few letters.
pub fn show(editor: &mut CelesteMapEditor, ctx: &egui::Context, mut palette: Palette) {
    let mut chosen = None;
    let pressed = |key: Key| ctx.input().key_pressed(key);
    let (down, up, enter, escape) = (
        pressed(Key::ArrowDown),
        pressed(Key::ArrowUp),
        pressed(Key::Enter),
        pressed(Key::Escape),
    );
    egui::Window::new("palette")
        .frame(window_frame(ctx).inner_margin(12.0))
        .title_bar(false)
        .resizable(false)
        .anchor(Align2::CENTER_TOP, Vec2::new(0.0, 96.0))
        .show(ctx, |ui| {
            ui.set_width(WIDTH);
            let input = search(ui, &mut palette.query, "Command, room or object");
            input.request_focus();
            if input.changed() {
                palette.index = 0;
            }
            let entries = entries(editor, &palette.query);
            let last = entries.len().saturating_sub(1);
            if down {
                palette.index = (palette.index + 1).min(last);
            }
            if up {
                palette.index = palette.index.saturating_sub(1);
            }
            if entries.is_empty() {
                ui.label(t("Nothing by that name"));
            }
            ScrollArea::vertical().max_height(ROW_HEIGHT * SHOWN as f32).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for (i, entry) in entries.into_iter().enumerate() {
                    let selected = i == palette.index;
                    let clicked = entry_row(ui, &entry, selected, up || down);
                    if clicked || (selected && enter) {
                        chosen = Some(entry.run);
                    }
                }
            });
        });
    if let Some(run) = chosen {
        run(editor, ctx);
        return;
    }
    if !escape {
        editor.dialog = Some(Dialog::Palette(palette));
    }
}

fn entry_row(ui: &mut egui::Ui, entry: &Entry, selected: bool, moved: bool) -> bool {
    let (rect, response) = row(ui, selected, ROW_HEIGHT);
    let inner = rect.shrink2(vec2(12.0, 0.0));
    let right = match entry.keys.is_empty() {
        false => {
            paint_keys(ui.painter(), &entry.keys, inner.right_center());
            keys_width(ui, &entry.keys)
        }
        true => {
            let font = TextStyle::Body.resolve(ui.style());
            let right = inner.right_center();
            ui.painter().text(right, Align2::RIGHT_CENTER, &entry.detail, font, TEXT_MUTED).width()
        }
    };
    let color = if selected { TEXT } else { TEXT_SECONDARY };
    let width = inner.width() - right - 12.0;
    paint_text(ui, inner.left_center(), width, &entry.label, TextStyle::Body, color);
    if selected && moved {
        response.scroll_to_me(None);
    }
    response.clicked()
}

fn entries(editor: &CelesteMapEditor, query: &str) -> Vec<Entry> {
    let wanted = query.to_lowercase();
    let matches = |label: &str| {
        let label = label.to_lowercase();
        wanted.split_whitespace().all(|word| label.contains(word))
    };
    let mut found: Vec<Entry> =
        commands(editor).into_iter().filter(|entry| matches(&entry.label)).collect();
    if wanted.is_empty() {
        return found;
    }
    found.sort_by_key(|entry| {
        let label = entry.label.to_lowercase();
        (!label.split(' ').any(|word| word == wanted), !label.starts_with(&wanted))
    });
    let Some(map) = &editor.map else { return found };

    let rooms = map.rooms_by_name().into_iter().filter(|&i| matches(&map.rooms[i].name));
    found.extend(rooms.take(SHOWN).map(|i| Entry {
        label: map.rooms[i].name.clone(),
        detail: t("Room").to_string(),
        keys: String::new(),
        run: Box::new(move |editor, _| {
            editor.go_to_room(i);
            editor.focus_requested = true;
        }),
    }));
    let objects = editor.catalog.search_families(query).into_iter().take(SHOWN);
    found.extend(objects.map(|family| {
        let (layer, index) = (family.layer, editor.variant_of(family));
        let kind = if layer == Layer::Triggers { "Trigger" } else { "Entity" };
        Entry {
            label: name(&family.name),
            detail: say("Place, {}", &[&t(kind)]),
            keys: String::new(),
            run: Box::new(move |editor, _| {
                editor.library_layer = layer;
                editor.place_entry(index);
            }),
        }
    }));
    found
}

/// Everything in the menus that can be done now, and the tools.
fn commands(editor: &CelesteMapEditor) -> Vec<Entry> {
    let menus = menus::all(editor).into_iter().flat_map(|menu| {
        menu.entries.into_iter().filter_map(move |entry| match entry {
            menus::Entry::Item(item) if item.enabled => Some(Entry {
                label: item.label.trim_end_matches('…').to_string(),
                detail: menu.title.to_string(),
                keys: item.keys,
                run: Box::new(move |editor, ctx| (item.run)(editor, ctx)),
            }),
            _ => None,
        })
    });
    let tools = Tool::ALL.into_iter().filter(|_| editor.map.is_some()).map(|tool| Entry {
        label: say("{} tool", &[&tool.label()]),
        detail: String::new(),
        keys: format!("{:?}", tool.key()),
        run: Box::new(move |editor, _| editor.tool = tool),
    });
    menus.chain(tools).collect()
}
