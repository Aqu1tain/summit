//! Choosing the tiles to draw with, and making new ones from those that exist or from an image.

use std::path::Path;

use eframe::egui::{
    self, pos2, vec2, Color32, ColorImage, Mesh, Rect, RichText, Sense, Shape, Slider, Stroke, TextureFilter,
    TextureHandle, Ui, Vec2,
};

use crate::language::{say, t};
use crate::app::art::Recolor;
use crate::app::workspace::{Dialog, NewProject};
use crate::app::CelesteMapEditor;
use crate::data::art_files::TilesetLine;
use crate::data::celeste_atlas::decode_png;
use crate::data::tile_xml::{autotile, Tileset, Tilesets, EMPTY_TILE};
use crate::map::items::TileLayer;
use crate::map::room::TILE_PX;
use crate::ui::library::list_row;
use crate::ui::paint::paint_fitted;
use crate::ui::theme::{counted, primary_button, ACCENT, CANVAS, EDGE, TEXT_MUTED};
use crate::ui::tools::Tool;
use crate::ui::widgets::{dialog, field, icon_button, search};
use crate::ui::{form, icons};

const MANY: usize = 30;
const WIDTH: f32 = 664.0;
/// Every kind of corner and edge, as rooms have them.
const SAMPLE: [&str; 11] = [
    "0000000000000000000",
    "0011111110000000000",
    "0011111110000111100",
    "0011111110000111100",
    "0011111110000000000",
    "0011100000000001000",
    "0011100000111101000",
    "0011111111111101000",
    "0011111111111100000",
    "0000000011111100010",
    "0000000000000000000",
];
const SAMPLE_SCALE: f32 = 2.0;

/// What footsteps sound like, by what the game calls them.
pub const SOUNDS: [(i64, &str); 20] = [
    (1, "Asphalt"), (3, "Dirt"), (4, "Snow"), (5, "Wood"), (7, "Girder"), (8, "Brick"), (13, "Resort wood"),
    (14, "Resort roof"), (16, "Resort basement"), (18, "Boxes"), (19, "Books"), (23, "Cliffside snow"),
    (25, "Cliffside grass"), (32, "Glass"), (33, "Grass"), (36, "Ice"), (37, "Hot rock"), (40, "Glitch"),
    (43, "Cloud"), (44, "Moon"),
];

/// A tileset being made, or one of the mod being changed.
pub struct Draft {
    layer: TileLayer,
    /// The one being changed, as it is in the mod.
    known: Option<TilesetLine>,
    name: String,
    /// The tileset it starts from, or none for an image of one's own.
    source: Option<char>,
    image: Option<ColorImage>,
    recolor: Recolor,
    joins: bool,
    sound: Option<i64>,
    shown: Option<(Recolor, TextureHandle)>,
    problem: String,
}

impl Draft {
    /// Starts from the tileset in hand.
    pub fn new(editor: &CelesteMapEditor) -> Self {
        let mut draft = Self {
            layer: editor.tile_layer,
            known: None,
            name: String::new(),
            source: None,
            image: None,
            recolor: Recolor::default(),
            joins: true,
            sound: None,
            shown: None,
            problem: String::new(),
        };
        draft.start_from(editor, editor.tile());
        draft
    }

    fn of(editor: &CelesteMapEditor, line: TilesetLine) -> Self {
        let mut draft = Self::new(editor);
        draft.start_from(editor, line.id);
        draft.name = line.path.rsplit('/').next().unwrap_or_default().to_string();
        (draft.joins, draft.sound, draft.known) = (line.joins, line.sound, Some(line));
        draft
    }

    fn start_from(&mut self, editor: &CelesteMapEditor, tile: char) {
        let Some(assets) = &editor.assets else { return };
        let Some(tileset) = tilesets_of(editor, self.layer).and_then(|tilesets| tilesets.get(&tile)) else { return };
        self.source = Some(tile);
        self.image = assets.atlas.pixels(&tileset.sprite_path);
        self.shown = None;
    }

    fn open(&mut self, editor: &CelesteMapEditor, file: &Path) {
        self.problem.clear();
        let Some(image) = std::fs::read(file).ok().and_then(|png| decode_png(&png)) else {
            self.problem = "This file is not an image".to_string();
            return;
        };
        let [width, height] = usual_rules(editor, self.layer).map_or([48, 120], |rules| rules.size());
        if image.size[0] < width || image.size[1] < height {
            let [w, h] = image.size;
            self.problem = say("The image is {} × {}, tilesets need {} × {} or more", &[&w, &h, &width, &height]);
            return;
        }
        if self.name.is_empty() {
            self.name = file.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        }
        (self.source, self.image, self.shown) = (None, Some(image), None);
    }
}

