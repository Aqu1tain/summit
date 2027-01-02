use std::cell::RefCell;
use std::collections::HashMap;
use std::fs::File;
use std::io::{self, BufReader, Read};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use byteorder::{LittleEndian, ReadBytesExt};
use eframe::egui::layers::ShapeIdx;
use eframe::egui::{self, Color32, ColorImage, Pos2, Rect, TextureHandle, TextureId, Vec2};

use log::warn;

use crate::data::uploads::{self, Rows, Upload};
use crate::data::mods::Mods;

const DECALS: &str = "decals/";
const BACKGROUNDS: &str = "bgs/";
const MOD_SPRITES: &str = "Graphics/Atlases/Gameplay/";
const PAGE_SIZE: usize = 2048;
const OUTLINES: &str = "dust_creature_outlines/";
const WHITE: &str = "@Internal@/1x1-tinting-pixel";
const MISSING: &str = "@Internal@/missing_image";

/// A textured quad in map pixels, ready to draw. Corners run clockwise from the top left.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Image {
    pub texture_id: TextureId,
    pub uv: Rect,
    pub corners: [Pos2; 4],
    pub tint: Color32,
}

impl Image {
    pub fn bounds(&self) -> Rect {
        Rect::from_points(&self.corners)
    }

    pub fn tinted(mut self, tint: Color32) -> Self {
        self.tint = tint;
        self
    }

    pub fn translated(mut self, offset: Vec2) -> Self {
        for corner in &mut self.corners {
            *corner += offset;
        }
        self
    }
}

/// Images shown one after the other, for as long as each lasts.
#[derive(Debug, Clone, PartialEq)]
pub struct Animated {
    pub frames: Vec<Image>,
    pub delay: f32,
    /// Frame to start from, so that neighbors do not move together.
    pub start: usize,
}

impl Animated {
    pub fn at(&self, time: f32) -> &Image {
        let passed = (time / self.delay.max(0.01)) as usize;
        &self.frames[(self.start + passed) % self.frames.len()]
    }

    pub fn translated(mut self, offset: Vec2) -> Self {
        self.frames.iter_mut().for_each(|frame| *frame = frame.translated(offset));
        self
    }
}

/// What an object looks like outside of a room.
#[derive(Debug, Clone, Default)]
pub struct Preview(pub Vec<(Image, Option<Animated>)>);

impl Preview {
    pub fn still(&self) -> impl Iterator<Item = &Image> {
        self.0.iter().map(|(image, _)| image)
    }

    pub fn at(&self, time: f32) -> Vec<Image> {
        let now = |(image, moving): &(Image, Option<Animated>)| moving.as_ref().map_or(*image, |m| *m.at(time));
        self.0.iter().map(now).collect()
    }

    pub fn moves(&self) -> bool {
        self.0.iter().any(|(_, moving)| moving.is_some())
    }

    /// Room it takes over time.
    pub fn bounds(&self) -> Rect {
        let frames = self.0.iter().filter_map(|(_, moving)| moving.as_ref()).flat_map(|m| &m.frames);
        self.still().chain(frames).map(Image::bounds).fold(Rect::NOTHING, Rect::union)
    }
}

/// A trimmed sprite: `size` is what the atlas stores, `frame_size` the original image,
/// and `trim` how much was cut from its top left corner.
#[derive(Debug, Clone, Copy)]
pub struct Sprite {
    texture_id: TextureId,
    pub size: Vec2,
    pub frame_size: Vec2,
    pub trim: Vec2,
    atlas_pos: Pos2,
    atlas_size: Vec2,
}

impl Sprite {
    fn region_uv(&self, region: Rect) -> Rect {
        let to_uv = |p: Pos2| {
            let texel = self.atlas_pos + p.to_vec2();
            egui::pos2(texel.x / self.atlas_size.x, texel.y / self.atlas_size.y)
        };
        Rect::from_min_max(to_uv(region.min), to_uv(region.max))
    }

    pub fn whole(&self) -> Rect {
        Rect::from_min_size(Pos2::ZERO, self.size)
    }

