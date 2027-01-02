use std::cell::OnceCell;
use std::collections::BTreeSet;
use std::num::NonZeroU8;
use std::ops::Range;
use std::sync::Arc;
use std::time::Instant;

use eframe::egui::{pos2, vec2, Color32, Pos2, Rect, Vec2};
use serde_json::Value;

use crate::app::groups;
use crate::data::assets::CelesteAssets;
use crate::data::animations::Loops;
use crate::data::celeste_atlas::{without_number, Animated, Atlas, Image, Sprite};
use crate::data::tile_xml::{autotile, standing_sprites, variant, Tileset, Tilesets, EMPTY_TILE};
use crate::map::document::{child, children, number};
use crate::map::items::{item, position, ItemId, Layer, Part, TileLayer};
use crate::plugins::{Drawn, Kind, PluginRoom, Plugins, Shape};

pub const TILE_PX: f32 = 8.0;
const CIRCLE_SEGMENTS: usize = 24;
const DECAL_DELAY: f32 = 1.0 / 12.0;

/// More changed objects than that are not worth telling apart from the others.
const MOST_REDRAWN: usize = 64;
const REVIEWED_AT_ONCE: usize = 8;

const SCREEN: &str = "playbackBillboard";
const SCREEN_COLOR: Color32 = Color32::from_rgb(29, 24, 56);
/// Looks like the tenth of white the game puts on that color.
const NOISE_COLOR: Color32 = Color32::from_rgba_premultiplied(44, 44, 50, 26);
const NOISE_FRAMES: usize = 16;

pub struct Room {
    pub name: String,
    pub bounds: Rect,
    pub fg: TileGrid,
    pub bg: TileGrid,
    pub fg_decals: Vec<Image>,
    pub bg_decals: Vec<Image>,
    pub level: Arc<Value>,
    objects: OnceCell<Objects>,
}

/// What plugins know about a room, worked out the first time it is needed.
#[derive(Default)]
pub struct Objects {
    /// From back to front.
    pub sprites: Vec<PlacedSprite>,
    pub labels: Vec<Label>,
    pub triggers: Vec<Trigger>,
    pub items: Vec<Item>,
    /// How decals move, in the order of the map, for both layers.
    pub moving_fg_decals: Vec<Option<Animated>>,
    pub moving_bg_decals: Vec<Option<Animated>>,
    /// Made again when needed, as plugins take a lot of room in memory for it.
    plugin_room: OnceCell<PluginRoom>,
    review: Option<Review>,
}

/// Objects can look at each other, such as spinners that connect. After a change only
/// those that changed are drawn again at once, and then all of them little by little.
#[derive(Default)]
struct Review {
    next: usize,
    sprites: Vec<PlacedSprite>,
    labels: Vec<Label>,
}

pub struct PlacedSprite {
    pub depth: f32,
    pub image: Image,
    pub animated: Option<Animated>,
    /// Entity it belongs to.
    pub entity: usize,
}

pub struct Label {
    entity: usize,
    pub position: Pos2,
    pub text: String,
    pub color: Color32,
}

pub struct Trigger {
    pub rect: Rect,
    pub text: String,
    pub color: Color32,
}

/// Where an object can be grabbed.
pub struct Item {
    pub id: ItemId,
    pub rect: Rect,
    pub nodes: Vec<Rect>,
}

impl Item {
    pub fn parts(&self) -> impl Iterator<Item = (Part, Rect)> + '_ {
        let nodes = self.nodes.iter().enumerate();
        std::iter::once((Part { item: self.id, node: None }, self.rect))
            .chain(nodes.map(|(i, rect)| (Part { item: self.id, node: Some(i) }, *rect)))
    }
}

impl Room {
    pub fn parse(level: Arc<Value>, assets: Option<&CelesteAssets>) -> Self {
        let size = vec2(
            number(&level, "width").unwrap_or(320.0),
            number(&level, "height").unwrap_or(184.0),
        );
        let bounds = Rect::from_min_size(position(&level).to_pos2(), size);

        Self {
            name: room_name(&level).to_string(),
            fg: TileGrid::parse(&level, TileLayer::Foreground, bounds, assets),
            bg: TileGrid::parse(&level, TileLayer::Background, bounds, assets),
            fg_decals: place_decals(&level, Layer::FgDecals, bounds.min, assets),
            bg_decals: place_decals(&level, Layer::BgDecals, bounds.min, assets),
            bounds,
            level,
            objects: OnceCell::new(),
        }
    }

