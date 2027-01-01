//! Stylegrounds: what is drawn behind and in front of the rooms.

use eframe::egui::{vec2, Color32, Rect, Vec2};
use serde_json::{json, Value};

use crate::data::celeste_atlas::{Atlas, Image};
use crate::map::document::{child, child_or_insert, children, children_mut, number, Document};
use crate::map::room::parse_color;

/// What the game shows at once.
pub const VIEW: Vec2 = Vec2::new(320.0, 180.0);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Side {
    Foreground,
    Background,
}

impl Side {
    fn element(self) -> &'static str {
        match self {
            Self::Foreground => "Foregrounds",
            Self::Background => "Backgrounds",
        }
    }
}

pub fn list(document: &Document, side: Side) -> &[Value] {
    let style = child(&document.root, "Style");
    children(style.and_then(|style| child(style, side.element())))
}

/// The styles the game draws: those of a group, with the settings they share.
pub fn drawn(document: &Document, side: Side) -> Vec<Value> {
    let ungrouped = |style: &Value| match style["__name"] == "apply" {
        true => children(Some(style)).iter().map(|child| inherited(style, child)).collect(),
        false => vec![style.clone()],
    };
    list(document, side).iter().flat_map(ungrouped).collect()
}

fn inherited(group: &Value, style: &Value) -> Value {
    let mut merged = group.as_object().cloned().unwrap_or_default();
    merged.remove("__children");
    merged.extend(style.as_object().cloned().unwrap_or_default());
    Value::Object(merged)
}

fn list_mut(document: &mut Document, side: Side) -> &mut Vec<Value> {
    let style = child_or_insert(document.root_mut(), "Style");
    children_mut(child_or_insert(style, side.element()))
}

pub fn get_mut(document: &mut Document, side: Side, index: usize) -> Option<&mut Value> {
    list_mut(document, side).get_mut(index)
}

pub fn add(document: &mut Document, side: Side, style: Value) -> usize {
    let styles = list_mut(document, side);
    styles.push(style);
    styles.len() - 1
}

pub fn remove(document: &mut Document, side: Side, index: usize) {
    let styles = list_mut(document, side);
    if index < styles.len() {
        styles.remove(index);
    }
}

pub fn reorder(document: &mut Document, side: Side, from: usize, to: usize) {
    let styles = list_mut(document, side);
    if from < styles.len() && to < styles.len() {
        let style = styles.remove(from);
        styles.insert(to, style);
    }
}

/// Takes over the whole decor of another map.
pub fn import(document: &mut Document, source: &Document) {
    for side in [Side::Foreground, Side::Background] {
        *list_mut(document, side) = list(source, side).to_vec();
    }
}

pub fn parallax(texture: &str) -> Value {
    json!({
        "__name": "parallax", "texture": texture, "x": 0, "y": 0, "scrollx": 1, "scrolly": 1,
        "speedx": 0, "speedy": 0, "alpha": 1, "color": "FFFFFF", "blendmode": "alphablend",
        "loopx": true, "loopy": true, "flipx": false, "flipy": false, "instantIn": false,
        "instantOut": false, "only": "*", "exclude": "", "flag": "", "notflag": "", "always": "",
        "tag": "",
    })
}

/// Name for a list: the file of an image, or the effect.
pub fn label(style: &Value) -> String {
    let texture = style["texture"].as_str().unwrap_or_default();
    match texture.rsplit('/').next().filter(|name| !name.is_empty()) {
        Some(name) => name.to_string(),
        None => style["__name"].as_str().unwrap_or_default().to_string(),
    }
}

/// Whether the style shows in the room, from its `only` and `exclude` lists.
pub fn shows_in(style: &Value, room: &str) -> bool {
    let listed = |key: &str| {
        let list = style[key].as_str().unwrap_or_default();
        list.split(',').any(|pattern| matches(pattern.trim(), room))
    };
    let only = style["only"].as_str().unwrap_or("*");
    (only.is_empty() || only == "*" || listed("only")) && !listed("exclude")
}

