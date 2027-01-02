//! Choosing how the screen goes black by seeing it, and making new ways.

use std::collections::HashMap;

use eframe::egui::{
    self, pos2, vec2, Align, Color32, ColorImage, Layout, Mesh, Rect, Response, RichText, Sense, Shape, Slider, Stroke,
    TextStyle, TextureFilter, TextureHandle, Ui, Vec2,
};

use crate::language::t;
use crate::app::transitions::Made;
use crate::app::workspace::{Dialog, NewProject};
use crate::app::CelesteMapEditor;
use crate::map::transitions::{Design, Image, Motif, Style, Sweep, SCREEN};
use crate::ui::form;
use crate::ui::icons;
use crate::ui::theme::{primary_button, ACCENT, EDGE, RAISED, TEXT, TEXT_MUTED, TEXT_SECONDARY};
use crate::ui::widgets::{dialog, field, icon_button, paint_text};

/// What maps call the transitions of the game, where they are from, and their film:
/// the screen going black, then coming back.
macro_rules! game {
    ($($name:literal, $label:literal;)*) => {
        [$((concat!("Celeste.", $name, "Wipe"), $label,
            include_bytes!(concat!("../../assets/transitions/", $name, ".png")) as &[u8])),*]
    };
}
const GAME: [(&str, &str, &[u8]); 11] = game! {
    "Angled", "Forsaken City";
    "Dream", "Old Site";
    "KeyDoor", "Celestial Resort";
    "Wind", "Golden Ridge";
    "Drop", "Mirror Temple";
    "Fall", "Reflection";
    "Mountain", "The Summit";
    "Heart", "Core";
    "Starfield", "Farewell";
    "Curtain", "Prologue and Epilogue";
    "Fade", "Fade";
};
const FILM: usize = 16;

const CARD: Vec2 = Vec2::new(176.0, 99.0);
const LABEL: f32 = 28.0;
const COLUMNS: usize = 4;
const GAP: f32 = 12.0;
/// Seconds: going black, staying so, coming back, and what one sees in between.
const PHASES: [f32; 4] = [0.5, 0.25, 0.5, 0.9];

#[derive(Default)]
pub struct Gallery {
    films: HashMap<&'static str, TextureHandle>,
    made: Option<Vec<Made>>,
}

/// A transition being made, drawn again each time it changes.
pub struct Draft {
    name: String,
    design: Design,
    images: Vec<Image>,
}

impl Draft {
    pub fn new(name: String, design: Design) -> Self {
        let images = design.closing();
        Self { name, design, images }
    }
}

/// What a card shows.
enum Shown<'a> {
    Film(&'static str),
    Images(&'a [Image]),
    Nothing,
}

pub fn show(editor: &mut CelesteMapEditor, ctx: &egui::Context, draft: Option<Draft>) {
    let (title, mut next) = match &draft {
        Some(_) => ("New transition", None),
        None => ("Transition", Some(None)),
    };
    let width = COLUMNS as f32 * (CARD.x + GAP) - GAP;
    let open = match draft {
        None => dialog(ctx, title, width, |ui| next = Some(gallery(editor, ui))),
        Some(draft) => {
            let mut kept = None;
            let open = dialog(ctx, title, width, |ui| kept = maker(editor, ui, draft));
            next = Some(kept);
            // Leaving the maker goes back to the gallery.
            if !open {
                next = Some(None);
            }
            true
        }
    };
    ctx.request_repaint();
    if open && editor.dialog.is_none() {
        editor.dialog = Some(Dialog::Transition(next.flatten().map(Box::new)));
    }
    if !open {
        editor.gallery.made = None;
    }
}

/// Returns the transition to make or change, if that is what was asked for.
fn gallery(editor: &mut CelesteMapEditor, ui: &mut Ui) -> Option<Draft> {
    let current = editor.transition();
    let made = editor.gallery.made.take().unwrap_or_else(|| editor.made_transitions());
    let (mut chosen, mut draft) = (None, None);
    let help = "Plays when Madeline dies, and when entering or leaving the map";
    let possible = editor.can_make_transitions();
    ui.horizontal(|ui| {
        ui.label(RichText::new(t(help)).color(TEXT_MUTED));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if possible.is_ok() && ui.button(t("New transition")).clicked() {
                draft = Some(Draft::new(String::new(), Design::default()));
            }
        });
    });
    ui.add_space(8.0);
    egui::ScrollArea::vertical().max_height(560.0).show(ui, |ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(GAP);
        let own = made.iter().map(|made| (editor.made_transition(&made.name).unwrap_or_default(), made));
        grid(ui, own.collect(), |ui, (value, made)| {
            let card = card(editor, ui, &Shown::Images(&made.images), &made.name, current == value);
            let place = Rect::from_min_size(card.rect.right_top() + vec2(-32.0, 4.0), Vec2::splat(28.0));
            let edit = made.design.as_ref().filter(|_| card.hovered() || ui.rect_contains_pointer(place));
            let changes = edit.filter(|_| {
                ui.allocate_ui_at_rect(place, |ui| icon_button(ui, icons::EDIT, "Change", "").clicked()).inner
            });
            if let Some(design) = changes {
                draft = Some(Draft::new(made.name.clone(), design.clone()));
            } else if card.clicked() {
                chosen = Some(value);
            }
        });
        if !made.is_empty() {
            ui.label(RichText::new(t("From the game")).color(TEXT));
        }
        let game = GAME.iter().map(|(value, label, _)| (value.to_string(), *label, Shown::Film(value)));
        let usual = (String::new(), "Not set", Shown::Nothing);
        let cards: Vec<_> = std::iter::once(usual).chain(game).collect();
        grid(ui, cards, |ui, (value, label, shown)| {
            if card(editor, ui, &shown, t(label), current == value).clicked() {
                chosen = Some(value);
            }
        });
    });
    if let Err(reason) = possible {
        ui.add_space(8.0);
        ui.label(RichText::new(t(reason)).color(TEXT_MUTED));
        if editor.project().is_none() && ui.button(t("Put in a mod…")).clicked() {
            let form = NewProject { with_map: true, ..Default::default() };
            editor.dialog = Some(Dialog::NewProject(form));
        }
    }
    editor.gallery.made = Some(made);
    if let Some(value) = chosen {
        editor.choose_transition(&value);
    }
    draft
}