    /// The room after a change, keeping what was already drawn and is still right.
    pub fn changed(mut self, level: Arc<Value>, assets: Option<&CelesteAssets>) -> Self {
        let same_place =
            ["x", "y", "width", "height"].into_iter().all(|key| self.level[key] == level[key]);
        if !same_place {
            return Self::parse(level, assets);
        }
        let before = std::mem::replace(&mut self.level, level);
        let level = &self.level;
        let same = |layer: &str| child(&before, layer) == child(level, layer);
        if !same("solids") {
            self.fg = TileGrid::parse(level, TileLayer::Foreground, self.bounds, assets);
        }
        if !same("bg") {
            self.bg = TileGrid::parse(level, TileLayer::Background, self.bounds, assets);
        }
        self.name = room_name(level).to_string();
        self.fg_decals = place_decals(level, Layer::FgDecals, self.bounds.min, assets);
        self.bg_decals = place_decals(level, Layer::BgDecals, self.bounds.min, assets);
        let drawn = self.objects.take();
        if let Some(objects) = drawn.and_then(|drawn| drawn.follow(&before, &self, assets?)) {
            self.objects = OnceCell::from(objects);
        }
        self
    }

    /// Looks at the objects again once their surroundings have changed.
    pub fn look_again(self, assets: Option<&CelesteAssets>) -> Self {
        let level = self.level.clone();
        self.changed(level, assets)
    }

    pub fn is_in_review(&self) -> bool {
        self.objects.get().is_some_and(|objects| objects.review.is_some())
    }

    /// Goes on with the review until a given time.
    pub fn review(&mut self, assets: &CelesteAssets, until: Instant) {
        let (Some(objects), Some(plugins)) = (self.objects.get_mut(), &assets.plugins) else { return };
        let Some((review, plugin_room)) = objects.review.as_mut().zip(objects.plugin_room.get()) else {
            return;
        };
        let origin = self.bounds.min.to_vec2();
        let drawing = Drawing { level: &self.level, origin, assets, plugins, plugin_room };
        let count = drawing.entities().len();
        while review.next < count {
            if Instant::now() > until {
                return;
            }
            let last = (review.next + REVIEWED_AT_ONCE).min(count);
            drawing.draw(review.next..last, &mut review.sprites, &mut review.labels);
            review.next = last;
        }
        let Review { mut sprites, labels, .. } = std::mem::take(review);
        sort_by_depth(&mut sprites);
        (objects.sprites, objects.labels, objects.review) = (sprites, labels, None);
        objects.plugin_room.take();
    }

    /// Follows a change of tiles only, without asking plugins again.
    pub fn with_new_tiles(mut self, level: Arc<Value>, assets: Option<&CelesteAssets>) -> Self {
        self.fg = TileGrid::parse(&level, TileLayer::Foreground, self.bounds, assets);
        self.bg = TileGrid::parse(&level, TileLayer::Background, self.bounds, assets);
        self.level = level;
        self
    }

    pub fn contains(&self, p: Pos2) -> bool {
        let Rect { min, max } = self.bounds;
        p.x >= min.x && p.x < max.x && p.y >= min.y && p.y < max.y
    }

    pub fn tiles(&self, layer: TileLayer) -> &TileGrid {
        match layer {
            TileLayer::Foreground => &self.fg,
            TileLayer::Background => &self.bg,
        }
    }

    pub fn known_objects(&self) -> Option<&Objects> {
        self.objects.get()
    }

    pub fn objects(&self, assets: Option<&CelesteAssets>) -> &Objects {
        self.objects.get_or_init(|| Objects::describe(self, assets))
    }

    /// The room as plugins know it.
    pub fn for_plugins(&self, assets: &CelesteAssets) -> Option<&PluginRoom> {
        let known = &self.objects(Some(assets)).plugin_room;
        if known.get().is_none() {
            let _ = known.set(assets.plugins.as_ref()?.room(&self.level)?);
        }
        known.get()
    }

    /// Whether an object is in none of the hidden groups.
    pub fn shows(&self, id: ItemId, hidden: &BTreeSet<i64>) -> bool {
        hidden.is_empty() || item(&self.level, id).is_none_or(|item| !hidden.contains(&groups::of(item)))
    }

    /// Topmost part under the point, smaller ones first so that nothing stays out of reach.
    pub fn part_at(
        &self,
        p: Pos2,
        layers: &[Layer],
        hidden: &BTreeSet<i64>,
        assets: Option<&CelesteAssets>,
    ) -> Option<Part> {
        self.objects(assets)
            .items
            .iter()
            .filter(|item| layers.contains(&item.id.layer) && self.shows(item.id, hidden))
            .flat_map(Item::parts)
            .filter(|(_, rect)| rect.contains(p))
            .min_by(|(_, a), (_, b)| a.area().total_cmp(&b.area()))
            .map(|(part, _)| part)
    }

    pub fn parts_in(
        &self,
        area: Rect,
        layers: &[Layer],
        hidden: &BTreeSet<i64>,
        assets: Option<&CelesteAssets>,
    ) -> Vec<Part> {
        self.objects(assets)
            .items
            .iter()
            .filter(|item| layers.contains(&item.id.layer) && self.shows(item.id, hidden))
            .flat_map(Item::parts)
            .filter(|(_, rect)| rect.intersects(area))
            .map(|(part, _)| part)
            .collect()
    }

