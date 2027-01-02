//! Panels on the sides of the window or floating over the map, moved by their headers.

use eframe::egui::{
    self, pos2, vec2, Align2, Area, CursorIcon, Frame, Id, LayerId, Order, Pos2, Rect, Response, Rounding, Sense,
    SidePanel, Stroke, TextStyle, Ui, Vec2,
};

use crate::app::layout::{within_reach, Panel, Place, Side, SMALLEST_FLOATING};
use crate::app::CelesteMapEditor;
use crate::ui::theme::{self, ACCENT, EDGE, HAIRLINE, HOVERED, PANEL, TEXT, TEXT_MUTED, TEXT_SECONDARY};
use crate::ui::widgets::paint_text;
use crate::ui::{icons, library, panels};

const HEADER: f32 = 28.0;
const SPLITTER: f32 = 7.0;
const WIDTHS: std::ops::RangeInclusive<f32> = 200.0..=520.0;
/// Where to drop a panel when there is nothing on that side.
const EMPTY_SIDE: f32 = 48.0;
const GRIP: f32 = 14.0;

/// A panel held by its header.
pub struct Moving {
    panel: Panel,
    /// From the corner of the panel to the pointer.
    grab: Vec2,
    size: Vec2,
}

#[derive(Default)]
pub struct Docks {
    moving: Option<Moving>,
    /// Where docked panels are on screen.
    placed: Vec<(Side, Panel, Rect)>,
    sides: Vec<(Side, Rect)>,
}

impl Docks {
    pub fn rect_of(&self, panel: Panel) -> Option<Rect> {
        self.placed.iter().find(|(_, other, _)| *other == panel).map(|(_, _, rect)| *rect)
    }
}

pub fn side(editor: &mut CelesteMapEditor, ctx: &egui::Context, side: Side) {
    if side == Side::Left {
        editor.docks.placed.clear();
        editor.docks.sides.clear();
    }
    let shown = editor.layout.on(side);
    if editor.map.is_none() || editor.panels_hidden || shown.is_empty() {
        return;
    }
    let width = &editor.layout.widths[side as usize];
    let panel = match side {
        Side::Left => SidePanel::left("left panels"),
        Side::Right => SidePanel::right("right panels"),
    };
    let panel = panel.frame(Frame::none().fill(PANEL)).default_width(*width).width_range(WIDTHS);
    let whole = panel.show(ctx, |ui| {
        let whole = ui.max_rect();
        ui.allocate_rect(whole, Sense::hover());
        stack(editor, ui, whole, &shown, side);
        whole
    });
    let whole = whole.inner;
    editor.layout.widths[side as usize] = whole.width().round();
    editor.docks.sides.push((side, whole));
}

/// Panels one above the other, sharing the height that the folded ones leave.
fn stack(editor: &mut CelesteMapEditor, ui: &mut Ui, whole: Rect, shown: &[Panel], side: Side) {
    let unfolded = |editor: &CelesteMapEditor, panel| !editor.layout.get(panel).folded;
    let shares = shown.iter().filter(|panel| unfolded(editor, **panel));
    let shares: f32 = shares.map(|panel| editor.layout.get(*panel).share).sum();
    let taken = shown.len() as f32 * (HEADER + SPLITTER) - SPLITTER;
    let free = (whole.height() - taken).max(0.0);

    let mut top = whole.top();
    for (i, &panel) in shown.iter().enumerate() {
        let open = unfolded(editor, panel);
        if i > 0 {
            let strip = Rect::from_min_size(pos2(whole.left(), top), vec2(whole.width(), SPLITTER));
            let above = shown[..i].iter().rev().copied().find(|&above| unfolded(editor, above));
            splitter(editor, ui, strip, above.filter(|_| open).map(|above| (above, panel)), shares / free);
            top += SPLITTER;
        }
        let body = if open { free * editor.layout.get(panel).share / shares } else { 0.0 };
        let rect = Rect::from_min_size(pos2(whole.left(), top), vec2(whole.width(), HEADER + body));
        show_panel(editor, ui, panel, rect);
        editor.docks.placed.push((side, panel, rect));
        top = rect.bottom();
    }
}

/// The line between two panels, to trade height when both are open.
fn splitter(
    editor: &mut CelesteMapEditor,
    ui: &mut Ui,
    strip: Rect,
    between: Option<(Panel, Panel)>,
    share_per_point: f32,
) {
    let mut color = HAIRLINE;
    if let Some((above, below)) = between {
        let handle = ui.interact(strip, ui.id().with(("splitter", below)), Sense::drag());
        if handle.hovered() || handle.dragged() {
            color = TEXT_MUTED;
            ui.ctx().output().cursor_icon = CursorIcon::ResizeVertical;
        }
        if handle.dragged() {
            editor.layout.share(above, below, handle.drag_delta().y * share_per_point);
        }
    }
    ui.painter().hline(strip.x_range(), strip.center().y, Stroke::new(1.0, color));
}

