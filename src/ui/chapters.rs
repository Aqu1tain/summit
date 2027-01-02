//! The chapters of a mod, with their sides, names and images, and what the mod says of itself.

use eframe::egui::{self, vec2, Button, Color32, ColorImage, Rect, RichText, Sense, TextureFilter, TextureHandle, Ui, Vec2};

use crate::app::workspace::Dialog;
use crate::app::{Action, CelesteMapEditor};
use crate::data::celeste_atlas::decode_png;
use crate::language::{t, LANGUAGES};
use crate::map::chapters::Side;
use crate::map::dialog;
use crate::project::Chapter;
use crate::ui::theme::{primary_button, ACCENT, EDGE, TEXT, TEXT_MUTED};
use crate::ui::widgets::{dialog as window, field};
use crate::ui::{form, tilesets};

const WIDTH: f32 = 560.0;
const ICON: Vec2 = vec2(44.0, 44.0);
const SIDE: Vec2 = vec2(34.0, 28.0);
const NAME_WIDTH: f32 = 280.0;

/// What the window shows, read again once something changed.
pub struct Draft {
    title: Name,
    version: String,
    chapters: Vec<Row>,
    adding: String,
}

struct Row {
    chapter: Chapter,
    name: Name,
    icon: Option<TextureHandle>,
}

/// A name in the language being written, and the one shown when there is none.
struct Name {
    key: String,
    text: String,
    otherwise: String,
}

impl Name {
    fn of(editor: &CelesteMapEditor, path: &str) -> Self {
        let key = dialog::key(path);
        let otherwise = editor.english_name(&key).unwrap_or_else(|| path.to_string());
        Self { text: editor.name_in_mod(&key).unwrap_or_default(), otherwise, key }
    }

    fn show(&mut self, editor: &mut CelesteMapEditor, ui: &mut Ui) {
        if ui.add(field(&mut self.text).hint_text(&self.otherwise)).changed() {
            editor.set_name_in_mod(&self.key, &self.text);
        }
    }
}

impl Draft {
    pub fn new(editor: &CelesteMapEditor, ctx: &egui::Context) -> Self {
        let project = editor.project();
        let rows = editor.chapters().into_iter().map(|chapter| {
            let image = project.as_ref().and_then(|project| std::fs::read(project.icon_file(&chapter)).ok());
            let icon = image.and_then(|png| decode_png(&png)).map(|image| texture(ctx, &chapter.id, image));
            Row { name: Name::of(editor, &chapter.id), icon, chapter }
        });
        let chapters: Vec<Row> = rows.collect();
        let set = chapters.first().and_then(|row| row.chapter.id.rsplit_once('/')).map_or("", |(set, _)| set);
        let version = project.and_then(|project| project.module()).map(|module| module.version);
        Self {
            title: Name::of(editor, set),
            version: version.unwrap_or_default(),
            chapters,
            adding: String::new(),
        }
    }
}

fn texture(ctx: &egui::Context, name: &str, image: ColorImage) -> TextureHandle {
    ctx.load_texture(name, image, TextureFilter::Linear)
}

/// What was asked for in the list of chapters.
enum Asked {
    Open(std::path::PathBuf),
    Add(Chapter, Side),
    Icon(Chapter),
}

pub fn show(editor: &mut CelesteMapEditor, ctx: &egui::Context, draft: Option<Box<Draft>>) {
    let mut draft = draft.unwrap_or_else(|| Box::new(Draft::new(editor, ctx)));
    let (mut asked, mut again) = (None, false);
    let open = window(ctx, "Chapters and mod", WIDTH, |ui| {
        if editor.project().is_none() {
            tilesets::needs_mod(editor, ui, "Chapters");
            return;
        }
        about_mod(editor, ui, &mut draft);
        again |= language(editor, ui);
        ui.add_space(8.0);
        ui.label(RichText::new(t("Chapters")).color(TEXT));
        egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
            for row in &mut draft.chapters {
                asked = chapter(editor, ui, row).or(asked.take());
            }
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.allocate_ui(vec2(NAME_WIDTH + ICON.x + 8.0, 28.0), |ui| {
                ui.add(field(&mut draft.adding).hint_text(t("Name of a new chapter")));
            });
            let named = !draft.adding.trim().is_empty();
            if ui.add_enabled(named, primary_button("Add chapter")).clicked() {
                again |= editor.add_chapter(&draft.adding);
            }
        });
    });
    match asked {
        Some(Asked::Open(map)) => {
            editor.request(Action::Open(map));
            return;
        }
        Some(Asked::Add(chapter, side)) => again |= editor.add_side(&chapter, side),
        Some(Asked::Icon(chapter)) => {
            let picker = rfd::FileDialog::new().add_filter("PNG", &["png"]);
            again |= picker.pick_file().is_some_and(|image| editor.set_icon(&chapter, &image));
        }
        None => {}
    }
    if open && editor.dialog.is_none() {
        editor.dialog = Some(Dialog::Chapters((!again).then_some(draft)));
    }
}