    /// The sprite with the center of its frame at `anchor`. A negative scale mirrors it.
    pub fn centered_image(&self, anchor: Pos2, scale: Vec2, rotation: f32) -> Image {
        self.transformed(self.whole(), anchor, self.frame_size * 0.5 - self.trim, scale, rotation)
    }

    pub fn region_image(&self, region: Rect, rect: Rect) -> Image {
        Image {
            texture_id: self.texture_id,
            uv: self.region_uv(region),
            corners: [rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom()],
            tint: Color32::WHITE,
        }
    }

    pub fn fitted(&self, rect: Rect) -> Image {
        self.region_image(self.whole(), rect)
    }

    /// Draws a region scaled then rotated around `origin`, which lands on `position`.
    pub fn transformed(
        &self,
        region: Rect,
        position: Pos2,
        origin: Vec2,
        scale: Vec2,
        rotation: f32,
    ) -> Image {
        let (sin, cos) = rotation.sin_cos();
        let place = |x: f32, y: f32| {
            let p = (egui::vec2(x, y) - origin) * scale;
            position + egui::vec2(p.x * cos - p.y * sin, p.x * sin + p.y * cos)
        };
        let Vec2 { x: width, y: height } = region.size();
        Image {
            texture_id: self.texture_id,
            uv: self.region_uv(region),
            corners: [place(0.0, 0.0), place(width, 0.0), place(width, height), place(0.0, height)],
            tint: Color32::WHITE,
        }
    }
}

/// Sprites of the game, completed on demand with those of installed mods.
#[derive(Default)]
pub struct Atlas {
    ctx: egui::Context,
    mods: Rc<Mods>,
    store: RefCell<Store>,
}

#[derive(Default)]
struct Store {
    sprites: Vec<Sprite>,
    /// Paths of the sprites, in the same order.
    paths: Vec<String>,
    ids: HashMap<String, Option<usize>>,
    decals: Vec<String>,
    backgrounds: Vec<String>,
    textures: Vec<TextureHandle>,
    /// Files that the images of the game are in.
    sheets: HashMap<TextureId, PathBuf>,
    /// Images that are not on the graphics card yet.
    waiting: Vec<Upload>,
    page: Option<Page>,
}

/// Small mod sprites share pages, filled shelf by shelf.
struct Page {
    texture: TextureHandle,
    cursor: [usize; 2],
    shelf_height: usize,
}

impl Atlas {
    pub fn load(
        name: &str,
        atlas_dir: &Path,
        mods: Rc<Mods>,
        ctx: &egui::Context,
    ) -> io::Result<Self> {
        let atlas = Self { ctx: ctx.clone(), mods, store: RefCell::default() };
        atlas.add(WHITE, plain([1, 1], Color32::WHITE), None);
        atlas.add(MISSING, plain([8, 8], Color32::from_rgb(200, 60, 120)), None);
        atlas.load_game_sprites(name, atlas_dir)?;
        if let Err(e) = atlas.load_loose_sprites("Misc", atlas_dir) {
            warn!("Some backgrounds are missing: {e}");
        }
        atlas.list_mod_images();
        Ok(atlas)
    }

    fn load_game_sprites(&self, name: &str, atlas_dir: &Path) -> io::Result<()> {
        let mut meta = BufReader::new(File::open(atlas_dir.join(format!("{name}.meta")))?);
        skip_meta_header(&mut meta)?;

        let store = &mut *self.store.borrow_mut();
        for _ in 0..meta.read_i16::<LittleEndian>()? {
            let data_file = read_string(&mut meta)?;
            let sheet = atlas_dir.join(format!("{data_file}.data"));
            let image = PackedImage::new(BufReader::new(File::open(&sheet)?))?;
            let atlas_size = egui::vec2(image.size[0] as f32, image.size[1] as f32);
            let (texture, upload) = Upload::new(&self.ctx, &data_file, image);
            store.waiting.push(upload);
            store.sheets.insert(texture.id(), sheet);

            for _ in 0..meta.read_i16::<LittleEndian>()? {
                let path = read_string(&mut meta)?.replace('\\', "/");
                let sprite = read_sprite(&mut meta, texture.id(), atlas_size)?;
                store.decals.extend(decal_name(&path));
                store.backgrounds.extend(path.starts_with(BACKGROUNDS).then(|| path.clone()));
                store.paths.push(path.clone());
                store.ids.insert(path, Some(store.sprites.len()));
                store.sprites.push(sprite);
            }
            store.textures.push(texture);
        }
        Ok(())
    }