    pub fn part_rect(&self, part: Part, assets: Option<&CelesteAssets>) -> Option<Rect> {
        let item = self.objects(assets).items.iter().find(|item| item.id == part.item)?;
        match part.node {
            Some(node) => item.nodes.get(node).copied(),
            None => Some(item.rect),
        }
    }
}

impl Objects {
    fn describe(room: &Room, assets: Option<&CelesteAssets>) -> Self {
        let mut objects = Self::default();
        let plugins = assets.and_then(|a| a.plugins.as_ref());
        match assets.zip(plugins) {
            Some((assets, plugins)) => objects.ask_plugins(room, assets, plugins),
            None => objects.guess_items(room),
        }
        objects.add_decals(room, assets);
        objects
    }

    fn add_decals(&mut self, room: &Room, assets: Option<&CelesteAssets>) {
        self.list_decals(room, Layer::FgDecals, &room.fg_decals);
        self.list_decals(room, Layer::BgDecals, &room.bg_decals);
        if let Some(assets) = assets {
            self.moving_fg_decals = moving_decals(room, Layer::FgDecals, &assets.atlas);
            self.moving_bg_decals = moving_decals(room, Layer::BgDecals, &assets.atlas);
        }
    }

    /// Objects after a change of the room, those that are the same being left as they were
    /// until the review. Nothing when too many changed.
    fn follow(self, before: &Value, room: &Room, assets: &CelesteAssets) -> Option<Self> {
        let plugins = assets.plugins.as_ref()?;
        let entities = |level| children(child(level, Layer::Entities.element()));
        let (before, now) = (entities(before), entities(&room.level));
        let places = new_places(before, now);
        let mut is_new = vec![true; now.len()];
        places.iter().flatten().for_each(|&place| is_new[place] = false);
        let new: Vec<usize> = (0..now.len()).filter(|&index| is_new[index]).collect();
        if new.len() > MOST_REDRAWN {
            return None;
        }

        let plugin_room = plugins.room(&room.level)?;
        let mut objects = Self { review: Some(Review::default()), ..Self::default() };
        let place = |entity: usize| places.get(entity).copied().flatten();
        objects.sprites = self.sprites;
        objects.sprites.retain_mut(|sprite| {
            place(sprite.entity).map(|place| sprite.entity = place).is_some()
        });
        objects.labels = self.labels;
        objects.labels.retain_mut(|label| place(label.entity).map(|place| label.entity = place).is_some());

        let origin = room.bounds.min.to_vec2();
        let drawing = Drawing { level: &room.level, origin, assets, plugins, plugin_room: &plugin_room };
        for index in new {
            drawing.draw(index..index + 1, &mut objects.sprites, &mut objects.labels);
        }
        sort_by_depth(&mut objects.sprites);
        objects.place_items(room, plugins, &plugin_room);
        objects.add_decals(room, Some(assets));
        objects.plugin_room = plugin_room.into();
        Some(objects)
    }

    fn ask_plugins(&mut self, room: &Room, assets: &CelesteAssets, plugins: &Plugins) {
        let Some(plugin_room) = plugins.room(&room.level) else { return };
        let origin = room.bounds.min.to_vec2();
        let drawing = Drawing { level: &room.level, origin, assets, plugins, plugin_room: &plugin_room };
        drawing.draw(0..drawing.entities().len(), &mut self.sprites, &mut self.labels);
        sort_by_depth(&mut self.sprites);
        self.place_items(room, plugins, &plugin_room);
    }

    fn place_items(&mut self, room: &Room, plugins: &Plugins, plugin_room: &PluginRoom) {
        let origin = room.bounds.min.to_vec2();
        for layer in [Layer::Entities, Layer::Triggers] {
            let Some(kind) = layer.kind() else { continue };
            for (index, rects) in plugins.selections(plugin_room, kind).into_iter().enumerate() {
                let mut rects = rects.into_iter().map(|[x, y, width, height]| {
                    Rect::from_min_size(pos2(x, y) + origin, vec2(width, height))
                });
                let Some(rect) = rects.next() else { continue };
                let id = ItemId { layer, index };
                self.items.push(Item { id, rect, nodes: rects.collect() });
            }
        }

        let trigger_rects = self.items.iter().filter(|item| item.id.layer == Layer::Triggers);
        self.triggers = trigger_rects
            .zip(plugins.triggers(plugin_room))
            .map(|(item, (text, color))| Trigger { rect: item.rect, text, color: opaque(color) })
            .collect();
    }

    /// Without plugins, objects are only known by their position.
    fn guess_items(&mut self, room: &Room) {
        let rect_of = |element: &Value| {
            let size = vec2(
                number(element, "width").unwrap_or(TILE_PX),
                number(element, "height").unwrap_or(TILE_PX),
            );
            Rect::from_min_size(room.bounds.min + position(element), size)
        };
        for layer in [Layer::Entities, Layer::Triggers] {
            let elements = children(child(&room.level, layer.element()));
            for (index, element) in elements.iter().enumerate() {
                let nodes = children(Some(element)).iter().map(rect_of).collect();
                let rect = rect_of(element);
                self.items.push(Item { id: ItemId { layer, index }, rect, nodes });
                if layer == Layer::Triggers {
                    let text = element["__name"].as_str().unwrap_or_default().to_string();
                    self.triggers.push(Trigger { rect, text, color: Color32::GRAY });
                }
            }
        }
    }

