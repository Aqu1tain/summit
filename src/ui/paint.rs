use eframe::egui::epaint::{Mesh, Vertex};
use eframe::egui::{Color32, Painter, Rect, Shape, TextureId};

use crate::app::camera::Camera;
use crate::data::celeste_atlas::Image;

/// Merges consecutive quads sharing a texture into one mesh, keeping their order.
pub struct Batch {
    camera: Camera,
    visible: Rect,
    meshes: Vec<Mesh>,
}

impl Batch {
    pub fn new(camera: Camera, visible: Rect) -> Self {
        Self { camera, visible, meshes: Vec::new() }
    }

    pub fn visible(&self) -> Rect {
        self.visible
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
