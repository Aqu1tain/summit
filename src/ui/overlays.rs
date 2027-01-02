//! Drawings over the map that help judge how it plays.

use eframe::egui::{
    self, Align2, Color32, FontId, Painter, Pos2, Rect, Response, RichText, Shape, Stroke, TextStyle, Vec2,
};

use crate::language::{say, t};
use crate::app::CelesteMapEditor;
use crate::map::chapters;
use crate::map::links;
use crate::map::document::{child, children, number};
use crate::map::items::{position, ItemId, Layer};
use crate::map::physics::{self, End, Hitbox, Way};
use crate::map::room::Room;
use crate::map::styles::{self, Side};
use crate::map::tentacles::{self, Hair};
use crate::map::light::{self, Glow};
use crate::map::file::MapFile;
use crate::map::weather::{self, Quad, Scene};
use crate::ui::blend::Blended;
use crate::ui::glowing::Glowing;
use crate::ui::theme::{counted, CANVAS, RAISED, TEXT};

/// Room taken by the button beside the summary of tests, with the margins.
const HIDE_BUTTON: f32 = 80.0;
const HITBOX: Color32 = Color32::from_rgb(255, 92, 92);
const LEFT: Color32 = Color32::from_rgb(110, 190, 255);
const STRAIGHT: Color32 = Color32::from_rgb(250, 220, 110);
const RIGHT: Color32 = Color32::from_rgb(140, 225, 150);
const DASH: Color32 = Color32::from_rgb(255, 130, 200);
/// Everywhere a dash can lead.
const REACH: Color32 = Color32::from_rgba_premultiplied(40, 20, 31, 40);
const LINK: Color32 = Color32::from_rgb(190, 150, 255);
const DEATH: Color32 = Color32::from_rgb(255, 70, 60);
const TRAIL: Color32 = Color32::from_rgb(120, 200, 255);
const PAUSE: Color32 = Color32::from_rgb(250, 200, 80);
const PLAYER: Color32 = Color32::from_rgb(226, 88, 76);
const OUTSIDE: Color32 = Color32::from_rgba_premultiplied(6, 6, 7, 190);

pub fn hitboxes(editor: &CelesteMapEditor, painter: &Painter, room: &Room) {
    for entity in children(child(&room.level, Layer::Entities.element())) {
        let name = entity["__name"].as_str().unwrap_or_default();
        let size = |key| number(entity, key).unwrap_or(8.0);
        let origin = room.bounds.min + position(entity);
        for hitbox in physics::hitboxes(name, size("width"), size("height")) {
            let stroke = Stroke::new(1.0, HITBOX);
            match hitbox {
                Hitbox::Circle { center, radius } => {
                    let center = editor.camera.to_screen(origin + center);
                    painter.circle_stroke(center, radius * editor.camera.scale(), stroke);
                }
                Hitbox::Box { min, size } => {
                    let rect = Rect::from_min_size(origin + min, size);
                    painter.rect_stroke(editor.camera.rect_to_screen(rect), 0.0, stroke);
                }
            }
        }
    }
}

/// Where the selected spawn, spring, bubble or bumper can lead, with the buttons held,
/// and everywhere a dash on the way would give access to.
pub fn flights(editor: &CelesteMapEditor, painter: &Painter) {
    let Some(room) = editor.map.as_ref().and_then(|m| m.rooms.get(editor.selection.room)) else {
        return;
    };
    let Some(flights) = editor.flights_of_selection().filter(|_| editor.gesture.is_none()) else { return };
    let to_screen = |p: Vec2| editor.camera.to_screen(room.bounds.min + p);
    for run in &flights.reach {
        let rect = Rect::from_min_max(to_screen(run.min.to_vec2()), to_screen(run.max.to_vec2()));
        painter.rect_filled(rect, 0.0, REACH);
    }
    for path in &flights.paths {
        let color = match path.way {
            Way::Left => LEFT,
            Way::Straight => STRAIGHT,
            Way::Right => RIGHT,
            Way::Dash => DASH,
        };
        let points: Vec<Pos2> = path.points.iter().map(|point| to_screen(*point)).collect();
        let Some(&last) = points.last() else { continue };
        painter.add(Shape::line(points, Stroke::new(1.5, color)));
        match path.end {
            End::Landed => {
                painter.circle_filled(last, 3.0, color);
            }
            End::Died => {
                let arm = Vec2::splat(4.0);
                let stroke = Stroke::new(2.0, DEATH);
                painter.line_segment([last - arm, last + arm], stroke);
                painter.line_segment([last - arm.rot90(), last + arm.rot90()], stroke);
            }
            End::LeftRoom | End::StillFlying => {}
        }
    }
}