    fn list_decals(&mut self, room: &Room, layer: Layer, images: &[Image]) {
        let elements = children(child(&room.level, layer.element()));
        for (index, element) in elements.iter().enumerate() {
            let rect = images.get(index).map(Image::bounds).unwrap_or_else(|| {
                let center = room.bounds.min + position(element);
                Rect::from_center_size(center, Vec2::splat(TILE_PX))
            });
            self.items.push(Item { id: ItemId { layer, index }, rect, nodes: Vec::new() });
        }
    }
}

/// Where entities that stay the same are after a change, `None` for the others.
fn new_places(before: &[Value], now: &[Value]) -> Vec<Option<usize>> {
    if before.len() == now.len() {
        return before.iter().zip(now).enumerate().map(|(i, (a, b))| (a == b).then_some(i)).collect();
    }
    let shared = before.len().min(now.len());
    let start = before.iter().zip(now).take_while(|(a, b)| a == b).count();
    let pairs = before.iter().rev().zip(now.iter().rev());
    let end = pairs.take(shared - start).take_while(|(a, b)| a == b).count();
    let places = (0..before.len()).map(|index| match index {
        index if index < start => Some(index),
        index if index >= before.len() - end => Some(index + now.len() - before.len()),
        _ => None,
    });
    places.collect()
}

fn sort_by_depth(sprites: &mut [PlacedSprite]) {
    sprites.sort_by(|a, b| b.depth.total_cmp(&a.depth));
}

/// What it takes to have plugins draw the entities of a room.
struct Drawing<'a> {
    level: &'a Value,
    origin: Vec2,
    assets: &'a CelesteAssets,
    plugins: &'a Plugins,
    plugin_room: &'a PluginRoom,
}

impl Drawing<'_> {
    fn entities(&self) -> &[Value] {
        children(child(self.level, Layer::Entities.element()))
    }

    fn draw(&self, range: Range<usize>, sprites: &mut Vec<PlacedSprite>, labels: &mut Vec<Label>) {
        let painter = Painter { assets: self.assets, origin: self.origin };
        let mut images = Vec::new();
        let entities = self.entities();
        let is_screen = |entity: usize| entities.get(entity).is_some_and(|e| e["__name"] == SCREEN);
        for drawn in self.plugins.draw(self.plugin_room, range) {
            let entity = drawn.item;
            let fills_screen = is_screen(entity) && matches!(drawn.shape, Shape::Sprite { id: 0, .. });
            let mut animated = painter.animation(&drawn, &self.assets.loops);
            painter.paint(drawn, &mut images, labels);
            for (depth, image) in images.drain(..) {
                let animated = animated.take();
                let image = if fills_screen { image.tinted(SCREEN_COLOR) } else { image };
                sprites.push(PlacedSprite { depth, image, animated, entity });
                if fills_screen {
                    let noise = screen_noise(image.bounds(), &self.assets.atlas).into_iter();
                    sprites.extend(noise.map(|noise| PlacedSprite {
                        depth,
                        image: noise.frames[0],
                        animated: Some(noise),
                        entity,
                    }));
                }
            }
        }
    }
}

/// Turns what a plugin drew into images placed on the map.
pub struct Painter<'a> {
    pub assets: &'a CelesteAssets,
    pub origin: Vec2,
}