    /// Atlases whose images are files of their own, used by a few backgrounds.
    fn load_loose_sprites(&self, name: &str, atlas_dir: &Path) -> io::Result<()> {
        let mut meta = BufReader::new(File::open(atlas_dir.join(format!("{name}.meta")))?);
        skip_meta_header(&mut meta)?;
        for _ in 0..meta.read_i16::<LittleEndian>()? {
            let folder = atlas_dir.join(read_string(&mut meta)?);
            for _ in 0..meta.read_i16::<LittleEndian>()? {
                let path = read_string(&mut meta)?.replace('\\', "/");
                let (_position, _size) = (read_pair(&mut meta)?, read_pair(&mut meta)?);
                let trim = -read_pair(&mut meta)?;
                let frame = read_pair(&mut meta)?;
                let file = File::open(folder.join(format!("{path}.data"))).map(BufReader::new);
                let Ok(image) = file.and_then(PackedImage::new) else { continue };
                let id = self.add(&path, image, Some(frame));
                let store = &mut *self.store.borrow_mut();
                store.sprites[id].trim = trim;
                store.backgrounds.push(path);
            }
        }
        Ok(())
    }

    fn list_mod_images(&self) {
        let folder = format!("{MOD_SPRITES}{DECALS}");
        let store = &mut *self.store.borrow_mut();
        for file in self.mods.iter().flat_map(|m| m.files_under(&folder)) {
            let path = file.strip_prefix(MOD_SPRITES).and_then(|f| f.strip_suffix(".png"));
            store.decals.extend(path.and_then(decal_name));
        }
        let folder = format!("{MOD_SPRITES}{BACKGROUNDS}");
        for file in self.mods.iter().flat_map(|m| m.files_under(&folder)) {
            let path = file.strip_prefix(MOD_SPRITES).and_then(|f| f.strip_suffix(".png"));
            store.backgrounds.extend(path.map(String::from));
        }
        for names in [&mut store.decals, &mut store.backgrounds] {
            names.sort();
            names.dedup();
        }
    }

    pub fn sprite(&self, path: &str) -> Option<Sprite> {
        Some(self.sprite_by_id(self.sprite_id(path)?))
    }

    /// Images numbered after a name, in order. Numbers can have zeros in front.
    pub fn frames(&self, name: &str) -> Vec<Sprite> {
        let frame = |i: usize| (1..=6).find_map(|width| self.sprite(&format!("{name}{i:0width$}")));
        (0..).map_while(frame).collect()
    }

    /// Path of a sprite without the number of its image.
    pub fn animation_name(&self, id: usize) -> String {
        without_number(&self.store.borrow().paths[id]).to_string()
    }

    pub fn sprite_by_id(&self, id: usize) -> Sprite {
        self.store.borrow().sprites[id]
    }

    pub fn white(&self) -> Sprite {
        self.sprite_by_id(0)
    }

    pub fn sprite_id(&self, path: &str) -> Option<usize> {
        if let Some(id) = self.store.borrow().ids.get(path) {
            return *id;
        }
        let image = self
            .mods
            .read(&format!("{MOD_SPRITES}{path}.png"))
            .and_then(|png| decode_png(&png));
        match image {
            Some(image) => Some(self.add(path, WholeImage { image, sent: 0 }, None)),
            None => {
                let outline = self.outline(path);
                self.store.borrow_mut().ids.insert(path.to_string(), outline);
                outline
            }
        }
    }