/// Lines from switches to what they open: those of the current room, and everything
/// that shares a flag with the selected objects, in any room.
pub fn links(editor: &CelesteMapEditor, painter: &Painter) {
    let Some(map) = &editor.map else { return };
    let center = |room: usize, id: ItemId| {
        let objects = map.rooms.get(room)?.known_objects()?;
        let item = objects.items.iter().find(|item| item.id == id)?;
        map.rooms[room].shows(id, &editor.groups.hidden).then(|| item.rect.center())
    };
    let chosen = |room: usize, id: ItemId| {
        room == editor.selection.room && editor.selection.parts.iter().any(|part| part.item == id)
    };
    let here = editor.current_room;
    if let Some(room) = map.rooms.get(here) {
        for (from, to) in links::in_room(&room.level) {
            let strong = chosen(here, from) || chosen(here, to);
            if let Some((from, to)) = center(here, from).zip(center(here, to)) {
                arrow(editor, painter, from, to, strong);
            }
        }
    }
    for (id, item) in editor.selected_items() {
        let flags = links::flags(item);
        let Some(from) = center(editor.selection.room, id).filter(|_| !flags.is_empty()) else { continue };
        for (index, room) in map.rooms.iter().enumerate().filter(|(index, _)| *index != here) {
            let ends = links::using(&room.level, &flags).into_iter().filter_map(|id| center(index, id));
            ends.for_each(|to| arrow(editor, painter, from, to, true));
        }
    }
}

fn arrow(editor: &CelesteMapEditor, painter: &Painter, from: Pos2, to: Pos2, strong: bool) {
    let [from, to] = [from, to].map(|end| editor.camera.to_screen(end));
    if from.distance(to) < 12.0 || !Rect::from_two_pos(from, to).intersects(painter.clip_rect()) {
        return;
    }
    let (width, color) = if strong { (2.5, Color32::WHITE) } else { (1.5, LINK) };
    painter.line_segment([from, to], Stroke::new(width + 2.0, Color32::from_black_alpha(150)));
    painter.add(Shape::dashed_line(&[from, to], Stroke::new(width, color), 6.0, 4.0));
    let [left, right] = links::arrow_head(from.to_vec2(), to.to_vec2(), 9.0);
    painter.add(Shape::convex_polygon(vec![to, left.to_pos2(), right.to_pos2()], color, Stroke::none()));
}

/// Marks where a new game starts.
pub fn start(editor: &CelesteMapEditor, painter: &Painter) {
    let Some(map) = &editor.map else { return };
    let index = map.first_room();
    let Some(room) = map.rooms.get(index).filter(|_| editor.view.all_rooms || index == editor.current_room) else {
        return;
    };
    let Some(spawn) = chapters::starting_spawn(&room.level, editor.is_game_map()) else { return };
    let Some(spawn) = children(child(&room.level, Layer::Entities.element())).get(spawn) else { return };
    let above = editor.camera.to_screen(room.bounds.min + position(spawn) - Vec2::new(0.0, 20.0));
    let galley = painter.layout_no_wrap(t("Start").to_string(), FontId::proportional(12.0), CANVAS);
    let plate = galley.size() + Vec2::new(12.0, 6.0);
    let plate = Rect::from_min_size(above - Vec2::new(plate.x / 2.0, plate.y + 6.0), plate);
    let tip = [Vec2::new(-5.0, -7.0), Vec2::new(5.0, -7.0), Vec2::ZERO].map(|corner| above + corner);
    painter.add(Shape::convex_polygon(tip.to_vec(), TEXT, Stroke::none()));
    painter.rect_filled(plate, 4.0, TEXT);
    painter.galley(plate.center() - galley.size() / 2.0, galley);
}

/// Deaths, paths and hesitations of every recorded test.
pub fn tests(editor: &CelesteMapEditor, painter: &Painter, room: &Room) {
    for recording in &editor.playing.recordings {
        let reports = recording.report();
        let Some(report) = reports.get(&room.name) else { continue };
        let at = |p: &[f32; 2]| editor.camera.to_screen(room.bounds.min + Vec2::new(p[0], p[1]));
        for path in &report.paths {
            for pair in path.windows(2) {
                let stroke = Stroke::new(1.0, TRAIL.linear_multiply(0.45));
                painter.line_segment([at(&pair[0]), at(&pair[1])], stroke);
            }
        }
        for pause in &report.pauses {
            painter.circle_stroke(at(pause), 8.0, Stroke::new(1.5, PAUSE));
        }
        for death in &report.deaths {
            let radius = (12.0 * editor.camera.scale()).max(6.0);
            painter.circle_filled(at(death), radius, DEATH.linear_multiply(0.14));
            painter.circle_filled(at(death), 2.5, DEATH);
        }
    }
}