impl Painter<'_> {
    /// How a sprite moves, when it is whole and the game makes a loop of it.
    pub fn animation(&self, drawn: &Drawn, loops: &Loops) -> Option<Animated> {
        let Shape::Sprite { id, region, position, rotation, scale, origin } = &drawn.shape else {
            return None;
        };
        let atlas = &self.assets.atlas;
        let first = atlas.sprite_by_id(*id);
        if *id == 0 || [region[2], region[3]] != [first.size.x, first.size.y] {
            return None;
        }
        let name = atlas.animation_name(*id);
        let moving = loops.get(&name)?;
        let sprites = atlas.frames(&name);
        let order = moving.frames.clone().unwrap_or_else(|| (0..sprites.len()).collect());
        let [r, g, b, a] = drawn.color;
        let anchor = pos2(position[0], position[1]) + self.origin;
        let origin = vec2(origin[0], origin[1]) + first.trim;
        let frames: Vec<Image> = order
            .iter()
            .filter_map(|&i| sprites.get(i))
            .map(|sprite| {
                let origin = origin - sprite.trim;
                let scale = vec2(scale[0], scale[1]);
                let image = sprite.transformed(sprite.whole(), anchor, origin, scale, *rotation);
                image.tinted(srgb([r, g, b, a], Color32::WHITE))
            })
            .collect();
        (frames.len() > 1).then_some(Animated { frames, delay: moving.delay, start: 0 })
    }

    pub fn paint(&self, drawn: Drawn, sprites: &mut Vec<(f32, Image)>, labels: &mut Vec<Label>) {
        let [r, g, b, a] = drawn.color;
        let tint = Color32::from(eframe::egui::Rgba::from_rgba_unmultiplied(r, g, b, a));
        let tint = if [r, g, b, a] == [1.0; 4] { Color32::WHITE } else { srgb([r, g, b, a], tint) };
        let depth = drawn.depth;
        let point = |[x, y]: [f32; 2]| pos2(x, y) + self.origin;

        match drawn.shape {
            Shape::Sprite { id, region, position, rotation, scale, origin } => {
                let [x, y, width, height] = region;
                let region = Rect::from_min_size(pos2(x, y), vec2(width, height));
                let image = self.assets.atlas.sprite_by_id(id).transformed(
                    region,
                    point(position),
                    vec2(origin[0], origin[1]),
                    vec2(scale[0], scale[1]),
                    rotation,
                );
                sprites.push((depth, image.tinted(tint)));
            }
            Shape::Line { from, to, width } => {
                sprites.push((depth, self.line(point(from), point(to), width).tinted(tint)));
            }
            Shape::Circle { center, radius, .. } => {
                let at = |i: usize| {
                    let angle = i as f32 / CIRCLE_SEGMENTS as f32 * std::f32::consts::TAU;
                    point(center) + Vec2::angled(angle) * radius
                };
                let segments = (0..CIRCLE_SEGMENTS).map(|i| self.line(at(i), at(i + 1), 1.0));
                sprites.extend(segments.map(|line| (depth, line.tinted(tint))));
            }
            Shape::Text { position, text } => {
                labels.push(Label { entity: drawn.item, position: point(position), text, color: tint });
            }
            Shape::Tiles { position, tiles, background } => {
                let images = self.tiles(point(position), &tiles, background);
                sprites.extend(images.map(|image| (depth, image.tinted(tint))));
            }
        }
    }

    fn line(&self, from: Pos2, to: Pos2, width: f32) -> Image {
        let along = to - from;
        let region = Rect::from_min_size(Pos2::ZERO, Vec2::splat(1.0));
        let scale = vec2(along.length(), width);
        self.assets.atlas.white().transformed(region, from, vec2(0.0, 0.5), scale, along.angle())
    }

    fn tiles(
        &self,
        position: Pos2,
        tiles: &[Vec<char>],
        background: bool,
    ) -> impl Iterator<Item = Image> {
        const BORDER: usize = 2;
        let tilesets = match background {
            true => &self.assets.bg_tilesets,
            false => &self.assets.fg_tilesets,
        };
        let coords = autotile(tiles, tilesets);
        let mut images = Vec::new();
        for y in BORDER..tiles.len().saturating_sub(BORDER) {
            for x in BORDER..tiles[y].len().saturating_sub(BORDER) {
                let cell = vec2((x - BORDER) as f32, (y - BORDER) as f32) * TILE_PX;
                let rect = Rect::from_min_size(position + cell, Vec2::splat(TILE_PX));
                let image = tile_image(tiles[y][x], coords[y][x], rect, tilesets, &self.assets.atlas);
                images.extend(image);
            }
        }
        images.into_iter()
    }
}