    /// An image as it was drawn, with the empty space that the game cuts around it.
    pub fn pixels(&self, path: &str) -> Option<ColorImage> {
        if let Some(png) = self.mods.read(&format!("{MOD_SPRITES}{path}.png")) {
            return decode_png(&png);
        }
        let sprite = self.sprite(path)?;
        let sheet = self.store.borrow().sheets.get(&sprite.texture_id)?.clone();
        let mut sheet = PackedImage::new(BufReader::new(File::open(sheet).ok()?)).ok()?;
        let part = sheet.part(sprite.atlas_pos, sprite.size).ok()?;
        let [width, height] = [sprite.frame_size.x, sprite.frame_size.y].map(|side| side as usize);
        let mut whole = ColorImage::new([width, height], Color32::TRANSPARENT);
        let [left, top] = [sprite.trim.x, sprite.trim.y].map(|side| side.max(0.0) as usize);
        for (y, row) in part.pixels.chunks(part.size[0]).enumerate().take(height.saturating_sub(top)) {
            let count = row.len().min(width.saturating_sub(left));
            let at = (top + y) * width + left;
            whole.pixels[at..at + count].copy_from_slice(&row[..count]);
        }
        Some(whole)
    }

    /// Reads an image again the next time it is needed, as its file changed.
    pub fn forget(&self, path: &str) {
        self.store.borrow_mut().ids.remove(path);
    }

    /// Adds decals made since the start, by their paths without `decals/`.
    pub fn know_decals(&self, names: impl IntoIterator<Item = String>) {
        let store = &mut *self.store.borrow_mut();
        store.decals.extend(names);
        store.decals.sort();
        store.decals.dedup();
    }

    pub fn know_backgrounds(&self, paths: impl IntoIterator<Item = String>) {
        let store = &mut *self.store.borrow_mut();
        store.backgrounds.extend(paths);
        store.backgrounds.sort();
        store.backgrounds.dedup();
    }

    /// Dust is drawn over a line that the game makes while playing, and that plugins ask for.
    fn outline(&self, path: &str) -> Option<usize> {
        let name = path.trim_start_matches("@Internal@/").strip_prefix(OUTLINES)?;
        let sprite = self.sprite(&format!("danger/dustcreature/{name}"))?;
        let sheet = self.store.borrow().sheets.get(&sprite.texture_id)?.clone();
        let mut image = PackedImage::new(BufReader::new(File::open(sheet).ok()?)).ok()?;
        let image = outlined(&image.part(sprite.atlas_pos, sprite.size).ok()?);
        let id = self.add(path, WholeImage { image, sent: 0 }, Some(sprite.frame_size));
        self.store.borrow_mut().sprites[id].trim = sprite.trim - Vec2::splat(1.0);
        Some(id)
    }

    /// Decal paths without the `decals/` prefix, one per animation.
    pub fn decals(&self) -> Vec<String> {
        self.store.borrow().decals.clone()
    }

    pub fn backgrounds(&self) -> Vec<String> {
        self.store.borrow().backgrounds.clone()
    }

    fn add(&self, path: &str, image: impl Rows + Send + 'static, frame: Option<Vec2>) -> usize {
        let [width, height] = image.size();
        let size = egui::vec2(width as f32, height as f32);
        let store = &mut *self.store.borrow_mut();
        let (texture_id, atlas_pos, atlas_size) = self.upload(store, path, image);
        store.paths.push(path.to_string());
        store.sprites.push(Sprite {
            texture_id,
            size,
            frame_size: frame.unwrap_or(size),
            trim: Vec2::ZERO,
            atlas_pos,
            atlas_size,
        });
        let id = store.sprites.len() - 1;
        store.ids.insert(path.to_string(), Some(id));
        id
    }

    /// Sends the images first seen in this frame, in a place reserved before they are drawn.
    pub fn send_images(&self, place: ShapeIdx) {
        uploads::send(&self.ctx, place, &mut self.store.borrow_mut().waiting);
    }