fn grid<T>(ui: &mut Ui, cards: Vec<T>, mut show: impl FnMut(&mut Ui, T)) {
    let mut cards = cards.into_iter().peekable();
    while cards.peek().is_some() {
        ui.horizontal(|ui| cards.by_ref().take(COLUMNS).for_each(|card| show(ui, card)));
    }
}

fn card(editor: &mut CelesteMapEditor, ui: &mut Ui, shown: &Shown, label: &str, current: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(CARD + vec2(0.0, LABEL), Sense::click());
    let picture = Rect::from_min_size(rect.min, CARD);
    preview(editor, ui, shown, picture);
    let edge = match (current, response.hovered()) {
        (true, _) => Stroke::new(3.0, ACCENT),
        (false, true) => Stroke::new(2.0, TEXT),
        _ => Stroke::new(1.0, EDGE),
    };
    ui.painter().rect_stroke(picture, 0.0, edge);
    let color = if current || response.hovered() { TEXT } else { TEXT_SECONDARY };
    let left = pos2(rect.left(), picture.bottom() + LABEL / 2.0);
    paint_text(ui, left, CARD.x, label, TextStyle::Body, color);
    response
}

/// The transition over the map, going on for as long as it is looked at.
fn preview(editor: &mut CelesteMapEditor, ui: &Ui, shown: &Shown, rect: Rect) {
    let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    ui.painter().rect_filled(rect, 0.0, RAISED);
    let map = editor.map.as_ref().map(|map| map.path.clone());
    if let Some(picture) = map.and_then(|map| editor.recent.show_picture(&map, ui.ctx())) {
        textured(ui, &picture, whole, rect);
    }
    let (closing, progress) = phase(ui.input().time as f32);
    match shown {
        Shown::Nothing => {}
        Shown::Film(name) => {
            let Some(film) = film(&mut editor.gallery, ui.ctx(), name) else { return };
            let image = (progress * (FILM - 1) as f32).round() as usize + if closing { 0 } else { FILM };
            let part = |image: usize| image as f32 / (FILM * 2) as f32;
            let uv = Rect::from_min_max(pos2(0.0, part(image)), pos2(1.0, part(image + 1)));
            textured(ui, &film, uv, rect);
        }
        Shown::Images(images) => {
            let Some(last) = images.len().checked_sub(1) else { return };
            let progress = if closing { progress } else { 1.0 - progress };
            let image = &images[(progress * last as f32).round() as usize];
            let scale = rect.width() / SCREEN.x;
            let mut mesh = Mesh::default();
            for (i, point) in image.iter().flatten().enumerate() {
                mesh.colored_vertex(rect.min + point.to_vec2() * scale, Color32::BLACK);
                mesh.indices.push(i as u32);
            }
            ui.painter().add(Shape::mesh(mesh));
        }
    }
}

fn textured(ui: &Ui, texture: &TextureHandle, uv: Rect, rect: Rect) {
    let mut mesh = Mesh::with_texture(texture.id());
    mesh.add_rect_with_uv(rect, uv, Color32::WHITE);
    ui.painter().add(Shape::mesh(mesh));
}

/// Whether the screen goes black or comes back, and how far it is.
fn phase(time: f32) -> (bool, f32) {
    let [close, black, open, _] = PHASES;
    let time = time % PHASES.iter().sum::<f32>();
    match time {
        t if t < close + black => (true, (t / close).min(1.0)),
        t => (false, ((t - close - black) / open).min(1.0)),
    }
}

