//! Panels on the sides of the window or floating over the map, moved by their headers.

use eframe::egui::{
    self, pos2, vec2, Align2, Area, CursorIcon, Frame, Id, LayerId, Order, Pos2, Rect, Response, Rounding, Sense,
    SidePanel, Stroke, TextStyle, Ui, Vec2,
};

use crate::app::layout::{within_reach, Held, Panel, Place, Side, SMALLEST_FLOATING};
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
const TAB_PADDING: f32 = 8.0;
/// Closer to the press than that, it is a click.
const CARRIED_FROM: f32 = 6.0;

/// A panel held by its tab, or a group held by the rest of its header.
#[derive(Clone, Copy)]
struct Moving {
    held: Held,
    title: &'static str,
    /// From the corner of the group to the pointer.
    grab: Vec2,
    size: Vec2,
    /// Where the press was, until the pointer leaves it for good.
    pressed_at: Option<Pos2>,
}

#[derive(Default)]
pub struct Docks {
    moving: Option<Moving>,
    /// Where docked groups are on screen, by the panel in front.
    placed: Vec<(Side, Panel, Rect)>,
    /// Where tabs are, each with the room it has to be grabbed.
    tabs: Vec<(Panel, Rect)>,
    sides: Vec<(Side, Rect)>,
}

impl Docks {
    pub fn rect_of(&self, panel: Panel) -> Option<Rect> {
        self.placed.iter().find(|(_, other, _)| *other == panel).map(|(_, _, rect)| *rect)
    }

    pub fn tab_of(&self, panel: Panel) -> Option<Rect> {
        self.tabs.iter().find(|(other, _)| *other == panel).map(|(_, rect)| *rect)
    }
}

pub fn side(editor: &mut CelesteMapEditor, ctx: &egui::Context, side: Side) {
    if side == Side::Left {
        editor.docks.placed.clear();
        editor.docks.sides.clear();
        editor.docks.tabs.clear();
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

/// Groups one above the other, sharing the height that the folded ones leave.
fn stack(editor: &mut CelesteMapEditor, ui: &mut Ui, whole: Rect, shown: &[Panel], side: Side) {
    let unfolded = |editor: &CelesteMapEditor, panel| !editor.layout.group(panel).folded;
    let shares = shown.iter().filter(|panel| unfolded(editor, **panel));
    let shares: f32 = shares.map(|panel| editor.layout.group(*panel).share).sum();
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
        let body = if open { free * editor.layout.group(panel).share / shares } else { 0.0 };
        let rect = Rect::from_min_size(pos2(whole.left(), top), vec2(whole.width(), HEADER + body));
        show_panel(editor, ui, panel, rect);
        editor.docks.placed.push((side, panel, rect));
        top = rect.bottom();
    }
}

/// The line between two groups, to trade height when both are open.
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
    if editor.layout.group(panel).folded || rect.height() <= HEADER {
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
        Panel::Test => panels::last_test(editor, &mut inside),
    }
}

/// Folds with its arrow or a double click, closes the panel in front with its cross.
/// Tabs move one panel, the rest of the header moves the group.
fn header(editor: &mut CelesteMapEditor, ui: &mut Ui, front: Panel, rect: Rect, top: Rect) {
    let folded = editor.layout.group(front).folded;
    let rounding = if floats(editor, front) { 8.0 } else { 0.0 };
    ui.painter().rect_filled(top, rounding, theme::HEADER);
    let button = |ui: &mut Ui, center: Pos2, name: &str, icon, help: &str| -> bool {
        let button = Rect::from_center_size(center, Vec2::splat(20.0));
        let response = ui.interact(button, ui.id().with((front, name)), Sense::click());
        let color = if response.hovered() { TEXT } else { TEXT_MUTED };
        if response.hovered() {
            ui.painter().rect_filled(button, 4.0, HOVERED);
        }
        icons::paint_scaled(ui.painter(), icon, center, color, 1.0);
        response.on_hover_text(help).clicked()
    };
    let (icon, help) = if folded { (icons::FOLDED, "Unfold") } else { (icons::UNFOLDED, "Fold") };
    let fold = button(ui, top.left_center() + vec2(16.0, 0.0), "fold", icon, help);
    let close = button(ui, top.right_center() - vec2(16.0, 0.0), "close", icons::CLOSE, "Close");

    let bar = Rect::from_min_max(top.min + vec2(28.0, 0.0), top.max - vec2(28.0, 0.0));
    let mut double_clicked = false;
    let mut left = bar.left();
    let panels = editor.layout.group(front).open();
    for (panel, width) in panels.iter().zip(tab_widths(ui, &panels, bar.width())) {
        let tab = Rect::from_min_size(pos2(left, bar.top()), vec2(width, bar.height()));
        double_clicked |= show_tab(editor, ui, *panel, tab, *panel == front && panels.len() > 1, rect);
        editor.docks.tabs.push((*panel, tab));
        left = tab.right();
    }
    let rest = Rect::from_min_max(pos2(left, bar.top()), bar.max);
    let held = ui.interact(rest, Id::new(("group header", front)), Sense::click_and_drag());
    double_clicked |= held.double_clicked();
    grab(editor, ui, &held, Held::Group(front), rect);
    if fold || double_clicked {
        let group = editor.layout.group_mut(front);
        group.folded = !folded;
    }
    if close {
        editor.layout.close(front);
    }
}