fn matches(pattern: &str, room: &str) -> bool {
    match pattern.split_once('*') {
        None => !pattern.is_empty() && pattern == room,
        Some((start, rest)) => {
            let Some(mut left) = room.strip_prefix(start) else { return false };
            let parts: Vec<&str> = rest.split('*').collect();
            for (i, part) in parts.iter().enumerate() {
                if i == parts.len() - 1 {
                    return left.ends_with(part);
                }
                let Some(at) = left.find(part) else { return false };
                left = &left[at + part.len()..];
            }
            true
        }
    }
}

/// Images of a parallax as seen through the game's camera, `view` being what it frames.
pub fn images(style: &Value, view: Rect, time: f32, atlas: &Atlas) -> Vec<Image> {
    let Some(sprite) = style["texture"].as_str().and_then(|texture| atlas.sprite(texture)) else {
        return Vec::new();
    };
    let value = |key: &str, default: f32| number(style, key).unwrap_or(default);
    let scroll = vec2(value("scrollx", 1.0), value("scrolly", 1.0));
    let moved = vec2(value("speedx", 0.0), value("speedy", 0.0)) * time;
    let start = vec2(value("x", 0.0), value("y", 0.0)) + moved - view.min.to_vec2() * scroll;
    let size = sprite.frame_size;
    let loops = [style["loopx"] != false, style["loopy"] != false];

    let positions = |start: f32, size: f32, length: f32, loops: bool| -> Vec<f32> {
        if !loops || size < 1.0 {
            return vec![start.floor()];
        }
        let first = start.rem_euclid(size) - size;
        let count = ((length - first) / size).ceil() as usize;
        (0..count).map(|i| (first + i as f32 * size).floor()).collect()
    };
    let flip = |key: &str| if style[key] == true { -1.0 } else { 1.0 };
    let scale = vec2(flip("flipx"), flip("flipy"));
    let color = style["color"].as_str().and_then(parse_color);
    let seen_from = view.center();
    let strength = value("alpha", 1.0)
        * fade(style["fadex"].as_str(), seen_from.x)
        * fade(style["fadey"].as_str(), seen_from.y);
    let tint = faded(color.unwrap_or(Color32::WHITE), strength, style["blendmode"] == "additive");

    let rows = positions(start.y, size.y, view.height(), loops[1]);
    let columns = positions(start.x, size.x, view.width(), loops[0]);
    rows.iter()
        .flat_map(|&y| columns.iter().map(move |&x| vec2(x, y)))
        .map(|corner| sprite.centered_image(view.min + corner + size * 0.5, scale, 0.0).tinted(tint))
        .collect()
}

/// The game mixes colors as they are stored, the editor as light: fading the
/// stored values brings both close. Additive images are faded twice by the game.
fn faded(color: Color32, strength: f32, additive: bool) -> Color32 {
    let strength = strength.clamp(0.0, 1.0);
    let scale = |channel: u8, by: f32| (f32::from(channel) * by).round() as u8;
    let light = if additive { strength * strength } else { strength };
    let alpha = if additive { 0 } else { scale(255, strength) };
    let [r, g, b] = [color.r(), color.g(), color.b()].map(|channel| scale(channel, light));
    Color32::from_rgba_premultiplied(r, g, b, alpha)
}

/// Strength at a position, from ranges such as `n200-n100,0-1:300-400,1-0`.
fn fade(ranges: Option<&str>, at: f32) -> f32 {
    let bounds = |text: &str| -> Option<(f32, f32)> {
        let (from, to) = text.split_once('-')?;
        let value = |text: &str| text.trim().replace('n', "-").parse().ok();
        Some((value(from)?, value(to)?))
    };
    let strength = |range: &str| {
        let (positions, strengths) = range.split_once(',')?;
        let ((start, end), (from, to)) = (bounds(positions)?, bounds(strengths)?);
        let progress = ((at - start) / (end - start).max(1.0)).clamp(0.0, 1.0);
        Some(from + (to - from) * progress)
    };
    ranges.unwrap_or_default().split(':').filter_map(strength).product()
}