/// Plugins give colors the way the game does, without gamma.
fn srgb([r, g, b, a]: [f32; 4], fallback: Color32) -> Color32 {
    if !(r.is_finite() && g.is_finite() && b.is_finite() && a.is_finite()) {
        return fallback;
    }
    let channel = |c: f32| (c.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgba_unmultiplied(channel(r), channel(g), channel(b), channel(a))
}

fn opaque([r, g, b]: [f32; 3]) -> Color32 {
    srgb([r, g, b, 1.0], Color32::GRAY)
}

type Look = Option<[NonZeroU8; 2]>;

pub struct TileGrid {
    origin: Pos2,
    tiles: Vec<Vec<char>>,
    /// Column and row of each tile in its tileset. Images are made of it when drawing, as
    /// large maps have more than a million tiles.
    looks: Vec<Vec<Look>>,
    tilesets: Vec<(char, Sprite)>,
    /// What stands on tiles, such as grass.
    pub standing: Vec<Animated>,
}

impl TileGrid {
    fn parse(
        level: &Value,
        layer: TileLayer,
        bounds: Rect,
        assets: Option<&CelesteAssets>,
    ) -> Self {
        let (name, tilesets) = match layer {
            TileLayer::Foreground => ("solids", assets.map(|a| &a.fg_tilesets)),
            TileLayer::Background => ("bg", assets.map(|a| &a.bg_tilesets)),
        };
        let element = child(level, name);
        let offset = element.map_or(Vec2::ZERO, |l| {
            vec2(number(l, "offsetX").unwrap_or(0.0), number(l, "offsetY").unwrap_or(0.0))
        });
        let text = element.and_then(|l| l["innerText"].as_str()).unwrap_or_default();
        let columns = (bounds.width() / TILE_PX).ceil() as usize;
        let rows = (bounds.height() / TILE_PX).ceil() as usize;

        let mut grid = Self {
            origin: bounds.min + offset,
            tiles: pad_tiles(text, columns, rows),
            looks: Vec::new(),
            tilesets: Vec::new(),
            standing: Vec::new(),
        };
        if let Some((tilesets, assets)) = tilesets.zip(assets) {
            let coords = autotile(&grid.tiles, tilesets);
            grid.looks = coords.into_iter().map(|row| row.into_iter().map(look).collect()).collect();
            let sprite = |(tile, tileset): (&char, &Tileset)| Some((*tile, assets.atlas.sprite(&tileset.sprite_path)?));
            let used: BTreeSet<char> = grid.tiles.iter().flatten().copied().collect();
            grid.tilesets = tilesets.iter().filter(|(tile, _)| used.contains(tile)).filter_map(sprite).collect();
            grid.standing = grid.stand(tilesets, assets);
        }
        grid
    }

    pub fn get(&self, (x, y): (usize, usize)) -> char {
        self.tiles[y][x]
    }

    pub fn count(&self, tile: char) -> usize {
        self.tiles.iter().flatten().filter(|other| **other == tile).count()
    }

    pub fn size(&self) -> (usize, usize) {
        (self.tiles.first().map_or(0, Vec::len), self.tiles.len())
    }

    pub fn cell_at(&self, p: Pos2) -> Option<(usize, usize)> {
        let (x, y) = self.unbounded_cell_at(p);
        let (x, y) = (usize::try_from(x).ok()?, usize::try_from(y).ok()?);
        let (columns, rows) = self.size();
        (x < columns && y < rows).then_some((x, y))
    }

    /// The cell the point would be in if the grid went on forever.
    pub fn unbounded_cell_at(&self, p: Pos2) -> (i32, i32) {
        let cell = (p - self.origin) / TILE_PX;
        (cell.x.floor() as i32, cell.y.floor() as i32)
    }

    pub fn cell_rect(&self, (x, y): (usize, usize)) -> Rect {
        let min = self.origin + vec2(x as f32, y as f32) * TILE_PX;
        Rect::from_min_size(min, Vec2::splat(TILE_PX))
    }

    /// Filled cells touching `area`, with the image to draw when there is one.
    pub fn filled_cells(&self, area: Rect) -> impl Iterator<Item = (Rect, Option<Image>)> + '_ {
        let columns = cell_range(area.min.x - self.origin.x, area.max.x - self.origin.x);
        let rows = cell_range(area.min.y - self.origin.y, area.max.y - self.origin.y);
        rows.take_while(|&y| y < self.tiles.len()).flat_map(move |y| {
            let columns = columns.start..columns.end.min(self.tiles[y].len());
            columns
                .filter(move |&x| self.tiles[y][x] != EMPTY_TILE)
                .map(move |x| (self.cell_rect((x, y)), self.image((x, y))))
        })
    }

    fn stand(&self, tilesets: &Tilesets, assets: &CelesteAssets) -> Vec<Animated> {
        let stand = |((x, y), name): ((usize, usize), &str)| {
            let standing = assets.tile_sprites.get(name)?;
            let at = self.cell_rect((x, y)).center() + standing.offset;
            let image = |sprite: &Sprite| {
                let origin = standing.origin - sprite.trim;
                sprite.transformed(sprite.whole(), at, origin, Vec2::splat(1.0), 0.0)
            };
            let frames: Vec<Image> = assets.atlas.frames(&standing.path).iter().map(image).collect();
            let start = variant(x, y);
            (!frames.is_empty()).then_some(Animated { frames, delay: standing.delay, start })
        };
        standing_sprites(&self.tiles, tilesets).into_iter().filter_map(stand).collect()
    }

    fn image(&self, (x, y): (usize, usize)) -> Option<Image> {
        let [column, row] = (*self.looks.get(y)?.get(x)?)?;
        let tile = self.tiles[y][x];
        let (_, sprite) = self.tilesets.iter().find(|(of, _)| *of == tile)?;
        let coord = (u32::from(column.get()) - 1, u32::from(row.get()) - 1);
        Some(tile_part(sprite, coord, self.cell_rect((x, y))))
    }
}

/// Counted from one, which leaves zero for the lack of an image.
fn look(coord: Option<(u32, u32)>) -> Look {
    let (column, row) = coord?;
    let byte = |side: u32| NonZeroU8::new(u8::try_from(side + 1).ok()?);
    Some([byte(column)?, byte(row)?])
}

fn tile_image(
    tile: char,
    coord: Option<(u32, u32)>,
    rect: Rect,
    tilesets: &Tilesets,
    atlas: &Atlas,
) -> Option<Image> {
    Some(tile_part(&atlas.sprite(&tilesets.get(&tile)?.sprite_path)?, coord?, rect))
}