fn tilesets_of(editor: &CelesteMapEditor, layer: TileLayer) -> Option<&Tilesets> {
    let assets = editor.assets.as_ref()?;
    Some(match layer {
        TileLayer::Foreground => &assets.fg_tilesets,
        TileLayer::Background => &assets.bg_tilesets,
    })
}

/// The rules that most tilesets follow, for images made by hand.
fn usual_rules(editor: &CelesteMapEditor, layer: TileLayer) -> Option<&Tileset> {
    tilesets_of(editor, layer)?.get(&'z')
}

/// The tiles to draw with.
pub fn panel(editor: &mut CelesteMapEditor, ui: &mut Ui) {
    ui.horizontal(|ui| {
        ui.selectable_value(&mut editor.tile_layer, TileLayer::Foreground, t("Foreground"));
        ui.selectable_value(&mut editor.tile_layer, TileLayer::Background, t("Background"));
    });
    if matches!(editor.tool, Tool::Brush | Tool::Line) {
        ui.add(Slider::new(&mut editor.brush_size, 1..=9).text(t("Brush size")));
    }
    ui.add_space(4.0);

    let current = editor.tile();
    let own = editor.own_tilesets(editor.tile_layer);
    let wanted_id = ui.id().with("tileset search");
    let mut wanted = ui.data().get_temp::<String>(wanted_id).unwrap_or_default();
    let Some(tilesets) = tilesets_of(editor, editor.tile_layer) else {
        ui.label(t("Tiles need the Celeste folder"));
        return;
    };
    let is_own = |tileset: &&Tileset| own.iter().any(|line| line.id == tileset.id);
    let mut sorted: Vec<&Tileset> = tilesets.values().filter(|t| t.id != 'z').collect();
    sorted.sort_by_key(|tileset| (!is_own(tileset), tileset.name()));
    if sorted.len() > MANY {
        search(ui, &mut wanted, "Search tiles");
        ui.data().insert_temp(wanted_id, wanted.clone());
        sorted.retain(|tileset| shown_name(tileset).to_lowercase().contains(&wanted.to_lowercase()));
    }

    let (mut chosen, mut changed) = (None, None);
    let makes_one = ui.button(t("New tileset…")).clicked();
    egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for tileset in sorted {
            let line = own.iter().find(|line| line.id == tileset.id);
            let detail = if line.is_some() { "In this mod" } else { "" };
            let (row, thumbnail) = list_row(ui, tileset.id == current, &shown_name(tileset), detail);
            let sprite = editor.assets.as_ref().and_then(|assets| assets.atlas.sprite(&tileset.sprite_path));
            if let Some(sprite) = sprite {
                let corner = Rect::from_min_size(Default::default(), Vec2::splat(TILE_PX * 4.0));
                let region = corner.intersect(Rect::from_min_size(Default::default(), sprite.size));
                paint_fitted(ui.painter(), &[sprite.region_image(region, region)], thumbnail);
            }
            let place = Rect::from_center_size(row.rect.right_center() - vec2(20.0, 0.0), Vec2::splat(28.0));
            let edits = line.filter(|_| row.hovered() || ui.rect_contains_pointer(place)).filter(|_| {
                ui.allocate_ui_at_rect(place, |ui| icon_button(ui, icons::EDIT, "Change", "").clicked()).inner
            });
            if let Some(line) = edits {
                changed = Some(line.clone());
            } else if row.clicked() {
                chosen = Some(tileset.id);
            }
        }
    });
    if let Some(tile) = chosen {
        editor.set_tile(tile);
    }
    if let Some(line) = changed {
        editor.dialog = Some(Dialog::Tileset(Box::new(Draft::of(editor, line))));
    }
    if makes_one {
        make(editor);
    }
}

pub fn make(editor: &mut CelesteMapEditor) {
    editor.dialog = Some(Dialog::Tileset(Box::new(Draft::new(editor))));
}

pub fn make_from(editor: &mut CelesteMapEditor, file: &Path) {
    let mut draft = Draft::new(editor);
    draft.open(editor, file);
    editor.dialog = Some(Dialog::Tileset(Box::new(draft)));
}