/// As wide as their titles, or less when there is no room for all.
fn tab_widths(ui: &Ui, panels: &[Panel], room: f32) -> Vec<f32> {
    let font = TextStyle::Body.resolve(ui.style());
    let width = |panel: &Panel| {
        let title = ui.painter().layout_no_wrap(panel.title().to_string(), font.clone(), TEXT);
        title.size().x + TAB_PADDING * 2.0
    };
    let widths: Vec<f32> = panels.iter().map(width).collect();
    let scale = (room / widths.iter().sum::<f32>()).min(1.0);
    widths.into_iter().map(|width| width * scale).collect()
}

/// Returns whether it was double clicked.
fn show_tab(
    editor: &mut CelesteMapEditor,
    ui: &mut Ui,
    panel: Panel,
    tab: Rect,
    stands_out: bool,
    group: Rect,
) -> bool {
    let held = ui.interact(tab, Id::new(("tab", panel)), Sense::click_and_drag());
    let in_front = editor.layout.group(panel).front() == Some(panel);
    if stands_out {
        ui.painter().rect_filled(tab, 0.0, PANEL);
        let line = Rect::from_min_max(tab.left_top(), pos2(tab.right(), tab.top() + 2.0));
        ui.painter().rect_filled(line, 0.0, TEXT_SECONDARY);
    }
    let color = match (held.hovered() || held.dragged(), in_front) {
        (true, _) => TEXT,
        (false, true) => TEXT_SECONDARY,
        (false, false) => TEXT_MUTED,
    };
    let left = tab.left_center() + vec2(TAB_PADDING, 0.0);
    paint_text(ui, left, tab.width() - TAB_PADDING, panel.title(), TextStyle::Body, color);
    grab(editor, ui, &held, Held::Panel(panel), group);
    if held.clicked() && !in_front {
        editor.layout.show(panel);
        return false;
    }
    if held.middle_clicked() {
        editor.layout.close(panel);
    }
    held.double_clicked()
}

fn grab(editor: &mut CelesteMapEditor, ui: &Ui, response: &Response, held: Held, group: Rect) {
    if response.hovered() {
        ui.ctx().output().cursor_icon = CursorIcon::Grab;
    }
    if !response.drag_started() {
        return;
    }
    let (Held::Panel(panel) | Held::Group(panel)) = held;
    let pointer = ui.input().pointer.press_origin().unwrap_or(group.center_top());
    let size = group.size().max(SMALLEST_FLOATING);
    if matches!(held, Held::Panel(_)) && editor.layout.group(panel).front() != Some(panel) {
        editor.layout.show(panel);
    }
    let moving = Moving { held, title: panel.title(), grab: pointer - group.min, size, pressed_at: Some(pointer) };
    editor.docks.moving = Some(moving);
}

fn floats(editor: &CelesteMapEditor, panel: Panel) -> bool {
    matches!(editor.layout.group(panel).place, Place::Floating { .. })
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
        let folded = editor.layout.group(panel).folded;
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
        editor.layout.group_mut(panel).place = Place::floating(Rect::from_min_max(rect.min, pointer));
    }
}

enum Target {
    /// With the tabs of a panel, whose group is at this place.
    Join(Panel, Rect),
    /// On a side, above the group at this index. The line shows it.
    Dock(Side, usize, Rect),
    Float,
}

