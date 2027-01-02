use eframe::egui::epaint::{Mesh, Vertex};
use eframe::egui::{Color32, Painter, Rect, Shape, TextureId, Ui};

use crate::app::camera::Camera;
use crate::data::celeste_atlas::{Image, Preview};

/// Merges quads sharing a texture into one mesh, keeping their order unless told otherwise.
pub struct Batch {
    camera: Camera,
    visible: Rect,
    meshes: Vec<Mesh>,
    /// First mesh of the quads drawn in any order, if that is what is going on.
    unordered_from: Option<usize>,
}

impl Batch {
    pub fn new(camera: Camera, visible: Rect) -> Self {
        Self { camera, visible, meshes: Vec::new(), unordered_from: None }
    }

    pub fn visible(&self) -> Rect {
        self.visible
    }

    /// For quads that never overlap, such as tiles: one mesh per texture is enough.
    pub fn in_any_order(&mut self, draw: impl FnOnce(&mut Self)) {
        self.unordered_from = Some(self.meshes.len());
        draw(self);
        self.unordered_from = None;
    }

    pub fn rect(&mut self, rect: Rect, color: Color32) {
        let rect = self.camera.rect_to_screen(rect);
        self.mesh(TextureId::default()).add_colored_rect(rect, color);
    }

    pub fn images<'a>(&mut self, images: impl IntoIterator<Item = &'a Image>) {
        for image in images {
            if image.bounds().intersects(self.visible) {
                self.image(image);
            }
        }
    }

    pub fn image(&mut self, image: &Image) {
        let corners = image.corners.map(|corner| self.camera.to_screen(corner));
        push_quad(self.mesh(image.texture_id), image, corners);
    }

    pub fn into_meshes(self) -> Vec<Mesh> {
        self.meshes
    }

    pub fn paint(self, painter: &Painter) {
        painter.extend(self.meshes.into_iter().map(Shape::mesh).collect());
    }

    fn mesh(&mut self, texture_id: TextureId) -> &mut Mesh {
        if let Some(first) = self.unordered_from {
            let same = self.meshes[first..].iter().position(|mesh| mesh.texture_id == texture_id);
            let at = same.map_or(self.meshes.len(), |at| first + at);
            if same.is_none() {
                self.meshes.push(Mesh::with_texture(texture_id));
            }
            return &mut self.meshes[at];
        }
        if self.meshes.last().map(|m| m.texture_id) != Some(texture_id) {
            self.meshes.push(Mesh::with_texture(texture_id));
        }
        self.meshes.last_mut().unwrap()
    }
}

fn push_quad(mesh: &mut Mesh, image: &Image, corners: [eframe::egui::Pos2; 4]) {
    let uv = image.uv;
    let uvs = [uv.left_top(), uv.right_top(), uv.right_bottom(), uv.left_bottom()];
    let first = mesh.vertices.len() as u32;
    mesh.indices.extend([0, 1, 2, 0, 2, 3].map(|i| first + i));
    let vertices = corners.into_iter().zip(uvs);
    mesh.vertices.extend(vertices.map(|(pos, uv)| Vertex { pos, uv, color: image.tint }));
}

/// Draws images inside a box of the interface, such as a thumbnail.
pub fn paint_fitted(painter: &Painter, images: &[Image], target: Rect) {
    let bounds = images.iter().map(Image::bounds).fold(Rect::NOTHING, Rect::union);
    paint_part(painter, images, bounds, target);
}

/// An object in a box, which moves as in the game when asked to.
pub fn paint_preview(ui: &Ui, preview: &Preview, moves: bool, target: Rect) {
    let moves = moves && preview.moves();
    let time = if moves { ui.input().time as f32 } else { 0.0 };
    let images = if moves { preview.at(time) } else { preview.still().copied().collect() };
    paint_part(ui.painter(), &images, preview.bounds(), target);
    if moves {
        ui.ctx().request_repaint();
    }
}

fn paint_part(painter: &Painter, images: &[Image], bounds: Rect, target: Rect) {
    if !bounds.is_finite() || bounds.width() <= 0.0 || bounds.height() <= 0.0 {
        return;
    }
    let scale = (target.size() / bounds.size()).min_elem().min(3.0);
    for image in images {
        let corners = image
            .corners
            .map(|corner| target.center() + (corner - bounds.center()) * scale);
        let mut mesh = Mesh::with_texture(image.texture_id);
        push_quad(&mut mesh, image, corners);
        painter.add(Shape::mesh(mesh));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{pos2, vec2, Pos2};

    fn image(texture: u64) -> Image {
        Image {
            texture_id: TextureId::User(texture),
            uv: Rect::NOTHING,
            corners: [Pos2::ZERO; 4],
            tint: Color32::WHITE,
        }
    }

    #[test]
    fn tiles_of_two_textures_make_two_meshes() {
        let visible = Rect::from_min_size(pos2(0.0, 0.0), vec2(8.0, 8.0));
        let mut batch = Batch::new(Camera::default(), visible);
        let alternate = [1, 2, 1, 2, 1].map(image);
        alternate.iter().for_each(|image| batch.image(image));
        assert_eq!(batch.meshes.len(), 5);
        batch.in_any_order(|batch| alternate.iter().for_each(|image| batch.image(image)));
        assert_eq!(batch.meshes.len(), 7);
    }
}