pub fn show(editor: &mut CelesteMapEditor, ctx: &egui::Context, mut draft: Box<Draft>) {
    if editor.project().is_none() {
        let open = dialog(ctx, "New tileset", 360.0, |ui| needs_mod(editor, ui, "Tilesets"));
        if open && editor.dialog.is_none() {
            editor.dialog = Some(Dialog::Tileset(draft));
        }
        return;
    }
    let mut done = false;
    let title = if draft.known.is_some() { "Tileset" } else { "New tileset" };
    let open = dialog(ctx, title, WIDTH, |ui| {
        ui.horizontal_top(|ui| {
            sample(editor, ui, &mut draft);
            ui.add_space(12.0);
            ui.vertical(|ui| {
                done = match draft.known.clone() {
                    Some(line) => change(editor, ui, &mut draft, line),
                    None => create(editor, ui, &mut draft),
                };
            });
        });
    });
    if open && !done {
        editor.dialog = Some(Dialog::Tileset(draft));
    }
}

fn shown_name(tileset: &Tileset) -> String {
    t(&tileset.name()).to_string()
}

/// Says why images cannot be kept, and the way out of it.
pub fn needs_mod(editor: &mut CelesteMapEditor, ui: &mut Ui, what: &str) {
    ui.label(RichText::new(say("{} are kept in a mod, and this map is in none", &[&t(what)])).color(TEXT_MUTED));
    if ui.button(t("Put in a mod…")).clicked() {
        editor.dialog = Some(Dialog::NewProject(NewProject { with_map: true, ..Default::default() }));
    }
}

/// Returns whether it is in the mod.
fn create(editor: &mut CelesteMapEditor, ui: &mut Ui, draft: &mut Draft) -> bool {
    form::row(ui, "Name", "", |ui| ui.add(field(&mut draft.name).hint_text(t("Night ice"))));
    let mut layer = draft.layer;
    form::row(ui, "For", "", |ui| {
        ui.selectable_value(&mut layer, TileLayer::Foreground, t("Foreground"));
        ui.selectable_value(&mut layer, TileLayer::Background, t("Background"));
    });
    if layer != draft.layer {
        draft.layer = layer;
        draft.start_from(editor, if layer == TileLayer::Foreground { '3' } else { '1' });
    }
    form::row(ui, "Starts from", "A tileset to change, or an image laid out like one", |ui| source(editor, ui, draft));
    let turn = &mut draft.recolor;
    form::row(ui, "Hue", "", |ui| {
        let mut degrees = turn.hue * 360.0;
        if ui.add(Slider::new(&mut degrees, -180.0..=180.0).suffix("°").max_decimals(0)).changed() {
            turn.hue = degrees / 360.0;
        }
    });
    form::row(ui, "Saturation", "", |ui| ui.add(Slider::new(&mut turn.saturation, -1.0..=1.0).max_decimals(2)));
    form::row(ui, "Light", "", |ui| ui.add(Slider::new(&mut turn.light, -1.0..=1.0).max_decimals(2)));
    behavior(ui, draft);
    if !draft.problem.is_empty() {
        ui.label(RichText::new(&draft.problem).color(ACCENT));
    }
    ui.add_space(8.0);
    let ready = !draft.name.trim().is_empty() && draft.image.is_some();
    let mut done = false;
    ui.horizontal(|ui| {
        if ui.add_enabled(ready, primary_button("Create tileset")).clicked() {
            let image = draft.image.as_ref().map(|image| draft.recolor.apply(image)).unwrap_or_default();
            let rules = draft.source.map_or('z', |source| editor.rules_of(draft.layer, source));
            let line = TilesetLine { copy: Some(rules), joins: draft.joins, sound: draft.sound, ..Default::default() };
            match editor.add_tileset(draft.layer, &draft.name, &image, line) {
                Ok(_) => done = true,
                Err(problem) => draft.problem = problem,
            }
        }
    });
    if done {
        editor.tell("Tileset in hand, draw with it");
    }
    done
}

fn source(editor: &CelesteMapEditor, ui: &mut Ui, draft: &mut Draft) {
    let Some(tilesets) = tilesets_of(editor, draft.layer) else { return };
    let mut sorted: Vec<&Tileset> = tilesets.values().filter(|tileset| tileset.id != 'z').collect();
    sorted.sort_by_key(|tileset| tileset.name());
    let now = draft.source.and_then(|source| tilesets.get(&source));
    let shown = now.map_or("Your image".to_string(), Tileset::name);
    let mut chosen = None;
    egui::ComboBox::from_id_source("source").width(132.0).selected_text(shown).show_ui(ui, |ui| {
        for tileset in sorted {
            if ui.selectable_label(draft.source == Some(tileset.id), shown_name(tileset)).clicked() {
                chosen = Some(tileset.id);
            }
        }
    });
    if let Some(tile) = chosen {
        draft.problem.clear();
        draft.start_from(editor, tile);
    }
    if ui.button(t("Image…")).clicked() {
        if let Some(file) = rfd::FileDialog::new().add_filter("Image", &["png"]).pick_file() {
            draft.open(editor, &file);
        }
    }
}

