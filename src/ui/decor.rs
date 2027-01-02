use eframe::egui::{self, vec2, Align, Button, Layout, Rect, RichText, Sense, Ui, Vec2};
use serde_json::{json, Value};

use crate::language::t;
use crate::app::workspace::Dialog;
use crate::app::CelesteMapEditor;
use crate::map::styles::{self, Side};
use crate::plugins::{Effect, Field};
use crate::ui::form;
use crate::ui::paint::paint_fitted;
use crate::ui::theme::{HOVERED, RAISED, TEXT, TEXT_MUTED, TEXT_SECONDARY};
use crate::ui::widgets::search;

const ROW_HEIGHT: f32 = 32.0;
const MENU_WIDTH: f32 = 300.0;
const MARGIN: f32 = 8.0;

enum Change {
    Select(Side, usize),
    Move(Side, usize, usize),
    Remove(Side, usize),
    Add(Side, Value),
    /// Images to choose on the computer.
    Import(Side),
}

/// Layers behind and in front of the rooms, first drawn first.
pub fn panel(editor: &mut CelesteMapEditor, ui: &mut Ui) {
    if ui.button(t("Take from another map…")).clicked() {
        editor.dialog = Some(Dialog::PickBackground);
    }
    ui.add_space(4.0);
    let mut change = None;
    let settings_height = if editor.style.is_some() { 300.0 } else { 0.0 };
    let height = (ui.available_height() - settings_height).max(160.0);
    egui::ScrollArea::vertical().id_source("styles").max_height(height).show(ui, |ui| {
        for (side, title) in [(Side::Foreground, "In front"), (Side::Background, "Behind")] {
            ui.horizontal(|ui| {
                ui.label(RichText::new(t(title)).color(TEXT));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    add_menu(editor, ui, side, &mut change);
                });
            });
            layers(editor, ui, side, &mut change);
            ui.add_space(8.0);
        }
    });
    apply(editor, change);
    settings(editor, ui);
}

fn layers(editor: &CelesteMapEditor, ui: &mut Ui, side: Side, change: &mut Option<Change>) {
    let Some(map) = &editor.map else { return };
    let list = styles::list(map.document(), side);
    if list.is_empty() {
        ui.label(RichText::new(t("No layer yet")).color(TEXT_MUTED));
    }
    ui.spacing_mut().item_spacing.y = 2.0;
    let room = editor.current_room().map(|room| room.name.clone()).unwrap_or_default();
    let mut rows: Vec<Rect> = Vec::new();
    let mut dropped = None;
    for (index, style) in list.iter().enumerate() {
        let size = vec2(ui.available_width(), ROW_HEIGHT);
        let (rect, row) = ui.allocate_exact_size(size, Sense::click_and_drag());
        rows.push(rect);
        let selected = editor.style == Some((side, index));
        if selected || row.hovered() {
            ui.painter().rect_filled(rect, 6.0, if selected { RAISED } else { HOVERED });
        }
        let picture = Rect::from_center_size(
            rect.left_center() + vec2(24.0, 0.0),
            Vec2::new(40.0, ROW_HEIGHT - 6.0),
        );
        let atlas = editor.assets.as_ref().map(|assets| &assets.atlas);
        let sprite = atlas.zip(style["texture"].as_str()).and_then(|(atlas, t)| atlas.sprite(t));
        if let Some(sprite) = sprite {
            let whole = Rect::from_min_size(Default::default(), sprite.size);
            paint_fitted(ui.painter(), &[sprite.fitted(whole)], picture);
        }
        let color = match (styles::shows_in(style, &room), selected) {
            (false, _) => TEXT_MUTED,
            (true, true) => TEXT,
            (true, false) => TEXT_SECONDARY,
        };
        ui.painter().text(
            rect.left_center() + vec2(52.0, 0.0),
            egui::Align2::LEFT_CENTER,
            styles::label(style),
            egui::TextStyle::Body.resolve(ui.style()),
            color,
        );
        if row.clicked() {
            *change = Some(Change::Select(side, index));
        }
        if row.drag_released() {
            dropped = ui.input().pointer.interact_pos().map(|p| (index, p));
        }
    }
    if let Some((from, p)) = dropped {
        let to = rows.iter().position(|row| p.y < row.center().y + ROW_HEIGHT * 0.5);
        let to = to.unwrap_or(rows.len() - 1);
        if to != from {
            *change = Some(Change::Move(side, from, to));
        }
    }
}

