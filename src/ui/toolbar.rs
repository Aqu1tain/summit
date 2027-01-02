use eframe::egui::style::Margin;
use eframe::egui::{
    self, vec2, Align2, Area, Color32, FontId, Frame, Id, Order, Pos2, Response, RichText, Rounding,
    Sense, SidePanel, Stroke, Ui, Vec2,
};

use crate::language::t;
use crate::app::guide::Guide;
use crate::app::CelesteMapEditor;
use crate::ui::lesson::DONE;
use crate::ui::theme::{
    HAIRLINE, HOVERED, PANEL, RAISED, TEXT, TEXT_MUTED, TEXT_SECONDARY,
};
use crate::ui::icons::{self, Icon};
use crate::ui::tools::Tool;
use crate::ui::widgets::font_for_words;

const WIDTH: f32 = 52.0;
const BUTTON: f32 = 40.0;
const NAMED_BUTTON: Vec2 = vec2(64.0, 52.0);
const NAME_SIZE: f32 = 11.0;
const GROUP_GAP: f32 = 17.0;

/// Enough to make a map.
const SIMPLE: [Tool; 6] = [Tool::Select, Tool::Place, Tool::Brush, Tool::Rectangle, Tool::Rooms, Tool::Plan];

const GROUPS: [&[Tool]; 3] = [
    &[Tool::Select, Tool::Area, Tool::Place],
    &[Tool::Brush, Tool::Rectangle, Tool::Ellipse, Tool::Line, Tool::Fill],
    &[Tool::Rooms, Tool::Plan, Tool::Decor],
];

pub fn show(editor: &mut CelesteMapEditor, ctx: &egui::Context) {
    if editor.map.is_none() {
        return;
    }
    // With their names under them, tools need no learning.
    let named = editor.simple;
    let size = if named { NAMED_BUTTON } else { Vec2::splat(BUTTON) };
    let margin = Margin::symmetric((WIDTH - BUTTON) / 2.0, 12.0);
    let frame = Frame::none().fill(PANEL).inner_margin(margin);
    let panel = SidePanel::left("tools").frame(frame).resizable(false);
    // The margins are added to this width.
    panel.width_range(size.x..=size.x).default_width(size.x).show(ctx, |ui| {
        ui.set_width(size.x);
        ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
        for (i, group) in GROUPS.iter().enumerate() {
            if i > 0 {
                divider(ui);
            }
            for &tool in *group {
                if editor.simple && !SIMPLE.contains(&tool) && editor.tool != tool {
                    continue;
                }
                let button = tool_button(ui, tool, editor.tool == tool, size);
                if editor.guide.as_ref().and_then(Guide::points_to) == Some(tool) {
                    let rect = button.rect.expand(1.0);
                    ui.painter().rect_stroke(rect, Rounding::same(9.0), Stroke::new(2.0, DONE));
                }
                if button.clicked() {
                    editor.cancel_gesture();
                    editor.tool = tool;
                }
            }
        }
        divider(ui);
        let (rect, button) = ui.allocate_exact_size(vec2(size.x, 28.0), Sense::click());
        let pointed = button.hovered() || button.has_focus();
        if pointed {
            ui.painter().rect_filled(rect, Rounding::same(8.0), HOVERED);
        }
        let (text, help) = match editor.simple {
            true => (t("More"), t("Every tool and setting")),
            false => (t("Less"), t("Only the tools and settings that most maps need")),
        };
        let color = if pointed { TEXT } else { TEXT_MUTED };
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, text, FontId::proportional(NAME_SIZE), color);
        if button.on_hover_text(help).clicked() {
            editor.simple = !editor.simple;
        }
    });
}

fn divider(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), GROUP_GAP), Sense::hover());
    let line = rect.shrink2(vec2(8.0, 0.0)).x_range();
    ui.painter().hline(line, rect.center().y, Stroke::new(1.0, HAIRLINE));
}

fn tool_button(ui: &mut Ui, tool: Tool, active: bool, size: Vec2) -> Response {
    let (rect, button) = ui.allocate_exact_size(size, Sense::click());
    let pointed = button.hovered() || button.has_focus();
    let (fill, color) = match (active, pointed) {
        (true, _) => (TEXT, PANEL),
        (false, true) => (HOVERED, TEXT),
        (false, false) => (Color32::TRANSPARENT, TEXT_SECONDARY),
    };
    ui.painter().rect_filled(rect, Rounding::same(8.0), fill);
    if size == NAMED_BUTTON {
        icons::paint(ui.painter(), icon(tool), rect.center() - vec2(0.0, 8.0), color);
        let below = rect.center_bottom() - vec2(0.0, 5.0);
        let font = font_for_words(ui, tool.label(), rect.width() - 6.0, NAME_SIZE);
        ui.painter().text(below, Align2::CENTER_BOTTOM, tool.label(), font, color);
    } else {
        icons::paint(ui.painter(), icon(tool), rect.center(), color);
    }
    if pointed {
        describe(ui.ctx(), tool, rect.right_center() + vec2(12.0, 0.0));
    }
    button
}