/// Where the player is right now in the test going on.
pub fn live_player(editor: &CelesteMapEditor, painter: &Painter) {
    let Some(sample) = editor.playing.test.as_ref().and_then(|test| test.player()) else { return };
    let Some(map) = &editor.map else { return };
    let Some(room) = map.rooms.iter().find(|room| room.name == sample.room) else { return };
    let feet = editor.camera.to_screen(room.bounds.min + Vec2::new(sample.x, sample.y));
    painter.circle_filled(feet, 5.0, PLAYER);
    painter.circle_stroke(feet, 9.0, Stroke::new(1.5, PLAYER));
}

/// The frame of the game's camera around the cursor.
pub fn player_frame(editor: &CelesteMapEditor) -> Option<(Rect, &Room)> {
    let map = editor.map.as_ref()?;
    let point = editor.pointer.or(editor.last_pointer);
    let room = point
        .and_then(|p| map.room_at(p))
        .and_then(|room| map.rooms.get(room))
        .or_else(|| editor.current_room())?;
    let point = point.filter(|p| room.contains(*p)).unwrap_or_else(|| room.bounds.center());
    Some((styles::view_around(point.to_vec2(), room.bounds), room))
}

pub fn decor(editor: &CelesteMapEditor, painter: &Painter, side: Side, time: f32) {
    let Some((frame, room)) = player_frame(editor) else { return };
    let Some((map, assets)) = editor.map.as_ref().zip(editor.assets.as_ref()) else { return };
    let area = editor.camera.rect_to_screen(frame).intersect(painter.clip_rect());
    let painter = painter.with_clip_rect(area);
    if side == Side::Background {
        painter.rect_filled(area, 0.0, Color32::BLACK);
    }
    let wind = weather::wind(&room.level);
    let player = editor.pointer.or(editor.last_pointer).unwrap_or_else(|| frame.center());
    let scene = Scene { view: frame, time, wind, player, atlas: &assets.atlas };
    let mut layer = Blended::default();
    if side == Side::Foreground {
        layer.quads(&shadows(editor, room, frame, &scene), &editor.camera);
        std::mem::take(&mut layer).paint(&painter, area);
        glow(editor, room, &painter, &scene);
    }
    for style in styles::drawn(map.document(), side) {
        if styles::shows_at_first(&style) && styles::shows_in(&style, &room.name) {
            let adds = style["blendmode"] == "additive";
            layer.images(&styles::images(&style, frame, time, &assets.atlas), adds, &editor.camera);
            layer.quads(&weather::quads(&style, &scene), &editor.camera);
        }
    }
    layer.paint(&painter, area);
}

fn look(editor: &CelesteMapEditor, map: &MapFile, key: &str) -> Option<f32> {
    chapters::look(&map.document().root, editor.chapter().as_deref(), key)
}

/// Light that spreads around what glows, or over the whole screen in maps that ask for it.
fn glow(editor: &CelesteMapEditor, room: &Room, painter: &Painter, scene: &Scene) {
    let Some(map) = &editor.map else { return };
    let strength = look(editor, map, "BloomStrength").unwrap_or(1.0);
    let everywhere = look(editor, map, "BloomBase").unwrap_or_default().clamp(0.0, 1.0);
    let Some(halo) = scene.atlas.sprite("util/bloomgradient").filter(|_| strength > 0.0) else { return };
    let near = |glow: &Glow| scene.view.expand(glow.radius).contains(glow.at);
    let points = light::glows(&room.level, room.bounds.min).into_iter().filter(near);
    let white = |strength: f32| Color32::WHITE.linear_multiply(strength);
    let mut mask: Vec<Quad> = points
        .map(|glow| {
            let around = Rect::from_center_size(glow.at, Vec2::splat(glow.radius * 2.0));
            Quad::from(halo.fitted(around).tinted(white(glow.strength)))
        })
        .collect();
    if everywhere > 0.0 {
        mask.push(scene.atlas.white().fitted(scene.view).tinted(white(everywhere)).into());
    }
    if !mask.is_empty() {
        Glowing::new(&mask, scene.view, strength).paint(painter, &editor.camera);
    }
}

/// Tentacles of the room the player would be in.
pub fn hair(editor: &CelesteMapEditor, room: &Room, time: f32) -> Hair {
    let Some((frame, _)) = player_frame(editor).filter(|(_, inside)| std::ptr::eq(*inside, room)) else {
        return Hair::default();
    };
    let Some(assets) = editor.assets.as_ref().filter(|_| editor.view.entities) else { return Hair::default() };
    let player = editor.pointer.or(editor.last_pointer).unwrap_or_else(|| frame.center());
    tentacles::in_room(&room.level, room.bounds.min, player, frame, time, &assets.atlas)
}

