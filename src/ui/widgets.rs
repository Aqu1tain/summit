//! Pieces shared by the panels and the dialogs.

use eframe::egui::{
    self, vec2, Align2, Color32, FontId, Key, LayerId, Order, Painter, Pos2, Rect, Response, RichText,
    Rounding, Sense, Stroke, TextEdit, TextStyle, Ui, Vec2,
};

use crate::language::t;
use crate::ui::icons::{self, Icon};
use crate::ui::theme::{window_frame, EDGE, HOVERED, RAISED, TEXT, TEXT_MUTED, TEXT_SECONDARY};

const CAP: f32 = 20.0;
const CAP_GAP: f32 = 4.0;
const SMALLEST_TEXT: f32 = 8.0;
const ICON_BUTTON: Vec2 = vec2(28.0, 28.0);

/// Shortcuts are written for macOS, other systems use Ctrl.
pub fn keys(text: &str) -> String {
    // Elsewhere, `Delete` is something to do rather than a key.
    let text = if text == "Delete" { text } else { t(text) };
    if cfg!(target_os = "macos") { text.to_string() } else { text.replace("Cmd", "Ctrl") }
}

/// Draws the keys of a shortcut like `Shift Cmd G`, ending at a point.
pub fn paint_keys(painter: &Painter, text: &str, right_center: Pos2) {
    let mut right = right_center.x;
    for key in keys(text).split_whitespace().rev() {
        let label = painter.layout_no_wrap(key.to_string(), FontId::proportional(11.0), TEXT_SECONDARY);
        let width = (label.size().x + 10.0).max(CAP);
        let center = egui::pos2(right - width / 2.0, right_center.y);
        let cap = Rect::from_center_size(center, vec2(width, CAP));
        painter.rect(cap, Rounding::same(4.0), RAISED, Stroke::new(1.0, EDGE));
        painter.galley((cap.center() - label.size() / 2.0).round(), label);
        right = cap.left() - CAP_GAP;
    }
}

pub fn keys_width(ui: &Ui, text: &str) -> f32 {
    let width = |key: &str| {
        let label = key.to_string();
        let galley = ui.painter().layout_no_wrap(label, FontId::proportional(11.0), TEXT);
        (galley.size().x + 10.0).max(CAP) + CAP_GAP
    };
    keys(text).split_whitespace().map(width).sum()
}

pub fn show_keys(ui: &mut Ui, text: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(keys_width(ui, text), CAP), Sense::hover());
    paint_keys(ui.painter(), text, rect.right_center());
}

/// Says what a button does and how to do it from the keyboard.
pub fn explain(response: Response, label: &str, shortcut: &str) -> Response {
    response.on_hover_ui(|ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(t(label)).color(TEXT));
            if !shortcut.is_empty() {
                show_keys(ui, shortcut);
            }
        });
    })
}

/// Smaller when a word is too long for the width, as in German or Russian. Asian words can be cut anywhere.
pub fn font_for_words(ui: &Ui, text: &str, width: f32, size: f32) -> FontId {
    let words = text.split([' ', '-']).filter(|word| word.chars().all(|letter| letter < '\u{2e80}'));
    let font = FontId::proportional(size);
    let widths = words.map(|word| ui.painter().layout_no_wrap(word.to_string(), font.clone(), TEXT).size().x);
    FontId::proportional((size * width / widths.fold(width, f32::max)).max(SMALLEST_TEXT))
}

pub fn icon_button(ui: &mut Ui, icon: Icon, label: &str, shortcut: &str) -> Response {
    let (rect, button) = ui.allocate_exact_size(ICON_BUTTON, Sense::click());
    button.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, label));
    let pointed = button.hovered() || button.has_focus();
    if pointed {
        let fill = if button.is_pointer_button_down_on() { RAISED } else { HOVERED };
        ui.painter().rect_filled(rect, 6.0, fill);
    }
    let color = if pointed { TEXT } else { TEXT_SECONDARY };
    icons::paint_scaled(ui.painter(), icon, rect.center(), color, 1.5);
    explain(button, label, shortcut)
}

/// Part of a panel that folds, and stays the way it was left.
pub fn section(ui: &mut Ui, title: &str, open: bool, contents: impl FnOnce(&mut Ui)) {
    let id = ui.make_persistent_id(("section", title));
    let mut shown = ui.data().get_temp(id).unwrap_or(open);
    ui.add_space(4.0);
    let (rect, header) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
    let pointed = header.hovered() || header.has_focus();
    let color = if pointed { TEXT } else { TEXT_MUTED };
    let icon = if shown { icons::UNFOLDED } else { icons::FOLDED };
    icons::paint_scaled(ui.painter(), icon, rect.right_center() - vec2(10.0, 0.0), color, 1.0);
    paint_text(ui, rect.left_center(), rect.width() - 24.0, t(title), TextStyle::Body, TEXT);
    if header.clicked() {
        shown = !shown;
        ui.data().insert_temp(id, shown);
    }
    if shown {
        contents(ui);
    }
}

