use eframe::egui::{
    self, Color32, FontId, Mesh, Painter, Pos2, Rect, Response, Sense, Shape, Stroke,
    TextureId, Vec2,
};

use crate::app::camera::Camera;
use crate::app::{CelesteMapEditor, ViewOptions};
use crate::config::keybindings::InputBinding;
use crate::data::celeste_atlas::Image;
use crate::data::tile_xml::EMPTY_TILE;
use crate::map::room::{Room, TILE_PX};
use crate::ui::theme::{ACCENT, CANVAS, TEXT};

const ROOM_FILL: Color32 = Color32::from_rgb(30, 30, 33);
const GRID: Color32 = Color32::from_rgb(38, 38, 41);
const ROOM_OUTLINE: Color32 = Color32::from_rgb(86, 86, 92);
const LABEL_PLATE: Color32 = Color32::from_rgb(27, 27, 30);
const MARKER: Color32 = Color32::from_rgb(112, 112, 120);
const FG_FALLBACK: Color32 = Color32::from_rgb(190, 188, 184);
const BG_FALLBACK: Color32 = Color32::from_rgb(58, 57, 62);

const SOLID_TILE: char = '9';
const MIN_GRID_SPACING: f32 = 12.0;
const LABEL_PADDING: Vec2 = Vec2::new(8.0, 4.0);
const MIN_LABELLED_WIDTH: f32 = 64.0;
const OVERFLOW_MARGIN: f32 = 64.0;
const SCROLL_PER_ZOOM: f32 = 400.0;

pub fn show(editor: &mut CelesteMapEditor, ui: &mut egui::Ui) {
    let (response, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());

    if std::mem::take(&mut editor.focus_requested) {
        if let Some(room) = editor.current_room() {
            let bounds = room.bounds;
            editor.camera.frame(bounds, response.rect);
        }
    }
    editor.canvas_rect = response.rect;
    editor.pointer = response.hover_pos().map(|p| editor.camera.to_map(p));

    zoom(editor, &response);
    if !pan(editor, &response) && !editor.canvas_blocked {
        paint(editor, &response);
    }
    draw(editor, &painter, response.rect);
}

fn zoom(editor: &mut CelesteMapEditor, response: &Response) {
    let Some(cursor) = response.hover_pos() else { return };
    let (scroll, pinch) = {
        let input = response.ctx.input();
        (input.scroll_delta.y, input.zoom_delta())
    };
    let factor = pinch * (scroll / SCROLL_PER_ZOOM).exp();
    if factor != 1.0 {
        editor.camera.zoom_by(factor, cursor);
    }
}

fn pan(editor: &mut CelesteMapEditor, response: &Response) -> bool {
    let panning = is_held(&editor.key_bindings.pan, response);
    if panning {
        editor.camera.pan(response.ctx.input().pointer.delta());
    }
    panning
}

fn paint(editor: &mut CelesteMapEditor, response: &Response) {
    let tile = if is_held(&editor.key_bindings.place_block, response) {
        SOLID_TILE
    } else if is_held(&editor.key_bindings.remove_block, response) {
        EMPTY_TILE
    } else {
        return;
    };
    let Some(p) = editor.pointer else { return };
    let Some(map) = &mut editor.map else { return };

    if editor.view.all_rooms {
        let Some(room) = map.room_at(p) else { return };
        editor.reveal_requested |= editor.current_room != room;
        editor.current_room = room;
    }
    map.set_tile(editor.current_room, p, tile, editor.assets.as_ref());
}

fn is_held(binding: &InputBinding, response: &Response) -> bool {
    match binding {
        InputBinding::MouseButton(button) => response.dragged_by(*button),
        InputBinding::Key(key) => {
            response.hovered()
                && !response.ctx.wants_keyboard_input()
                && response.ctx.input().key_down(*key)
        }
    }
}

fn draw(editor: &CelesteMapEditor, painter: &Painter, viewport: Rect) {
    let camera = &editor.camera;
    let visible = camera.rect_to_map(viewport);
    let rooms: Vec<(usize, &Room)> = editor
        .map
        .iter()
        .flat_map(|map| map.rooms.iter().enumerate())
        .filter(|(i, _)| editor.view.all_rooms || *i == editor.current_room)
        .filter(|(_, room)| room.bounds.expand(OVERFLOW_MARGIN).intersects(visible))
        .collect();

    painter.rect_filled(viewport, 0.0, CANVAS);
    for (_, room) in &rooms {
        painter.rect_filled(camera.rect_to_screen(room.bounds), 0.0, ROOM_FILL);
    }
    if editor.view.grid {
        draw_grid(painter, camera, viewport);
    }

    let mut batch = Batch::new(*camera, visible);
    for (_, room) in &rooms {
        batch.room(room, &editor.view);
    }
    painter.extend(batch.meshes.into_iter().map(Shape::mesh).collect());

    for (i, room) in &rooms {
        draw_overlay(editor, painter, room, *i == editor.current_room);
    }
    draw_hovered_cell(editor, painter);
}

