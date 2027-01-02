use eframe::egui::{Pos2, Rect, Vec2};

const PIXEL_SCALE: f32 = 2.5;
/// Far enough to fit the largest map of the game on a small screen.
const ZOOM_RANGE: std::ops::RangeInclusive<f32> = 0.001..=8.0;
const FRAME_MARGIN: f32 = 0.9;

/// Maps Celeste pixels to screen points.
#[derive(Clone, Copy)]
pub struct Camera {
    pos: Vec2,
    zoom: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Self { pos: Vec2::ZERO, zoom: 1.0 }
    }
}

impl Camera {
    /// Shows `scale` points per pixel of the map, with `corner` at the top left.
    pub fn still(corner: Pos2, scale: f32) -> Self {
        Self { pos: corner.to_vec2() * scale, zoom: scale / PIXEL_SCALE }
    }

    /// For what is drawn from the corner of the map, but stands at this point of it.
    pub fn seen_from(self, corner: Pos2) -> Self {
        Self { pos: self.pos - corner.to_vec2() * self.scale(), ..self }
    }

    pub fn zoom(&self) -> f32 {
        self.zoom
    }

    pub fn scale(&self) -> f32 {
        self.zoom * PIXEL_SCALE
    }

    pub fn to_screen(&self, p: Pos2) -> Pos2 {
        (p.to_vec2() * self.scale() - self.pos).to_pos2()
    }

    pub fn rect_to_screen(&self, rect: Rect) -> Rect {
        Rect::from_min_max(self.to_screen(rect.min), self.to_screen(rect.max))
    }

    pub fn to_map(&self, p: Pos2) -> Pos2 {
        ((p.to_vec2() + self.pos) / self.scale()).to_pos2()
    }

    pub fn rect_to_map(&self, rect: Rect) -> Rect {
        Rect::from_min_max(self.to_map(rect.min), self.to_map(rect.max))
    }

    pub fn pan(&mut self, delta: Vec2) {
        self.pos -= delta;
    }

    pub fn zoom_by(&mut self, factor: f32, center: Pos2) {
        self.zoom_to(self.zoom * factor, center);
    }

    pub fn zoom_to(&mut self, zoom: f32, center: Pos2) {
        let anchor = self.to_map(center);
        self.zoom = zoom.clamp(*ZOOM_RANGE.start(), *ZOOM_RANGE.end());
        self.pos = anchor.to_vec2() * self.scale() - center.to_vec2();
    }

    pub fn center_on(&mut self, p: Pos2, viewport: Rect) {
        self.pos = p.to_vec2() * self.scale() - viewport.center().to_vec2();
    }

    pub fn frame(&mut self, area: Rect, viewport: Rect) {
        let fit = (viewport.size() / area.size()).min_elem() * FRAME_MARGIN;
        self.zoom = (fit / PIXEL_SCALE).clamp(*ZOOM_RANGE.start(), *ZOOM_RANGE.end());
        self.pos = area.center().to_vec2() * self.scale() - viewport.center().to_vec2();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{pos2, vec2};

    fn assert_close(a: Pos2, b: Pos2) {
        assert!((a - b).length() < 0.01, "{a:?} != {b:?}");
    }

    #[test]
    fn zooming_keeps_the_point_under_the_cursor() {
        let mut camera = Camera::default();
        camera.pan(vec2(-130.0, 75.0));
        let cursor = pos2(400.0, 300.0);
        let before = camera.to_map(cursor);
        camera.zoom_by(3.0, cursor);
        assert_close(camera.to_map(cursor), before);
        camera.zoom_by(1000.0, cursor);
        assert_close(camera.to_map(cursor), before);
    }

    #[test]
    fn framing_centers_the_area_inside_the_viewport() {
        let viewport = Rect::from_min_max(pos2(240.0, 40.0), pos2(1440.0, 880.0));
        let room = Rect::from_min_size(pos2(-960.0, -3208.0), vec2(320.0, 184.0));
        let mut camera = Camera::default();
        camera.frame(room, viewport);
        let framed = camera.rect_to_screen(room);
        assert_close(framed.center(), viewport.center());
        assert!(viewport.contains_rect(framed));

        let farewell = Rect::from_min_size(pos2(0.0, 0.0), vec2(147000.0, 12000.0));
        let small = Rect::from_min_size(pos2(260.0, 40.0), vec2(736.0, 700.0));
        camera.frame(farewell, small);
        assert!(small.contains_rect(camera.rect_to_screen(farewell)));
    }
}