/// Films only say how dark each point is.
fn film(gallery: &mut Gallery, ctx: &egui::Context, name: &'static str) -> Option<TextureHandle> {
    if let Some(film) = gallery.films.get(name) {
        return Some(film.clone());
    }
    let (_, _, png) = GAME.iter().find(|(other, _, _)| *other == name)?;
    let film = image::load_from_memory(png).ok()?.to_luma8();
    let size = [film.width() as usize, film.height() as usize];
    let pixels = film.pixels().map(|dark| Color32::from_black_alpha(dark.0[0])).collect();
    let film = ctx.load_texture(name, ColorImage { size, pixels }, TextureFilter::Linear);
    gallery.films.insert(name, film.clone());
    Some(film)
}

/// Returns the draft as long as it is being worked on.
fn maker(editor: &mut CelesteMapEditor, ui: &mut Ui, mut draft: Draft) -> Option<Draft> {
    let before = draft.design.clone();
    let mut kept = false;
    ui.horizontal_top(|ui| {
        let size = CARD * 2.2;
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        preview(editor, ui, &Shown::Images(&draft.images), rect);
        ui.painter().rect_stroke(rect, 0.0, Stroke::new(1.0, EDGE));
        ui.add_space(GAP);
        ui.vertical(|ui| {
            let design = &mut draft.design;
            form::row(ui, "Name", "", |ui| ui.add(field(&mut draft.name).hint_text(t("Star fall"))));
            form::row(ui, "Shape", "", |ui| {
                pick(ui, "motif", &mut design.motif, &Motif::ALL, |motif| format!("{motif:?}"))
            });
            form::row(ui, "Movement", "", |ui| {
                pick(ui, "style", &mut design.style, &[Style::Fill, Style::Close], |style| match style {
                    Style::Fill => "Shapes fill the screen".into(),
                    Style::Close => "One shape closes".into(),
                })
            });
            if design.style == Style::Fill {
                form::row(ui, "Columns", "", |ui| ui.add(Slider::new(&mut design.columns, 1..=16)));
                form::row(ui, "Order", "", |ui| {
                    pick(ui, "sweep", &mut design.sweep, &Sweep::ALL, |sweep| format!("{sweep:?}"))
                });
            }
            form::row(ui, "Turn", "", |ui| ui.add(Slider::new(&mut design.turn, -360.0..=360.0).step_by(15.0).suffix("°")));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let named = !draft.name.trim().is_empty();
                kept = ui.add_enabled(named, primary_button("Use this one")).clicked();
            });
        });
    });
    if draft.design != before {
        draft.images = draft.design.closing();
    }
    if kept && editor.keep_transition(&draft.name, &draft.design) {
        editor.gallery.made = None;
        return None;
    }
    Some(draft)
}

fn pick<T: PartialEq + Copy>(
    ui: &mut Ui,
    id: &str,
    value: &mut T,
    all: &[T],
    label: impl Fn(T) -> String,
) {
    let width = ui.available_width() - ui.spacing().button_padding.x * 2.0;
    let list = egui::ComboBox::from_id_source(id).width(width).selected_text(t(&label(*value)));
    list.show_ui(ui, |ui| {
        for &option in all {
            ui.selectable_value(value, option, t(&label(option)));
        }
    });
}

/// Name to show for what a map has.
pub fn label(value: &str) -> String {
    if value.is_empty() {
        return t("Not set").to_string();
    }
    let game = GAME.iter().find(|(name, _, _)| *name == value).map(|(_, label, _)| t(label).to_string());
    game.unwrap_or_else(|| value.rsplit(['/', ':']).next().unwrap_or(value).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn films_of_the_game_go_black_and_come_back() {
        for (name, _, png) in GAME {
            let film = image::load_from_memory(png).unwrap().to_luma8();
            let image = film.height() / (FILM as u32 * 2);
            let dark = |at: u32| {
                let rows = at * image..(at + 1) * image;
                let total: u64 = rows.flat_map(|y| (0..film.width()).map(move |x| (x, y)))
                    .map(|(x, y)| film.get_pixel(x, y).0[0] as u64)
                    .sum();
                total / (film.width() * image) as u64
            };
            assert!(dark(0) < 20 && dark(FILM as u32 - 1) > 240, "{name} closing");
            assert!(dark(FILM as u32) > 200 && dark(FILM as u32 * 2 - 1) < 20, "{name} opening");
        }
    }

    #[test]
    fn previews_close_then_open() {
        assert_eq!(phase(0.0), (true, 0.0));
        assert_eq!(phase(0.6), (true, 1.0));
        assert_eq!(phase(1.0), (false, 0.5));
        assert_eq!(phase(1.9), (false, 1.0));
    }

    #[test]
    fn transitions_have_readable_names() {
        assert_eq!(label("Celeste.WindWipe"), "Golden Ridge");
        assert_eq!(label("MaxHelpingHand/CustomWipe:Night Climb/stars"), "stars");
        assert_eq!(label(""), "Not set");
    }
}