/// Shows where what is held would go, and puts it there once let go.
fn carry(editor: &mut CelesteMapEditor, ctx: &egui::Context, window: Rect) {
    let Some(Moving { held, title, grab, size, pressed_at }) = editor.docks.moving else { return };
    let (pointer, pressed) = {
        let input = ctx.input();
        (input.pointer.interact_pos(), input.pointer.any_down())
    };
    let Some(pointer) = pointer else { return };
    if pressed_at.is_some_and(|start| start.distance(pointer) < CARRIED_FROM) {
        if !pressed {
            editor.docks.moving = None;
        }
        return;
    }
    if let Some(moving) = &mut editor.docks.moving {
        moving.pressed_at = None;
    }
    let target = target(editor, pointer);
    let rect = Rect::from_min_size(within_reach(pointer - grab, window), size);
    if pressed {
        ctx.output().cursor_icon = CursorIcon::Grabbing;
        let painter = ctx.layer_painter(LayerId::new(Order::Tooltip, Id::new("moving panel")));
        match target {
            Target::Join(_, group) => {
                painter.rect(group.shrink(1.0), 4.0, ACCENT.linear_multiply(0.03), Stroke::new(2.0, ACCENT));
            }
            Target::Dock(_, _, line) => painter.rect_filled(line, 1.0, ACCENT),
            Target::Float => {
                painter.rect(rect, 8.0, PANEL.linear_multiply(0.6), Stroke::new(1.0, TEXT_MUTED));
                let font = TextStyle::Body.resolve(&ctx.style());
                let at = rect.min + vec2(28.0 + TAB_PADDING, HEADER / 2.0);
                painter.text(at, Align2::LEFT_CENTER, title, font, TEXT);
            }
        }
        return;
    }
    editor.docks.moving = None;
    let (Held::Panel(panel) | Held::Group(panel)) = held;
    match target {
        Target::Join(with, _) => editor.layout.join(held, with),
        Target::Dock(side, index, _) => editor.layout.dock(held, side, index),
        Target::Float => {
            let kept = match editor.layout.group(panel).place {
                Place::Floating { size, .. } => size.into(),
                Place::Side(_) => vec2(size.x, size.y.min(window.height() * 0.6)),
            };
            editor.layout.float(held, Rect::from_min_size(rect.min, kept));
        }
    }
}

/// The middle of a group joins it, its top and bottom go next to it.
fn target(editor: &CelesteMapEditor, pointer: Pos2) -> Target {
    let floating = editor.layout.floating().into_iter().rev().map(|(panel, rect)| {
        let folded = editor.layout.group(panel).folded;
        (panel, if folded { rect.intersect(Rect::everything_above(rect.top() + HEADER)) } else { rect })
    });
    let over = { floating }.find(|(panel, rect)| {
        let itself = editor.docks.moving.is_some_and(|moving| editor.layout.is_held(moving.held, *panel));
        !itself && rect.contains(pointer)
    });
    if let Some((panel, rect)) = over {
        return Target::Join(panel, rect);
    }
    for side in [Side::Left, Side::Right] {
        let shown = editor.docks.sides.iter().find(|(other, _)| *other == side);
        let whole = shown.map_or_else(|| empty_side(editor.canvas_rect, side), |(_, whole)| *whole);
        if !whole.contains(pointer) {
            continue;
        }
        if shown.is_none() {
            return Target::Dock(side, 0, whole);
        }
        let placed = editor.docks.placed.iter().filter(|(other, _, _)| *other == side);
        let groups: Vec<(Panel, Rect)> = placed.map(|(_, panel, rect)| (*panel, *rect)).collect();
        let edge = |rect: Rect| (rect.height() * 0.25).min(HEADER * 2.0);
        let joined = groups.iter().find(|(panel, rect)| {
            let inside = rect.shrink2(vec2(0.0, edge(*rect))).contains(pointer);
            inside && !editor.docks.moving.is_some_and(|moving| editor.layout.is_held(moving.held, *panel))
        });
        if let Some(&(panel, rect)) = joined {
            return Target::Join(panel, rect);
        }
        let index = groups.iter().filter(|(_, rect)| rect.center().y < pointer.y).count();
        let y = groups.get(index).map_or(whole.bottom() - 2.0, |(_, rect)| rect.top());
        let line = Rect::from_min_max(pos2(whole.left(), y - 2.0), pos2(whole.right(), y + 1.0));
        return Target::Dock(side, index, line);
    }
    Target::Float
}

fn empty_side(canvas: Rect, side: Side) -> Rect {
    let size = vec2(EMPTY_SIDE, canvas.height());
    match side {
        Side::Left => Rect::from_min_size(canvas.min, size),
        Side::Right => Rect::from_min_size(canvas.right_top() - vec2(EMPTY_SIDE, 0.0), size),
    }
}