/// A box to type in, as tall as the other controls.
pub fn field(text: &mut String) -> TextEdit<'_> {
    TextEdit::singleline(text).margin(vec2(8.0, 6.0)).desired_width(f32::INFINITY)
}

/// A box to type in, with what to look for. Escape empties it.
pub fn search(ui: &mut Ui, text: &mut String, hint: &str) -> Response {
    let field = ui.add(field(text).hint_text(t(hint)));
    if text.is_empty() {
        return field;
    }
    let clear = Rect::from_center_size(field.rect.right_center() - vec2(14.0, 0.0), Vec2::splat(20.0));
    // The field takes every click over it, so the cross looks at where those are.
    let pointer = ui.input().pointer.interact_pos();
    let over = field.hovered() && pointer.is_some_and(|pointer| clear.contains(pointer));
    if over {
        ui.output().cursor_icon = egui::CursorIcon::PointingHand;
    }
    let color = if over { TEXT } else { TEXT_MUTED };
    icons::paint_scaled(ui.painter(), icons::CLOSE, clear.center(), color, 1.0);
    if (over && field.clicked()) || (field.lost_focus() && ui.input().key_pressed(Key::Escape)) {
        text.clear();
    }
    field
}

/// A name on the left and a detail on the right, highlighted as one line.
pub fn row(ui: &mut Ui, selected: bool, height: f32) -> (Rect, Response) {
    let (rect, row) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
    let fill = match (selected, row.hovered() || row.has_focus()) {
        (true, _) => Some(RAISED),
        (false, true) => Some(HOVERED),
        _ => None,
    };
    if let Some(fill) = fill {
        ui.painter().rect_filled(rect, 6.0, fill);
    }
    (rect, row)
}

/// Text cut with an ellipsis rather than running over its neighbour.
pub fn paint_text(ui: &Ui, left_center: Pos2, width: f32, text: &str, style: TextStyle, color: Color32) {
    let font = style.resolve(ui.style());
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), font, color);
    job.wrap = egui::epaint::text::TextWrapping { max_width: width.max(0.0), max_rows: 1, ..Default::default() };
    job.wrap.break_anywhere = true;
    let galley = ui.fonts().layout_job(job);
    let corner = Align2::LEFT_CENTER.anchor_rect(Rect::from_min_size(left_center, galley.size()));
    ui.painter().galley(corner.min.round(), galley);
}

/// A window in the middle of the screen, closed by its cross or by Escape.
/// Returns whether it is still open.
pub fn dialog(ctx: &egui::Context, title: &str, width: f32, contents: impl FnOnce(&mut Ui)) -> bool {
    let mut open = !ctx.input().key_pressed(Key::Escape);
    window(ctx, title, width, |ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            open &= !icon_button(ui, icons::CLOSE, "Close", "Esc").clicked();
        });
    }, contents);
    open
}

/// A window that only closes once one of its buttons is chosen.
pub fn question(ctx: &egui::Context, title: &str, width: f32, contents: impl FnOnce(&mut Ui)) {
    window(ctx, title, width, |_| {}, contents);
}

fn window(
    ctx: &egui::Context,
    title: &str,
    width: f32,
    beside_title: impl FnOnce(&mut Ui),
    contents: impl FnOnce(&mut Ui),
) {
    let behind = LayerId::new(Order::PanelResizeLine, egui::Id::new("behind windows"));
    let screen = ctx.input().screen_rect();
    ctx.layer_painter(behind).rect_filled(screen, 0.0, Color32::from_black_alpha(120));
    egui::Window::new(title)
        .id(egui::Id::new(("dialog", title)))
        .frame(window_frame(ctx))
        .title_bar(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_width(width);
            ui.horizontal(|ui| {
                ui.label(RichText::new(t(title)).heading().color(TEXT));
                beside_title(ui);
            });
            ui.add_space(8.0);
            contents(ui);
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Context, Event, Modifiers, PointerButton, RawInput};

    #[test]
    fn the_cross_empties_a_search() {
        let (ctx, mut text) = (Context::default(), "bi".to_string());
        let frame = |events: Vec<Event>, text: &mut String| {
            let screen = Rect::from_min_size(Pos2::ZERO, vec2(300.0, 200.0));
            let mut field = Rect::NOTHING;
            let input = RawInput { screen_rect: Some(screen), events, ..Default::default() };
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| field = search(ui, text, "Search").rect);
            });
            field
        };
        let cross = frame(vec![], &mut text).right_center() - vec2(14.0, 0.0);
        for pressed in [true, false] {
            let click = Event::PointerButton {
                pos: cross,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::default(),
            };
            frame(vec![Event::PointerMoved(cross), click], &mut text);
        }
        assert_eq!(text, "");
    }
}