fn show_panel(editor: &mut CelesteMapEditor, ui: &mut Ui, panel: Panel, rect: Rect) {
    let top = Rect::from_min_size(rect.min, vec2(rect.width(), HEADER));
    header(editor, ui, panel, rect, top);
    if editor.layout.get(panel).folded || rect.height() <= HEADER {
        return;
    }
    let body = Rect::from_min_max(top.left_bottom(), rect.max);
    let mut inside = ui.child_ui_with_id_source(body.shrink2(vec2(12.0, 4.0)), *ui.layout(), panel);
    inside.set_clip_rect(body.intersect(ui.clip_rect()));
    match panel {
        Panel::Rooms => panels::rooms(editor, &mut inside),
        Panel::Map => panels::overview(editor, &mut inside),
        Panel::Properties => library::properties(editor, &mut inside),
        Panel::Objects => library::objects_of_room(editor, &mut inside),
        Panel::History => panels::history_list(editor, &mut inside),
    }
}

/// Folds with its arrow or a double click, closes with its cross and moves with the rest.
fn header(editor: &mut CelesteMapEditor, ui: &mut Ui, panel: Panel, rect: Rect, top: Rect) {
    let folded = editor.layout.get(panel).folded;
    ui.painter().rect_filled(top, if floats(editor, panel) { 8.0 } else { 0.0 }, theme::HEADER);
    let button = |ui: &mut Ui, center: Pos2, name: &str, icon, help: &str| -> Response {
        let button = Rect::from_center_size(center, Vec2::splat(20.0));
        let response = ui.interact(button, ui.id().with((panel, name)), Sense::click());
        let color = if response.hovered() { TEXT } else { TEXT_MUTED };
        if response.hovered() {
            ui.painter().rect_filled(button, 4.0, HOVERED);
        }
        icons::paint_scaled(ui.painter(), icon, center, color, 1.0);
        response.on_hover_text(help)
    };
    let (icon, help) = if folded { (icons::FOLDED, "Unfold") } else { (icons::UNFOLDED, "Fold") };
    let fold = button(ui, top.left_center() + vec2(16.0, 0.0), "fold", icon, help).clicked();
    let close = button(ui, top.right_center() - vec2(16.0, 0.0), "close", icons::CLOSE, "Close").clicked();

    let bar = Rect::from_min_max(top.min + vec2(28.0, 0.0), top.max - vec2(28.0, 0.0));
    let bar_id = Id::new(("panel header", panel));
    let held = ui.interact(bar, bar_id, Sense::click_and_drag());
    let color = if held.hovered() || held.dragged() { TEXT } else { TEXT_SECONDARY };
    paint_text(ui, bar.left_center(), bar.width(), panel.title(), TextStyle::Body, color);
    if held.hovered() {
        ui.ctx().output().cursor_icon = CursorIcon::Grab;
    }
    if held.drag_started() {
        let pointer = ui.input().pointer.press_origin().unwrap_or(top.center());
        let size = rect.size().max(SMALLEST_FLOATING);
        editor.docks.moving = Some(Moving { panel, grab: pointer - rect.min, size });
    }
    let placed = editor.layout.get_mut(panel);
    if fold || held.double_clicked() {
        placed.folded = !folded;
    }
    if close {
        placed.open = false;
    }
}

fn floats(editor: &CelesteMapEditor, panel: Panel) -> bool {
    matches!(editor.layout.get(panel).place, Place::Floating { .. })
}

/// Panels over the map, then what is being moved on top of everything.
pub fn floating(editor: &mut CelesteMapEditor, ctx: &egui::Context) {
    if editor.map.is_none() || editor.panels_hidden {
        editor.docks.moving = None;
        return;
    }
    let window = ctx.input().screen_rect();
    for (panel, rect) in editor.layout.floating() {
        let corner = within_reach(rect.min, window);
        let folded = editor.layout.get(panel).folded;
        let size = if folded { vec2(rect.width(), HEADER) } else { rect.size() };
        let area = Area::new(("floating panel", panel)).order(Order::Middle).movable(false);
        area.current_pos(corner).show(ctx, |ui| {
            ui.set_enabled(editor.dialog.is_none() && editor.pending.is_none());
            let (rect, _) = ui.allocate_exact_size(size, Sense::click());
            let shadow = ctx.style().visuals.window_shadow;
            ui.painter().add(shadow.tessellate(rect, Rounding::same(8.0)));
            ui.painter().rect(rect, 8.0, PANEL, Stroke::new(1.0, EDGE));
            show_panel(editor, ui, panel, rect);
            if !folded {
                resize(editor, ui, panel, rect);
            }
        });
    }
    carry(editor, ctx, window);
}