fn describe(ctx: &egui::Context, tool: Tool, left_center: Pos2) {
    let tip = Area::new(Id::new("tool_tip")).order(Order::Tooltip).interactable(false);
    let frame = Frame::popup(&ctx.style());
    tip.fixed_pos(left_center - vec2(0.0, BUTTON / 2.0)).show(ctx, |ui| {
        frame.show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(tool.label()).color(TEXT));
                keycap(ui, &format!("{:?}", tool.key()));
            });
            ui.spacing_mut().item_spacing.y = 4.0;
            for gesture in tool.hint().split(", ") {
                ui.label(RichText::new(capitalized(gesture)).color(TEXT_MUTED).size(13.0));
            }
        });
    });
}

fn capitalized(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}

fn keycap(ui: &mut Ui, key: &str) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
    ui.painter().rect(rect, Rounding::same(4.0), RAISED, Stroke::new(1.0, HOVERED));
    let font = FontId::monospace(12.0);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, key, font, TEXT_SECONDARY);
}

fn icon(tool: Tool) -> Icon {
    match tool {
        Tool::Select => [
            "..#.........",
            "..##........",
            "..###.......",
            "..####......",
            "..#####.....",
            "..######....",
            "..#######...",
            "..########..",
            "..#####.....",
            "..##.##.....",
            "..#...##....",
            "......##....",
        ],
        Tool::Area => [
            "###.####.###",
            "#..........#",
            "#..........#",
            "....oooo....",
            "#...oooo...#",
            "#...oooo...#",
            "#...oooo...#",
            "#...oooo...#",
            "............",
            "#..........#",
            "#..........#",
            "###.####.###",
        ],
        Tool::Place => [
            "...o.oo.o...",
            "....oooo....",
            "..###oo###..",
            ".##########.",
            ".##.##.##.#.",
            ".##########.",
            ".#.##.##.##.",
            "..########..",
            "..##.##.##..",
            "...######...",
            "....####....",
            ".....##.....",
        ],
        Tool::Brush => [
            "..........oo",
            ".........ooo",
            "........ooo.",
            ".......ooo..",
            "......ooo...",
            ".....ooo....",
            "...##oo.....",
            "..####......",
            ".#####......",
            ".#####......",
            "#####.......",
            "###.........",
        ],
        Tool::Rectangle => [
            "............",
            "############",
            "#oooooooooo#",
            "#oooooooooo#",
            "#oooooooooo#",
            "#oooooooooo#",
            "#oooooooooo#",
            "#oooooooooo#",
            "#oooooooooo#",
            "#oooooooooo#",
            "############",
            "............",
        ],
        Tool::Ellipse => [
            "............",
            "....####....",
            "..##oooo##..",
            ".#oooooooo#.",
            ".#oooooooo#.",
            "#oooooooooo#",
            "#oooooooooo#",
            ".#oooooooo#.",
            ".#oooooooo#.",
            "..##oooo##..",
            "....####....",
            "............",
        ],
        Tool::Line => [
            ".........###",
            ".........###",
            ".........###",
            "........o...",
            ".......o....",
            "......o.....",
            ".....o......",
            "....o.......",
            "...o........",
            "###.........",
            "###.........",
            "###.........",
        ],
        Tool::Fill => [
            "....#.......",
            "....##......",
            "...#..#.....",
            "..#....#....",
            ".#......#...",
            "##########..",
            ".########.o.",
            "..######..o.",
            "...####..ooo",
            "....##...ooo",
            ".........ooo",
            "............",
        ],
        Tool::Rooms => [
            "########....",
            "#oooooo#....",
            "#oooooo#....",
            "#oooooo#....",
            "########....",
            "............",
            "....########",
            "....#......#",
            "....#......#",
            "....#......#",
            "....########",
            "............",
        ],
        Tool::Plan => [
            "############",
            "#oooooooooo#",
            "#o.......oo#",
            "#o.......oo#",
            "#o...#####o#",
            "#o...#...#o#",
            "#o...#...oo#",
            "#o####...oo#",
            "#o.......oo#",
            "#o.......oo#",
            "#oooooooooo#",
            "############",
        ],
        Tool::Decor => [
            ".........oo.",
            "........oooo",
            "....#...oooo",
            "...###...oo.",
            "...###......",
            "..#####..#..",
            "..#####.###.",
            ".##########.",
            ".###########",
            "############",
            "############",
            "............",
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tool_has_a_button_and_a_square_icon() {
        for tool in Tool::ALL {
            assert!(GROUPS.concat().contains(&tool), "{tool:?}");
            assert!(icon(tool).iter().all(|row| row.len() == 12), "{tool:?}");
        }
    }
}