fn draw_grid(painter: &Painter, camera: &Camera, viewport: Rect) {
    let mut step = TILE_PX;
    while step * camera.scale() < MIN_GRID_SPACING {
        step *= 2.0;
    }
    let visible = camera.rect_to_map(viewport);
    let stroke = Stroke::new(1.0, GRID);
    let lines = |min: f32, max: f32| {
        ((min / step).ceil() as i32..=(max / step).floor() as i32).map(move |i| i as f32 * step)
    };

    for x in lines(visible.min.x, visible.max.x) {
        let x = camera.to_screen(Pos2::new(x, 0.0)).x;
        painter.line_segment([Pos2::new(x, viewport.min.y), Pos2::new(x, viewport.max.y)], stroke);
    }
    for y in lines(visible.min.y, visible.max.y) {
        let y = camera.to_screen(Pos2::new(0.0, y)).y;
        painter.line_segment([Pos2::new(viewport.min.x, y), Pos2::new(viewport.max.x, y)], stroke);
    }
}

fn draw_overlay(editor: &CelesteMapEditor, painter: &Painter, room: &Room, current: bool) {
    let rect = editor.camera.rect_to_screen(room.bounds);

    if editor.view.entities {
        for marker in &room.markers {
            let marker = editor.camera.rect_to_screen(*marker);
            painter.rect_stroke(marker, 0.0, Stroke::new(1.0, MARKER));
        }
    }
    let stroke = match current {
        true => Stroke::new(2.0, ACCENT),
        false => Stroke::new(1.0, ROOM_OUTLINE),
    };
    painter.rect_stroke(rect, 0.0, stroke);

    if editor.view.labels && rect.width() > MIN_LABELLED_WIDTH {
        let label = painter.layout_no_wrap(room.name.clone(), FontId::monospace(13.0), TEXT);
        let plate = Rect::from_min_size(rect.min, label.size() + LABEL_PADDING * 2.0);
        painter.rect_filled(plate, 0.0, LABEL_PLATE);
        painter.galley(plate.min + LABEL_PADDING, label);
    }
}

fn draw_hovered_cell(editor: &CelesteMapEditor, painter: &Painter) {
    let Some((room, cell)) = editor.hovered_cell() else { return };
    let rect = editor.camera.rect_to_screen(room.fg.cell_rect(cell));
    painter.rect_stroke(rect, 0.0, Stroke::new(1.0, Color32::WHITE));
}

/// Merges consecutive quads sharing a texture into one mesh, keeping their order.
struct Batch {
    camera: Camera,
    visible: Rect,
    meshes: Vec<Mesh>,
}

impl Batch {
    fn new(camera: Camera, visible: Rect) -> Self {
        Self { camera, visible, meshes: Vec::new() }
    }

    fn room(&mut self, room: &Room, view: &ViewOptions) {
        self.tiles(room.bg.filled_cells(self.visible), BG_FALLBACK);
        self.images(&room.bg_decals);
        if view.entities {
            self.images(&room.entities);
        }
        if view.fg_tiles {
            self.tiles(room.fg.filled_cells(self.visible), FG_FALLBACK);
        }
        if view.fg_decals {
            self.images(&room.fg_decals);
        }
    }

    fn tiles<'a>(
        &mut self,
        cells: impl Iterator<Item = (Rect, Option<&'a Image>)>,
        fallback: Color32,
    ) {
        for (rect, image) in cells {
            match image {
                Some(image) => self.image(image),
                None => {
                    let rect = self.camera.rect_to_screen(rect);
                    self.mesh(TextureId::default()).add_colored_rect(rect, fallback);
                }
            }
        }
    }

    fn images(&mut self, images: &[Image]) {
        for image in images {
            if Rect::from_two_pos(image.rect.min, image.rect.max).intersects(self.visible) {
                self.image(image);
            }
        }
    }

    fn image(&mut self, image: &Image) {
        let rect = self.camera.rect_to_screen(image.rect);
        self.mesh(image.texture_id).add_rect_with_uv(rect, image.uv, Color32::WHITE);
    }

    fn mesh(&mut self, texture_id: TextureId) -> &mut Mesh {
        if self.meshes.last().map(|m| m.texture_id) != Some(texture_id) {
            self.meshes.push(Mesh::with_texture(texture_id));
        }
        self.meshes.last_mut().unwrap()
    }
}