fn resize(editor: &mut CelesteMapEditor, ui: &mut Ui, panel: Panel, rect: Rect) {
    let grip = Rect::from_min_max(rect.max - Vec2::splat(GRIP), rect.max);
    let held = ui.interact(grip, ui.id().with((panel, "size")), Sense::drag());
    let color = if held.hovered() || held.dragged() { TEXT } else { EDGE };
    for inset in [4.0, 8.0] {
        let ends = [pos2(rect.right() - inset, rect.bottom() - 3.0), pos2(rect.right() - 3.0, rect.bottom() - inset)];
        ui.painter().line_segment(ends, Stroke::new(1.0, color));
    }
    if held.hovered() || held.dragged() {
        ui.ctx().output().cursor_icon = CursorIcon::ResizeNwSe;
    }
    if let Some(pointer) = held.interact_pointer_pos().filter(|_| held.dragged()) {
        editor.layout.float(panel, Rect::from_min_max(rect.min, pointer));
    }
}

/// Shows where the panel being held would go, and puts it there once let go.
fn carry(editor: &mut CelesteMapEditor, ctx: &egui::Context, window: Rect) {
    let Some(Moving { panel, grab, size }) = editor.docks.moving else { return };
    let (pointer, held) = {
        let input = ctx.input();
        (input.pointer.interact_pos(), input.pointer.any_down())
    };
    let Some(pointer) = pointer else { return };
    let target = target(editor, pointer);
    let rect = Rect::from_min_size(within_reach(pointer - grab, window), size);
    if held {
        ctx.output().cursor_icon = CursorIcon::Grabbing;
        let painter = ctx.layer_painter(LayerId::new(Order::Tooltip, Id::new("moving panel")));
        match &target {
            Some((_, _, line)) => painter.rect_filled(*line, 1.0, ACCENT),
            None => {
                painter.rect(rect, 8.0, PANEL.linear_multiply(0.6), Stroke::new(1.0, TEXT_MUTED));
                let font = TextStyle::Body.resolve(&ctx.style());
                let title = rect.min + vec2(28.0, HEADER / 2.0);
                painter.text(title, Align2::LEFT_CENTER, panel.title(), font, TEXT);
            }
        }
        return;
    }
    editor.docks.moving = None;
    match target {
        Some((side, index, _)) => editor.layout.dock(panel, side, index),
        None => {
            let kept = match editor.layout.get(panel).place {
                Place::Floating { size, .. } => size.into(),
                Place::Side(_) => vec2(size.x, size.y.min(window.height() * 0.6)),
            };
            editor.layout.float(panel, Rect::from_min_size(rect.min, kept));
        }
    }
}

/// The side and the place on it under the pointer, with a line to show it.
fn target(editor: &CelesteMapEditor, pointer: Pos2) -> Option<(Side, usize, Rect)> {
    let canvas = editor.canvas_rect;
    for side in [Side::Left, Side::Right] {
        let shown = editor.docks.sides.iter().find(|(other, _)| *other == side);
        let whole = shown.map_or_else(|| empty_side(canvas, side), |(_, whole)| *whole);
        if !whole.contains(pointer) {
            continue;
        }
        if shown.is_none() {
            return Some((side, 0, whole));
        }
        let placed = editor.docks.placed.iter().filter(|(other, _, _)| *other == side);
        let rects: Vec<Rect> = placed.map(|(_, _, rect)| *rect).collect();
        let index = rects.iter().filter(|rect| rect.center().y < pointer.y).count();
        let y = rects.get(index).map_or(whole.bottom() - 2.0, |rect| rect.top());
        let line = Rect::from_min_max(pos2(whole.left(), y - 2.0), pos2(whole.right(), y + 1.0));
        return Some((side, index, line));
    }
    None
}

fn empty_side(canvas: Rect, side: Side) -> Rect {
    let size = vec2(EMPTY_SIDE, canvas.height());
    match side {
        Side::Left => Rect::from_min_size(canvas.min, size),
        Side::Right => Rect::from_min_size(canvas.right_top() - vec2(EMPTY_SIDE, 0.0), size),
    }
}