    fn upload(
        &self,
        store: &mut Store,
        name: &str,
        image: impl Rows + Send + 'static,
    ) -> (TextureId, Pos2, Vec2) {
        let [width, height] = image.size();
        if width > PAGE_SIZE / 2 || height > PAGE_SIZE / 2 {
            let (texture, upload) = Upload::new(&self.ctx, name, image);
            store.waiting.push(upload);
            let id = texture.id();
            store.textures.push(texture);
            return (id, Pos2::ZERO, egui::vec2(width as f32, height as f32));
        }

        let fits = store.page.as_mut().is_some_and(|page| page.make_room(width, height));
        if !fits {
            let (texture, upload) = Upload::new(&self.ctx, "mod sprites", Blank([PAGE_SIZE; 2]));
            store.waiting.push(upload);
            store.textures.push(texture.clone());
            store.page = Some(Page { texture, cursor: [0, 0], shelf_height: height + 1 });
        }
        let page = store.page.as_mut().unwrap();
        let [x, y] = page.cursor;
        store.waiting.push(Upload::part(&page.texture, [x, y], image));
        page.cursor[0] += width + 1;
        (page.texture.id(), egui::pos2(x as f32, y as f32), Vec2::splat(PAGE_SIZE as f32))
    }
}

impl Page {
    fn make_room(&mut self, width: usize, height: usize) -> bool {
        if self.cursor[0] + width > PAGE_SIZE {
            self.cursor = [0, self.cursor[1] + self.shelf_height];
            self.shelf_height = 0;
        }
        self.shelf_height = self.shelf_height.max(height + 1);
        self.cursor[1] + self.shelf_height <= PAGE_SIZE
    }
}

pub fn without_number(path: &str) -> &str {
    path.trim_end_matches(|c: char| c.is_ascii_digit())
}

/// Animated decals are numbered, only their first frame is worth listing.
fn decal_name(path: &str) -> Option<String> {
    let name = path.strip_prefix(DECALS)?;
    let digits = name.len() - name.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    let is_first_frame = name[name.len() - digits..].bytes().all(|b| b == b'0');
    (digits < 2 || is_first_frame).then(|| name.to_string())
}

/// An image of the game that is alone in its file.
pub fn decode_file(path: &Path) -> io::Result<ColorImage> {
    let mut image = PackedImage::new(BufReader::new(File::open(path)?))?;
    let [width, height] = image.size;
    image.part(Pos2::ZERO, egui::vec2(width as f32, height as f32))
}

pub fn decode_png(png: &[u8]) -> Option<ColorImage> {
    let image = image::load_from_memory(png).ok()?.to_rgba8();
    let size = [image.width() as usize, image.height() as usize];
    Some(ColorImage::from_rgba_unmultiplied(size, image.as_raw()))
}

fn skip_meta_header(meta: &mut impl Read) -> io::Result<()> {
    meta.read_i32::<LittleEndian>()?;
    read_string(meta)?;
    meta.read_i32::<LittleEndian>()?;
    Ok(())
}

fn read_sprite(meta: &mut impl Read, texture_id: TextureId, atlas_size: Vec2) -> io::Result<Sprite> {
    Ok(Sprite {
        texture_id,
        atlas_size,
        atlas_pos: read_pair(meta)?.to_pos2(),
        size: read_pair(meta)?,
        trim: -read_pair(meta)?,
        frame_size: read_pair(meta)?,
    })
}

fn read_pair(meta: &mut impl Read) -> io::Result<Vec2> {
    let x = meta.read_i16::<LittleEndian>()?;
    let y = meta.read_i16::<LittleEndian>()?;
    Ok(egui::vec2(x as f32, y as f32))
}