fn about_mod(editor: &mut CelesteMapEditor, ui: &mut Ui, draft: &mut Draft) {
    form::row(ui, "Title", "Shown above the chapters in the game", |ui| {
        draft.title.show(editor, ui);
    });
    form::row(ui, "Version", "A higher one tells players to update", |ui| {
        let typed = ui.add(field(&mut draft.version).hint_text("1.0.0").desired_width(96.0));
        if typed.changed() && !draft.version.trim().is_empty() {
            editor.set_version(&draft.version);
        }
    });
}

/// Returns whether another language was chosen.
pub fn language(editor: &mut CelesteMapEditor, ui: &mut Ui) -> bool {
    let current = editor.texts_in;
    let mut chosen = current;
    form::row(ui, "Language", "The game shows the English text where a language lacks one", |ui| {
        let list = egui::ComboBox::from_id_source("language of texts").width(168.0);
        list.selected_text(t(LANGUAGES[current].name)).show_ui(ui, |ui| {
            for (index, language) in LANGUAGES.iter().enumerate() {
                ui.selectable_value(&mut chosen, index, t(language.name));
            }
        });
    });
    if chosen != current {
        editor.write_texts_in(chosen, ui.ctx());
    }
    chosen != current
}

fn chapter(editor: &mut CelesteMapEditor, ui: &mut Ui, row: &mut Row) -> Option<Asked> {
    let open = editor.map.as_ref().map(|map| map.path.clone());
    let mut asked = None;
    ui.horizontal(|ui| {
        if icon(ui, row.icon.as_ref()) {
            asked = Some(Asked::Icon(row.chapter.clone()));
        }
        ui.allocate_ui(vec2(NAME_WIDTH, 28.0), |ui| {
            row.name.show(editor, ui);
        });
        for side in [Side::A, Side::B, Side::C] {
            let Some(map) = row.chapter.map(side) else {
                // The game forgets a C-side without a B-side.
                let possible = side != Side::C || row.chapter.map(Side::B).is_some();
                let text = RichText::new(format!("+ {side:?}")).color(TEXT_MUTED);
                let help = match side {
                    Side::C => "Add a C-side, which looks like the A-side",
                    _ => "Add a B-side, which looks like the A-side. Players open it with the cassette",
                };
                let add = ui.add_enabled_ui(possible, |ui| ui.add_sized(SIDE, Button::new(text).frame(false))).inner;
                if add.on_hover_text(t(help)).on_disabled_hover_text(t("A C-side needs a B-side first")).clicked() {
                    asked = Some(Asked::Add(row.chapter.clone(), side));
                }
                continue;
            };
            let current = open.as_ref() == Some(map);
            let button = Button::new(format!("{side:?}"));
            let button = if current { button.stroke(egui::Stroke::new(1.5, ACCENT)) } else { button };
            if ui.add_sized(SIDE, button).on_hover_text(t(if current { "Open now" } else { "Open" })).clicked() && !current {
                asked = Some(Asked::Open(map.clone()));
            }
        }
    });
    asked
}

/// The image of a chapter, to change with a click.
fn icon(ui: &mut Ui, image: Option<&TextureHandle>) -> bool {
    let (rect, button) = ui.allocate_exact_size(ICON, Sense::click());
    let edge = if button.hovered() { ACCENT } else { EDGE };
    ui.painter().rect_stroke(rect, 6.0, egui::Stroke::new(1.0, edge));
    match image {
        Some(image) => {
            let whole = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
            let inside = rect.shrink(3.0);
            let size = image.size_vec2();
            let place = Rect::from_center_size(rect.center(), size * (inside.size() / size).min_elem());
            let mut mesh = egui::Mesh::with_texture(image.id());
            mesh.add_rect_with_uv(place, whole, Color32::WHITE);
            ui.painter().add(egui::Shape::mesh(mesh));
        }
        None => {
            let font = egui::FontId::proportional(18.0);
            ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, "+", font, TEXT_MUTED);
        }
    }
    button.on_hover_text(t("Choose the image of the chapter")).clicked()
}