fn behavior(ui: &mut Ui, draft: &mut Draft) {
    form::row(ui, "Joins others", "Without it, an edge is drawn where it touches another tileset", |ui| {
        ui.checkbox(&mut draft.joins, "")
    });
    if draft.layer == TileLayer::Background {
        return;
    }
    form::row(ui, "Footsteps", "", |ui| {
        let name = |sound: Option<i64>| match sound {
            None => "As usual".to_string(),
            Some(sound) => SOUNDS
                .iter()
                .find(|(other, _)| *other == sound)
                .map_or(say("Sound {}", &[&sound]), |(_, name)| t(name).to_string()),
        };
        egui::ComboBox::from_id_source("sound").width(132.0).selected_text(name(draft.sound)).show_ui(ui, |ui| {
            for sound in std::iter::once(None).chain(SOUNDS.iter().map(|(sound, _)| Some(*sound))) {
                ui.selectable_value(&mut draft.sound, sound, name(sound));
            }
        });
    });
}

/// Returns whether the tileset is gone.
fn change(editor: &mut CelesteMapEditor, ui: &mut Ui, draft: &mut Draft, line: TilesetLine) -> bool {
    ui.label(&draft.name);
    ui.label(RichText::new(t("Draw over the image in any program, the map follows")).color(TEXT_MUTED));
    if ui.button(t("Open image")).clicked() {
        editor.open_image("tilesets", &line.path);
    }
    ui.add_space(8.0);
    behavior(ui, draft);
    let now = TilesetLine { joins: draft.joins, sound: draft.sound, ..line.clone() };
    if now != line {
        editor.change_tileset(draft.layer, &now);
        draft.known = Some(now);
    }
    let cells = editor.cells_of(draft.layer, line.id);
    ui.add_space(8.0);
    let mut gone = false;
    ui.horizontal(|ui| {
        gone = ui.add_enabled(cells == 0, egui::Button::new("Remove")).clicked();
        if cells > 0 {
            ui.label(RichText::new(say("Used by {}", &[&counted(cells, "tile")])).color(TEXT_MUTED));
        }
    });
    if gone {
        editor.remove_tileset(draft.layer, line.id);
        editor.tell("Tileset removed, its image stays in the mod");
    }
    gone
}

/// What a room made of it looks like.
fn sample(editor: &CelesteMapEditor, ui: &mut Ui, draft: &mut Draft) {
    let grid: Vec<Vec<char>> = SAMPLE.iter().map(|row| row.chars().collect()).collect();
    let size = vec2(grid[0].len() as f32, grid.len() as f32) * TILE_PX * SAMPLE_SCALE;
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_filled(rect, 4.0, CANVAS);
    ui.painter().rect_stroke(rect, 4.0, Stroke::new(1.0, EDGE));
    let Some(image) = &draft.image else { return };
    if draft.shown.as_ref().is_none_or(|(recolor, _)| *recolor != draft.recolor) {
        let pixels = draft.recolor.apply(image);
        let texture = ui.ctx().load_texture("tileset being made", pixels, TextureFilter::Nearest);
        draft.shown = Some((draft.recolor, texture));
    }
    let Some((_, texture)) = &draft.shown else { return };
    let rules = draft.source.and_then(|source| tilesets_of(editor, draft.layer)?.get(&source));
    let Some(rules) = rules.or_else(|| usual_rules(editor, draft.layer)) else { return };
    let letter = |cell: &char| if *cell == '1' { rules.id } else { EMPTY_TILE };
    let grid: Vec<Vec<char>> = grid.iter().map(|row| row.iter().map(letter).collect()).collect();
    let tiles = autotile(&grid, &Tilesets::from([(rules.id, rules.clone())]));
    let (side, sheet) = (TILE_PX * SAMPLE_SCALE, vec2(image.size[0] as f32, image.size[1] as f32));
    let mut mesh = Mesh::with_texture(texture.id());
    for (y, row) in tiles.iter().enumerate() {
        for (x, tile) in row.iter().enumerate() {
            let Some((column, line)) = tile else { continue };
            let corner = vec2(*column as f32, *line as f32) * TILE_PX;
            let at = |p: Vec2| pos2(p.x / sheet.x, p.y / sheet.y);
            let uv = Rect::from_min_max(at(corner), at(corner + Vec2::splat(TILE_PX)));
            let place = rect.min + vec2(x as f32, y as f32) * side;
            mesh.add_rect_with_uv(Rect::from_min_size(place, Vec2::splat(side)), uv, Color32::WHITE);
        }
    }
    ui.painter().add(Shape::mesh(mesh));
}