/// Where the camera would be to show a point, kept inside the room.
pub fn view_around(point: Vec2, room: Rect) -> Rect {
    let keep = |center: f32, min: f32, max: f32, size: f32| {
        (center - size * 0.5).min(max - size).max(min)
    };
    let min = vec2(
        keep(point.x, room.min.x, room.max.x, VIEW.x),
        keep(point.y, room.min.y, room.max.y, VIEW.y),
    );
    Rect::from_min_size(min.to_pos2(), VIEW)
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;

    #[test]
    fn room_filters_follow_the_game() {
        let style = json!({ "only": "a-*,b-02", "exclude": "a-03" });
        assert!(shows_in(&style, "a-01"));
        assert!(shows_in(&style, "b-02"));
        assert!(!shows_in(&style, "a-03"));
        assert!(!shows_in(&style, "b-01"));
        assert!(shows_in(&json!({}), "anything"));
        assert!(shows_in(&json!({ "only": "*z*" }), "a-01z-x"));
    }

    #[test]
    fn styles_can_be_reordered_and_imported() {
        let mut document = Document::empty("a");
        add(&mut document, Side::Background, parallax("bgs/one"));
        add(&mut document, Side::Background, json!({ "__name": "snowBg" }));
        reorder(&mut document, Side::Background, 1, 0);
        let names: Vec<String> = list(&document, Side::Background).iter().map(label).collect();
        assert_eq!(names, ["snowBg", "one"]);

        let mut other = Document::empty("b");
        import(&mut other, &document);
        assert_eq!(list(&other, Side::Background).len(), 2);
    }

    #[test]
    fn grouped_styles_share_the_settings_of_their_group() {
        let mut document = Document::empty("a");
        let images = json!([{ "__name": "parallax", "x": 5 }, { "__name": "parallax", "only": "b" }]);
        let group = json!({ "__name": "apply", "only": "a", "loopx": false, "__children": images });
        add(&mut document, Side::Background, json!({ "__name": "snowBg" }));
        add(&mut document, Side::Background, group);
        assert_eq!(
            drawn(&document, Side::Background),
            [
                json!({ "__name": "snowBg" }),
                json!({ "__name": "parallax", "only": "a", "loopx": false, "x": 5 }),
                json!({ "__name": "parallax", "only": "b", "loopx": false }),
            ]
        );
    }

    #[test]
    fn additive_images_only_add_a_little_light() {
        let white = Color32::WHITE;
        assert_eq!(faded(white, 0.5, false), Color32::from_rgba_premultiplied(128, 128, 128, 128));
        assert_eq!(faded(white, 0.25, true), Color32::from_rgba_premultiplied(16, 16, 16, 0));
    }

    #[test]
    fn images_fade_with_the_position() {
        let ranges = Some("n200-n100,0-1:300-400,1-0");
        assert_eq!(fade(None, 0.0), 1.0);
        assert_eq!(fade(ranges, -300.0), 0.0);
        assert_eq!(fade(ranges, -150.0), 0.5);
        assert_eq!(fade(ranges, 0.0), 1.0);
        assert_eq!(fade(ranges, 375.0), 0.25);
    }

    #[test]
    fn the_camera_stays_in_the_room() {
        let room = Rect::from_min_size(pos2(100.0, 0.0), vec2(640.0, 184.0));
        assert_eq!(view_around(vec2(110.0, 20.0), room).min, pos2(100.0, 0.0));
        assert_eq!(view_around(vec2(700.0, 180.0), room).max, pos2(740.0, 184.0));
    }
}