/// Opens below the button, and stays on screen when the panel is at its edge.
fn add_menu(editor: &CelesteMapEditor, ui: &mut Ui, side: Side, change: &mut Option<Change>) {
    let button = ui.button(t("Add"));
    let id = ui.make_persistent_id(("add background", side == Side::Foreground));
    if button.clicked() {
        ui.memory().toggle_popup(id);
    }
    if !ui.memory().is_popup_open(id) {
        return;
    }
    let screen = ui.ctx().input().screen_rect();
    let left = (button.rect.right() - MENU_WIDTH).max(screen.left() + MARGIN);
    let corner = egui::pos2(left, button.rect.bottom() + 4.0);
    let area = egui::Area::new(id).order(egui::Order::Foreground).fixed_pos(corner);
    let shown = area.show(ui.ctx(), |ui| {
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            ui.set_width(MENU_WIDTH - MARGIN * 2.0);
            let tallest = screen.bottom() - corner.y - 120.0;
            additions(editor, ui, side, tallest.clamp(120.0, 400.0), change);
        });
    });
    let left_it = button.clicked_elsewhere() && shown.response.clicked_elsewhere();
    let escaped = ui.input().key_pressed(egui::Key::Escape);
    if change.is_some() || left_it || escaped {
        ui.memory().close_popup();
    }
}

/// Images of the computer, effects and images of the game and of mods, to look through.
fn additions(editor: &CelesteMapEditor, ui: &mut Ui, side: Side, tallest: f32, change: &mut Option<Change>) {
    if ui.button(t("Your images…")).clicked() {
        *change = Some(Change::Import(side));
    }
    let filter_id = ui.id().with("filter");
    let mut filter = ui.data().get_temp::<String>(filter_id).unwrap_or_default();
    search(ui, &mut filter, "Search");
    ui.data().insert_temp(filter_id, filter.clone());
    let wanted = filter.to_lowercase();

    let Some(assets) = &editor.assets else { return };
    let effects = assets.plugins.as_ref().map(|p| p.effects()).unwrap_or_default();
    let fits = |effect: &&Effect| match side {
        Side::Foreground => effect.foreground,
        Side::Background => effect.background,
    };
    let named = |text: &str| text.to_lowercase().contains(&wanted);
    egui::ScrollArea::vertical().max_height(tallest).auto_shrink([false; 2]).show(ui, |ui| {
        ui.label(RichText::new(t("Effects")).color(TEXT_MUTED));
        for effect in effects.iter().filter(fits).filter(|effect| named(&effect.name) || named(t(&effect.name))) {
            if ui.selectable_label(false, t(&effect.name)).clicked() {
                let mut style = effect.data.clone();
                style["__name"] = effect.id.clone().into();
                *change = Some(Change::Add(side, style));
            }
        }
        ui.label(RichText::new(t("Images")).color(TEXT_MUTED));
        for texture in assets.atlas.backgrounds().into_iter().filter(|texture| named(texture)) {
            if ui.selectable_label(false, texture.trim_start_matches("bgs/")).clicked() {
                *change = Some(Change::Add(side, styles::parallax(&texture)));
            }
        }
    });
}

fn apply(editor: &mut CelesteMapEditor, change: Option<Change>) {
    match change {
        Some(Change::Select(side, index)) => editor.style = Some((side, index)),
        Some(Change::Move(side, from, to)) => {
            editor.edit("Reorder background", |document| styles::reorder(document, side, from, to));
            editor.style = Some((side, to));
        }
        Some(Change::Remove(side, index)) => {
            editor.edit("Remove background", |document| styles::remove(document, side, index));
            editor.style = None;
        }
        Some(Change::Add(side, style)) => {
            let added = editor.edit("Add background", |doc| styles::add(doc, side, style));
            editor.style = added.map(|index| (side, index));
        }
        Some(Change::Import(side)) => {
            let files = rfd::FileDialog::new().add_filter("PNG", &["png"]).pick_files().unwrap_or_default();
            for texture in editor.import_backgrounds(&files) {
                apply(editor, Some(Change::Add(side, styles::parallax(&texture))));
            }
        }
        None => {}
    }
}