/// The dark of a room, with holes where something shines and around the cursor.
fn shadows(editor: &CelesteMapEditor, room: &Room, frame: Rect, scene: &Scene) -> Vec<Quad> {
    const CELL: f32 = 8.0;
    let Some(map) = &editor.map else { return Vec::new() };
    let darkness = light::darkness(&room.level, look(editor, map, "DarknessAlpha"));
    if darkness < 0.02 {
        return Vec::new();
    }
    let player = editor.pointer.or(editor.last_pointer).map(light::of_player);
    let mut lights = light::lights(&room.level, room.bounds.min);
    lights.extend(player);
    let lights = light::reaching(lights, frame);

    let color = |p: Pos2| {
        let alpha = light::darkness_at(p, darkness, &lights) * 255.0;
        Color32::from_rgba_premultiplied(0, 0, 0, alpha.round() as u8)
    };
    let white = scene.atlas.white();
    let (columns, rows) = ((frame.width() / CELL).ceil() as i32, (frame.height() / CELL).ceil() as i32);
    let cells = (0..rows).flat_map(|y| (0..columns).map(move |x| (x, y)));
    cells
        .map(|(x, y)| {
            let corner = frame.min + Vec2::new(x as f32, y as f32) * CELL;
            let image = white.fitted(Rect::from_min_size(corner, Vec2::splat(CELL)));
            Quad { image, colors: image.corners.map(color) }
        })
        .collect()
}

/// Dims everything the player would not see.
pub fn outside_frame(editor: &CelesteMapEditor, painter: &Painter) {
    let Some((frame, _)) = player_frame(editor) else { return };
    let all = painter.clip_rect();
    let frame = editor.camera.rect_to_screen(frame);
    let bands = [
        Rect::from_min_max(all.min, Pos2::new(all.max.x, frame.min.y)),
        Rect::from_min_max(Pos2::new(all.min.x, frame.max.y), all.max),
        Rect::from_min_max(Pos2::new(all.min.x, frame.min.y), Pos2::new(frame.min.x, frame.max.y)),
        Rect::from_min_max(Pos2::new(frame.max.x, frame.min.y), Pos2::new(all.max.x, frame.max.y)),
    ];
    for band in bands {
        if band.is_positive() {
            painter.rect_filled(band, 0.0, OUTSIDE);
        }
    }
    painter.rect_stroke(frame, 0.0, Stroke::new(1.0, TEXT));
}

/// Time, tries and deaths in the current room, across tests, with a way to hide them.
pub fn test_summary(editor: &mut CelesteMapEditor, response: &Response) {
    let Some(room) = editor.current_room() else { return };
    let reports: Vec<_> = editor
        .playing
        .recordings
        .iter()
        .filter_map(|recording| recording.report().remove(&room.name))
        .collect();
    let text = if reports.is_empty() {
        say("No test went through {}", &[&room.name])
    } else {
        let deaths: usize = reports.iter().map(|report| report.deaths.len()).sum();
        let seconds: f32 = reports.iter().map(|report| report.seconds).sum();
        let average = seconds / reports.len() as f32;
        let (tests, deaths) = (counted(reports.len(), "test"), counted(deaths, "death"));
        say("Room {0}: {1}, {2} s on average, {3}", &[&room.name, &tests, &average.round(), &deaths])
    };
    let ctx = &response.ctx;
    let font = TextStyle::Body.resolve(&ctx.style());
    let width = ctx.fonts().layout_no_wrap(text.clone(), font, TEXT).size().x + HIDE_BUTTON;
    let corner = response.rect.center_bottom() - Vec2::new(width / 2.0, 64.0);
    let area = egui::Area::new("test summary").order(egui::Order::Foreground).current_pos(corner);
    area.show(&response.ctx, |ui| {
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(text).color(TEXT));
                if ui.button(t("Hide")).clicked() {
                    editor.view.tests = false;
                }
            });
        });
    });
}

pub fn banner(painter: &Painter, text: &str) {
    let galley = painter.layout_no_wrap(text.to_string(), FontId::proportional(14.0), TEXT);
    let padding = Vec2::new(12.0, 8.0);
    let size = galley.size() + padding * 2.0;
    let rect = Align2::CENTER_TOP.align_size_within_rect(size, painter.clip_rect().shrink(16.0));
    painter.rect_filled(rect, 8.0, RAISED);
    painter.galley(rect.min + padding, galley);
}
