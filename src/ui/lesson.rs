//! The card that leads through a first room.

use eframe::egui::{self, vec2, Color32, RichText, Ui, Vec2};

use crate::language::t;
use crate::app::guide::{Guide, Step};
use crate::app::CelesteMapEditor;
use crate::ui::icons;
use crate::ui::theme::{primary_button, TEXT, TEXT_MUTED, TEXT_SECONDARY};
use crate::ui::widgets::icon_button;

const WIDTH: f32 = 300.0;
const HEIGHT: f32 = 168.0;
const MARGIN: f32 = 16.0;
pub const DONE: Color32 = Color32::from_rgb(140, 225, 150);

pub fn show(editor: &mut CelesteMapEditor, ctx: &egui::Context) {
    editor.follow_guide();
    let Some(&Guide { step, done }) = editor.guide.as_ref() else { return };
    if done.is_some() {
        ctx.request_repaint();
    }
    let corner = editor.canvas_rect.left_bottom() + vec2(MARGIN, -HEIGHT - MARGIN);
    let area = egui::Area::new("guide").order(egui::Order::Middle).current_pos(corner);
    area.show(ctx, |ui| {
        egui::Frame::window(ui.style()).show(ui, |ui| {
            ui.set_width(WIDTH);
            ui.set_min_height(HEIGHT - MARGIN * 2.0);
            card(editor, ui, step, done.is_some());
        });
    });
}

fn card(editor: &mut CelesteMapEditor, ui: &mut Ui, step: Step, done: bool) {
    let at = Step::ALL.iter().position(|other| *other == step).unwrap_or_default();
    let last = step == Step::End;
    ui.horizontal(|ui| {
        dots(ui, at, done);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if icon_button(ui, icons::CLOSE, "Leave", "").clicked() {
                editor.guide = None;
            }
        });
    });
    let color = if done { DONE } else { TEXT };
    ui.label(RichText::new(if done { t("Done") } else { step.title() }).heading().color(color));
    ui.label(RichText::new(step.text()).color(if done { TEXT_MUTED } else { TEXT_SECONDARY }));
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        if last {
            if ui.add(primary_button("Make it my mod…")).clicked() {
                editor.keep_first_room();
            }
            if ui.button(t("Keep drawing")).clicked() {
                editor.guide = None;
            }
            return;
        }
        if step.tool().is_some_and(|tool| tool != editor.tool) && ui.button(t("Show me")).clicked() {
            editor.show_step();
        }
        if ui.button(t("Skip")).clicked() {
            editor.next_step();
        }
    });
}

/// One dot per step, full for those that are done.
fn dots(ui: &mut Ui, at: usize, done: bool) {
    let count = Step::ALL.len();
    let (rect, _) = ui.allocate_exact_size(vec2(count as f32 * 12.0, 20.0), egui::Sense::hover());
    for i in 0..count {
        let center = rect.left_center() + Vec2::new(5.0 + i as f32 * 12.0, 0.0);
        let color = match i.cmp(&at) {
            std::cmp::Ordering::Less => DONE,
            std::cmp::Ordering::Equal if done => DONE,
            std::cmp::Ordering::Equal => TEXT,
            std::cmp::Ordering::Greater => TEXT_MUTED.linear_multiply(0.4),
        };
        ui.painter().circle_filled(center, 3.0, color);
    }
}