fn settings(editor: &mut CelesteMapEditor, ui: &mut Ui) {
    let Some((side, index)) = editor.style else { return };
    let style = editor
        .map
        .as_ref()
        .and_then(|map| styles::list(map.document(), side).get(index))
        .cloned();
    let Some(style) = style else {
        editor.style = None;
        return;
    };
    ui.separator();
    let mut remove = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new(styles::label(&style)).color(TEXT));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            remove = ui.add(Button::new(t("Remove"))).clicked();
            let texture = style["texture"].as_str().unwrap_or_default().replace('\\', "/");
            let own = editor.project().and_then(|project| {
                Some(texture.strip_prefix("bgs/")?.to_string()).filter(|path| path.starts_with(&format!("{}/", project.name())))
            });
            if let Some(path) = own {
                let help = t("Draw over it in any program, the map follows");
                if ui.button(t("Open image")).on_hover_text(help).clicked() {
                    editor.open_image("bgs", &path);
                }
            }
        });
    });
    if remove {
        apply(editor, Some(Change::Remove(side, index)));
        return;
    }
    let is_parallax = style["__name"] == "parallax";
    let fields = if is_parallax { parallax_fields() } else { effect_fields(editor, &style) };
    let shown = with_defaults(&style, is_parallax);
    let change = egui::ScrollArea::vertical()
        .id_source("style settings")
        .auto_shrink([false; 2])
        .show(ui, |ui| form::show(ui, "style", &fields, &shown))
        .inner;
    if let Some((key, value)) = change {
        editor.set_style_attribute(&key, value);
    }
}

fn effect_fields(editor: &CelesteMapEditor, style: &Value) -> Vec<Field> {
    let plugins = editor.assets.as_ref().and_then(|assets| assets.plugins.as_ref());
    let mut fields = plugins.map(|p| p.effect_fields(style)).unwrap_or_default();
    for field in common_fields() {
        if !fields.iter().any(|known| known.key == field.key) {
            fields.push(field);
        }
    }
    fields
}

fn with_defaults(style: &Value, is_parallax: bool) -> Value {
    let mut shown = match is_parallax {
        true => styles::parallax(""),
        false => json!({ "only": "*", "exclude": "", "flag": "", "notflag": "", "tag": "" }),
    };
    if let (Some(shown), Some(own)) = (shown.as_object_mut(), style.as_object()) {
        shown.extend(own.iter().map(|(key, value)| (key.clone(), value.clone())));
    }
    shown
}

fn common_fields() -> Vec<Field> {
    let text = |key: &str, label: &str, help: &str| form::field(key, label, "string", help, &[]);
    vec![
        text("only", "Rooms", "Names separated by commas, * stands for anything: a-*"),
        text("exclude", "Except in", "Names separated by commas, * stands for anything"),
        text("flag", "When flag", "Only shows when the flag is on"),
        text("notflag", "Unless flag", "Hides when the flag is on"),
        text("tag", "Tag", ""),
    ]
}

fn parallax_fields() -> Vec<Field> {
    let number = |key: &str, label: &str, help: &str| form::field(key, label, "number", help, &[]);
    let toggle = |key: &str, label: &str, help: &str| form::field(key, label, "boolean", help, &[]);
    let blends = [("Normal", json!("alphablend")), ("Additive", json!("additive"))];
    let mut fields = vec![
        form::field("texture", "Image", "string", "", &[]),
        number("x", "X", ""),
        number("y", "Y", ""),
        number("scrollx", "Scroll X", "0 stays still, 1 moves with the rooms"),
        number("scrolly", "Scroll Y", "0 stays still, 1 moves with the rooms"),
        number("speedx", "Speed X", "Pixels per second"),
        number("speedy", "Speed Y", "Pixels per second"),
        number("alpha", "Opacity", "From 0 to 1"),
        form::field("color", "Color", "color", "", &[]),
        form::field("blendmode", "Blending", "", "", &blends),
        toggle("loopx", "Repeat across", ""),
        toggle("loopy", "Repeat down", ""),
        toggle("flipx", "Mirror across", ""),
        toggle("flipy", "Mirror down", ""),
        toggle("instantIn", "Appear at once", ""),
        toggle("instantOut", "Vanish at once", ""),
    ];
    fields.extend(common_fields());
    fields
}