fn tile_part(tileset: &Sprite, (column, row): (u32, u32), rect: Rect) -> Image {
    let corner = vec2(column as f32, row as f32) * TILE_PX;
    tileset.region_image(Rect::from_min_size(corner.to_pos2(), Vec2::splat(TILE_PX)), rect)
}

fn cell_range(min: f32, max: f32) -> Range<usize> {
    (min / TILE_PX).floor().max(0.0) as usize..(max / TILE_PX).ceil().max(0.0) as usize
}

/// Maps drop trailing air from rows and rooms, so missing cells are empty.
fn pad_tiles(text: &str, columns: usize, rows: usize) -> Vec<Vec<char>> {
    let mut lines = text.lines();
    (0..rows)
        .map(|_| {
            let line = lines.next().unwrap_or_default();
            line.chars().chain(std::iter::repeat(EMPTY_TILE)).take(columns).collect()
        })
        .collect()
}

/// One image per decal, in the order of the map.
fn place_decals(
    level: &Value,
    layer: Layer,
    origin: Pos2,
    assets: Option<&CelesteAssets>,
) -> Vec<Image> {
    let Some(atlas) = assets.map(|a| &a.atlas) else { return Vec::new() };
    children(child(level, layer.element()))
        .iter()
        .filter_map(|decal| decal_image(decal, origin, atlas))
        .collect()
}

fn moving_decals(room: &Room, layer: Layer, atlas: &Atlas) -> Vec<Option<Animated>> {
    let decals = children(child(&room.level, layer.element())).iter();
    decals.map(|decal| moving_decal(decal, room.bounds.min, atlas)).collect()
}

pub fn moving_decal(decal: &Value, origin: Pos2, atlas: &Atlas) -> Option<Animated> {
    let path = decal_path(decal["texture"].as_str().unwrap_or_default());
    let sprites = atlas.frames(without_number(&path));
    let frames = sprites.iter().map(|sprite| place_decal(sprite, decal, origin)).collect();
    (sprites.len() > 1).then_some(Animated { frames, delay: DECAL_DELAY, start: 0 })
}

/// The static of a screen, in pieces small enough to be cut anywhere in the noise.
fn screen_noise(screen: Rect, atlas: &Atlas) -> Vec<Animated> {
    let Some(noise) = atlas.sprite("util/noise") else { return Vec::new() };
    let piece = noise.size * 0.5;
    let count = |length: f32, piece: f32| (length / piece).ceil() as usize;
    let mut pieces = Vec::new();
    for y in 0..count(screen.height(), piece.y) {
        for x in 0..count(screen.width(), piece.x) {
            let corner = screen.min + vec2(x as f32, y as f32) * piece;
            let area = Rect::from_min_size(corner, piece).intersect(screen);
            let frame = |i: usize| {
                let cut = vec2((i * 37 % 61) as f32 / 61.0, (i * 53 % 67) as f32 / 67.0) * piece;
                let region = Rect::from_min_size(cut.floor().to_pos2(), area.size());
                noise.region_image(region, area).tinted(NOISE_COLOR)
            };
            let frames = (0..NOISE_FRAMES).map(frame).collect();
            pieces.push(Animated { frames, delay: 0.1, start: 0 });
        }
    }
    pieces
}

pub fn decal_image(decal: &Value, origin: Pos2, atlas: &Atlas) -> Option<Image> {
    let path = decal_path(decal["texture"].as_str().unwrap_or_default());
    let sprite = atlas.sprite(&path).or_else(|| atlas.sprite("@Internal@/missing_image"))?;
    Some(place_decal(&sprite, decal, origin))
}

fn place_decal(sprite: &Sprite, decal: &Value, origin: Pos2) -> Image {
    let scale =
        vec2(number(decal, "scaleX").unwrap_or(1.0), number(decal, "scaleY").unwrap_or(1.0));
    let rotation = number(decal, "rotation").unwrap_or(0.0).to_radians();
    let image = sprite.centered_image(origin + position(decal), scale, rotation);
    image.tinted(color_of(&decal["color"]).unwrap_or(Color32::WHITE))
}

/// A color as maps write it. Those made of digits only end up stored as numbers.
pub fn color_of(value: &Value) -> Option<Color32> {
    match value.as_i64() {
        Some(digits) => parse_color(&format!("{digits:06}")),
        None => parse_color(value.as_str()?),
    }
}

pub fn parse_color(hex: &str) -> Option<Color32> {
    let hex = hex.trim_start_matches('#');
    let channel = |i: usize| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok();
    let alpha = channel(6).unwrap_or(255);
    Some(Color32::from_rgba_unmultiplied(channel(0)?, channel(2)?, channel(4)?, alpha))
}

pub fn decal_path(texture: &str) -> String {
    let path = texture.replace('\\', "/");
    let path = path.strip_suffix(".png").unwrap_or(&path);
    format!("decals/{}", path.strip_prefix("decals/").unwrap_or(path))
}