fn read_string(reader: &mut impl Read) -> io::Result<String> {
    let length = reader.read_u8()? as usize;
    let mut buffer = vec![0; length];
    reader.read_exact(&mut buffer)?;
    String::from_utf8(buffer).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

fn plain(size: [usize; 2], color: Color32) -> WholeImage {
    WholeImage { image: ColorImage::new(size, color), sent: 0 }
}

struct Blank([usize; 2]);

impl Rows for Blank {
    fn size(&self) -> [usize; 2] {
        self.0
    }

    fn next(&mut self, rows: usize) -> io::Result<Vec<u8>> {
        Ok(vec![0; self.0[0] * rows * 4])
    }
}

struct WholeImage {
    image: ColorImage,
    sent: usize,
}

impl Rows for WholeImage {
    fn size(&self) -> [usize; 2] {
        self.image.size
    }

    fn next(&mut self, rows: usize) -> io::Result<Vec<u8>> {
        let count = rows * self.image.size[0];
        let pixels = &self.image.pixels[self.sent..self.sent + count];
        self.sent += count;
        Ok(pixels.iter().flat_map(|pixel| pixel.to_array()).collect())
    }
}

/// Run-length encoded BGR(A) pixels, with alpha already premultiplied. They are only
/// unpacked when sent, as the largest image takes 64 MB.
struct PackedImage<R> {
    size: [usize; 2],
    has_alpha: bool,
    data: R,
    /// Pixels of the last run that go in the next rows.
    left: (Color32, usize),
}

impl<R: Read> PackedImage<R> {
    fn new(mut data: R) -> io::Result<Self> {
        let width = data.read_i32::<LittleEndian>()? as usize;
        let height = data.read_i32::<LittleEndian>()? as usize;
        let has_alpha = data.read_u8()? != 0;
        Ok(Self { size: [width, height], has_alpha, data, left: (Color32::TRANSPARENT, 0) })
    }
}

impl<R: Read> PackedImage<R> {
    fn part(&mut self, corner: Pos2, size: Vec2) -> io::Result<ColorImage> {
        let [left, top, width, height] = [corner.x, corner.y, size.x, size.y].map(|side| side as usize);
        for _ in 0..top {
            self.next(1)?;
        }
        let mut pixels = Vec::with_capacity(width * height);
        for _ in 0..height {
            let row = self.next(1)?;
            let row = row.chunks_exact(4).skip(left).take(width);
            pixels.extend(row.map(|c| Color32::from_rgba_premultiplied(c[0], c[1], c[2], c[3])));
        }
        Ok(ColorImage { size: [width, height], pixels })
    }
}

/// White around what can be seen, on an image larger by a pixel on each side.
fn outlined(image: &ColorImage) -> ColorImage {
    let [width, height] = image.size.map(|side| side as i32);
    let seen = |x: i32, y: i32| {
        (0..width).contains(&x) && (0..height).contains(&y) && image.pixels[(y * width + x) as usize].a() > 0
    };
    let color = |x: i32, y: i32| {
        let near = [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(dx, dy)| seen(x + dx, y + dy));
        if near { Color32::WHITE } else { Color32::TRANSPARENT }
    };
    let pixels = (-1..=height).flat_map(|y| (-1..=width).map(move |x| (x, y)));
    ColorImage { size: image.size.map(|side| side + 2), pixels: pixels.map(|(x, y)| color(x, y)).collect() }
}

impl<R: Read> Rows for PackedImage<R> {
    fn size(&self) -> [usize; 2] {
        self.size
    }

    fn next(&mut self, rows: usize) -> io::Result<Vec<u8>> {
        let wanted = self.size[0] * rows;
        let mut pixels = Vec::with_capacity(wanted * 4);
        while pixels.len() < wanted * 4 {
            if self.left.1 == 0 {
                let repeat = self.data.read_u8()? as usize;
                self.left = (read_color(&mut self.data, self.has_alpha)?, repeat);
            }
            let (color, repeat) = &mut self.left;
            let used = (*repeat).min(wanted - pixels.len() / 4);
            for _ in 0..used {
                pixels.extend(color.to_array());
            }
            *repeat -= used;
        }
        Ok(pixels)
    }
}

fn read_color(data: &mut impl Read, has_alpha: bool) -> io::Result<Color32> {
    let alpha = if has_alpha { data.read_u8()? } else { 255 };
    if alpha == 0 {
        return Ok(Color32::TRANSPARENT);
    }
    let (b, g, r) = (data.read_u8()?, data.read_u8()?, data.read_u8()?);
    Ok(Color32::from_rgba_premultiplied(r, g, b, alpha))
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{pos2, vec2};

    fn sprite() -> Sprite {
        Sprite {
            texture_id: TextureId::default(),
            size: vec2(10.0, 6.0),
            frame_size: vec2(16.0, 16.0),
            trim: vec2(2.0, 4.0),
            atlas_pos: pos2(100.0, 50.0),
            atlas_size: vec2(200.0, 100.0),
        }
    }

    #[test]
    fn decodes_runs_and_keeps_premultiplied_alpha() {
        let mut data = vec![3, 0, 0, 0, 1, 0, 0, 0, 1];
        data.extend([2, 128, 10, 20, 30]);
        data.extend([1, 0]);
        let mut image = PackedImage::new(data.as_slice()).unwrap();
        assert_eq!(image.next(1).unwrap(), [30, 20, 10, 128, 30, 20, 10, 128, 0, 0, 0, 0]);
    }

    #[test]
    fn outlines_go_around_what_can_be_seen() {
        let mut dot = ColorImage::new([2, 1], Color32::TRANSPARENT);
        dot.pixels[0] = Color32::BLACK;
        let around = outlined(&dot);
        assert_eq!(around.size, [4, 3]);
        let shown: Vec<bool> = around.pixels.iter().map(|pixel| *pixel == Color32::WHITE).collect();
        let (o, x) = (false, true);
        assert_eq!(shown, [o, x, o, o, x, x, x, o, o, x, o, o]);
    }

    #[test]
    fn runs_go_on_from_a_row_to_the_next() {
        let mut data = vec![2, 0, 0, 0, 2, 0, 0, 0, 0];
        data.extend([3, 1, 2, 3, 1, 9, 9, 9]);
        let mut image = PackedImage::new(data.as_slice()).unwrap();
        assert_eq!(image.next(1).unwrap(), [3, 2, 1, 255, 3, 2, 1, 255]);
        assert_eq!(image.next(1).unwrap(), [3, 2, 1, 255, 9, 9, 9, 255]);
        assert!(image.next(1).is_err());
    }

    #[test]
    fn truncated_image_is_an_error() {
        let cut = [9, 0, 0, 0, 9, 0, 0, 0, 1, 2];
        assert!(PackedImage::new(cut.as_slice()).unwrap().next(9).is_err());
        assert!(PackedImage::new(&cut[..5]).is_err());
    }

    #[test]
    fn placement_restores_trimmed_frame() {
        let image = sprite().centered_image(pos2(8.0, 8.0), vec2(1.0, 1.0), 0.0);
        assert_eq!(image.bounds(), Rect::from_min_size(pos2(2.0, 4.0), vec2(10.0, 6.0)));
    }

    #[test]
    fn negative_scale_mirrors_around_anchor() {
        let image = sprite().centered_image(pos2(8.0, 8.0), vec2(-1.0, 1.0), 0.0);
        assert_eq!((image.corners[0].x, image.corners[1].x), (14.0, 4.0));
    }

    #[test]
    fn rotation_turns_around_anchor() {
        let quarter = std::f32::consts::FRAC_PI_2;
        let bounds = sprite().centered_image(pos2(8.0, 8.0), vec2(1.0, 1.0), quarter).bounds();
        assert!((bounds.min - pos2(6.0, 2.0)).length() < 0.001);
    }

    #[test]
    fn region_uv_is_relative_to_sprite() {
        let uv = sprite().region_uv(Rect::from_min_size(pos2(8.0, 0.0), vec2(8.0, 8.0)));
        assert_eq!(uv.min, pos2(0.54, 0.5));
    }

    #[test]
    fn decals_are_listed_once_per_animation() {
        assert_eq!(decal_name("decals/a/flag00"), Some("a/flag00".into()));
        assert_eq!(decal_name("decals/a/flag01"), None);
        assert_eq!(decal_name("decals/a/rock_2"), Some("a/rock_2".into()));
        assert_eq!(decal_name("objects/door00"), None);
    }

    #[test]
    fn mod_sprites_fill_pages_shelf_by_shelf() {
        let ctx = egui::Context::default();
        let blank = ColorImage::new([1, 1], Color32::WHITE);
        let texture = ctx.load_texture("t", blank, egui::TextureFilter::Nearest);
        let mut page = Page { texture, cursor: [PAGE_SIZE - 4, 0], shelf_height: 20 };
        assert!(page.make_room(16, 8));
        assert_eq!(page.cursor, [0, 20]);
        page.cursor = [0, PAGE_SIZE - 4];
        assert!(!page.make_room(16, 8));
    }
}