/// Every room is named `lvl_…` in map files.
fn room_name(level: &Value) -> &str {
    let name = level["name"].as_str().unwrap_or_default();
    name.strip_prefix("lvl_").unwrap_or(name)
}

impl Kind {
    pub fn layer(self) -> Layer {
        match self {
            Self::Entity => Layer::Entities,
            Self::Trigger => Layer::Triggers,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn room() -> Room {
        let level = json!({
            "__name": "level", "name": "lvl_a-00", "x": 80, "y": -184, "width": 32, "height": 20,
            "__children": [
                { "__name": "solids", "innerText": "11\n\n01" },
                { "__name": "entities", "__children": [
                    { "__name": "refill", "x": 16, "y": 8 },
                    { "__name": "zipMover", "x": 0, "y": 0, "width": 24, "height": 16,
                      "__children": [{ "x": 24, "y": 0 }] },
                ]},
            ],
        });
        Room::parse(Arc::new(level), None)
    }

    #[test]
    fn colors_of_digits_are_read_back() {
        assert_eq!(color_of(&json!(0)), Some(Color32::BLACK));
        assert_eq!(color_of(&json!(1020)), Some(Color32::from_rgb(0, 0x10, 0x20)));
        assert_eq!(color_of(&json!("#ff8000")), Some(Color32::from_rgb(255, 128, 0)));
        assert_eq!(color_of(&json!(null)), None);
    }

    #[test]
    fn room_names_lose_their_file_prefix() {
        assert_eq!(room().name, "a-00");
    }

    #[test]
    fn trimmed_rows_are_padded_with_air() {
        let tiles: Vec<String> = room().fg.tiles.iter().map(|r| r.iter().collect()).collect();
        assert_eq!(tiles, ["1100", "0000", "0100"]);
    }

    #[test]
    fn cells_follow_room_position() {
        let grid = room().fg;
        assert_eq!(grid.cell_at(pos2(80.0, -184.0)), Some((0, 0)));
        assert_eq!(grid.cell_at(pos2(111.9, -160.1)), Some((3, 2)));
        assert_eq!(grid.cell_at(pos2(79.9, -184.0)), None);
        assert_eq!(grid.cell_at(pos2(112.0, -184.0)), None);
    }

    #[test]
    fn only_visible_filled_cells_are_listed() {
        let grid = room().fg;
        assert_eq!(grid.filled_cells(Rect::EVERYTHING).count(), 3);
        let first_cell = Rect::from_min_size(pos2(80.0, -184.0), Vec2::splat(7.0));
        assert_eq!(grid.filled_cells(first_cell).count(), 1);
    }

    #[test]
    fn neighbouring_rooms_do_not_share_an_edge() {
        let room = room();
        assert!(room.contains(room.bounds.min));
        assert!(!room.contains(room.bounds.max));
    }

    #[test]
    fn the_smallest_object_under_the_cursor_wins() {
        let room = room();
        let refill = Part { item: ItemId { layer: Layer::Entities, index: 0 }, node: None };
        assert_eq!(room.part_at(pos2(98.0, -174.0), &Layer::ALL, &BTreeSet::new(), None), Some(refill));
        let mover = ItemId { layer: Layer::Entities, index: 1 };
        assert_eq!(room.part_at(pos2(82.0, -182.0), &Layer::ALL, &BTreeSet::new(), None).unwrap().item, mover);
        assert_eq!(room.part_at(pos2(82.0, -182.0), &[Layer::Triggers], &BTreeSet::new(), None), None);
    }

    #[test]
    fn nodes_can_be_grabbed_on_their_own() {
        let parts = room().parts_in(Rect::from_min_size(pos2(106.0, -184.0), Vec2::splat(2.0)), &Layer::ALL, &BTreeSet::new(), None);
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].node, Some(0));
    }

    #[test]
    fn decal_paths_are_normalized() {
        assert_eq!(decal_path("1-forsakencity\\sign.png"), "decals/1-forsakencity/sign");
        assert_eq!(decal_path("decals/generic/snow"), "decals/generic/snow");
    }

    #[test]
    fn colors_are_read_from_hex() {
        assert_eq!(parse_color("ff8000"), Some(Color32::from_rgb(255, 128, 0)));
        assert_eq!(parse_color("nope"), None);
    }

    #[test]
    fn entities_left_alone_are_found_again() {
        let list = |names: &str| names.chars().map(|c| json!(c.to_string())).collect::<Vec<_>>();
        assert_eq!(new_places(&list("abc"), &list("axc")), [Some(0), None, Some(2)]);
        assert_eq!(new_places(&list("abcd"), &list("acd")), [Some(0), None, Some(1), Some(2)]);
        assert_eq!(new_places(&list("ab"), &list("axyb")), [Some(0), Some(3)]);
        assert_eq!(new_places(&list("aa"), &list("aaa")), [Some(0), Some(1)]);
        assert_eq!(new_places(&list("ab"), &list("")), [None, None]);
    }
}
