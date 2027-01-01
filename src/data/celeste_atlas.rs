use std::cmp::Reverse;
use std::collections::HashMap;
use std::fs::File;
use std::io::{self, BufReader, Read};
use std::path::Path;

use byteorder::{LittleEndian, ReadBytesExt};
use eframe::egui::{self, Color32, ColorImage, Pos2, Rect, TextureHandle, TextureId, Vec2};

const DIRECTIONS: [&str; 4] = ["up", "down", "left", "right"];

/// A textured rect in map pixels, ready to draw.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Image {
    pub texture_id: TextureId,
    pub uv: Rect,
    pub rect: Rect,
}

/// A trimmed sprite: `size` is what the atlas stores, `frame_size` the original image,
/// and `trim` how much was cut from its top left corner.
#[derive(Debug, Clone)]
pub struct Sprite {
    texture_id: TextureId,
    size: Vec2,
    pub frame_size: Vec2,
    trim: Vec2,
    atlas_pos: Pos2,
    atlas_size: Vec2,
}

impl Sprite {
    pub fn size(&self) -> Vec2 {
        self.size
    }

    fn region_uv(&self, region: Rect) -> Rect {
        let to_uv = |p: Pos2| {
            let texel = self.atlas_pos + p.to_vec2();
            egui::pos2(texel.x / self.atlas_size.x, texel.y / self.atlas_size.y)
        };
        Rect::from_min_max(to_uv(region.min), to_uv(region.max))
    }

    pub fn image(&self, anchor: Pos2, justify: Vec2, scale: Vec2) -> Image {
        Image {
            texture_id: self.texture_id,
            uv: self.region_uv(Rect::from_min_size(Pos2::ZERO, self.size)),
            rect: self.placed(anchor, justify, scale),
        }
    }

    pub fn region_image(&self, region: Rect, rect: Rect) -> Image {
        Image { texture_id: self.texture_id, uv: self.region_uv(region), rect }
    }

    /// Map rect of the sprite when `anchor` sits at `justify` (0..1) of its frame.
    /// A negative scale yields an inverted rect, which mirrors the sprite.
    fn placed(&self, anchor: Pos2, justify: Vec2, scale: Vec2) -> Rect {
        let min = anchor + (self.trim - justify * self.frame_size) * scale;
        Rect::from_min_max(min, min + self.size * scale)
    }
}

pub struct Atlas {
    sprites: HashMap<String, Sprite>,
    paths_by_segment: HashMap<String, Vec<String>>,
    _textures: Vec<TextureHandle>,
}

impl Atlas {
    pub fn load(name: &str, atlas_dir: &Path, ctx: &egui::Context) -> io::Result<Self> {
        let mut meta = BufReader::new(File::open(atlas_dir.join(format!("{name}.meta")))?);
        skip_meta_header(&mut meta)?;

        let mut sprites = HashMap::new();
        let mut textures = Vec::new();
        for _ in 0..meta.read_i16::<LittleEndian>()? {
            let data_file = read_string(&mut meta)?;
            let image = load_data_file(&atlas_dir.join(format!("{data_file}.data")))?;
            let atlas_size = egui::vec2(image.size[0] as f32, image.size[1] as f32);
            let texture = ctx.load_texture(&data_file, image, egui::TextureFilter::Nearest);

            for _ in 0..meta.read_i16::<LittleEndian>()? {
                let path = read_string(&mut meta)?.replace('\\', "/");
                sprites.insert(path, read_sprite(&mut meta, texture.id(), atlas_size)?);
            }
            textures.push(texture);
        }

        Ok(Self {
            paths_by_segment: index_by_segment(sprites.keys()),
            sprites,
            _textures: textures,
        })
    }

    pub fn sprite(&self, path: &str) -> Option<&Sprite> {
        self.sprites.get(path)
    }

    /// Best guess at the sprite of an entity, from its name alone.
    pub fn entity_sprite(&self, entity_name: &str) -> Option<&Sprite> {
        self.sprite(find_entity_path(&self.paths_by_segment, entity_name)?)
    }
}

fn find_entity_path<'a>(
    paths_by_segment: &'a HashMap<String, Vec<String>>,
    entity_name: &str,
) -> Option<&'a str> {
    let name = entity_name.to_lowercase();
    if let Some(paths) = paths_by_segment.get(&name) {
        return paths.first().map(String::as_str);
    }

    let (base, direction) = DIRECTIONS
        .iter()
        .find_map(|d| Some((name.strip_suffix(d)?, *d)))?;
    let paths = paths_by_segment.get(base)?;
    paths
        .iter()
        .find(|path| path.to_lowercase().contains(&format!("_{direction}")))
        .or(paths.first())
        .map(String::as_str)
}

fn index_by_segment<'a>(paths: impl Iterator<Item = &'a String>) -> HashMap<String, Vec<String>> {
    let mut index: HashMap<String, Vec<String>> = HashMap::new();
    for path in paths {
        for segment in path.to_lowercase().split('/') {
            index.entry(segment.to_string()).or_default().push(path.clone());
        }
    }
    for paths in index.values_mut() {
        paths.sort_by_cached_key(|path| (Reverse(frame_rank(path)), path.len(), path.clone()));
    }
    index
}

fn frame_rank(path: &str) -> u8 {
    let path = path.to_lowercase();
    if path.ends_with("idle00") || path.ends_with("normal00") {
        return 2;
    }
    path.ends_with("00") as u8
}

fn skip_meta_header(meta: &mut impl Read) -> io::Result<()> {
    meta.read_i32::<LittleEndian>()?;
    read_string(meta)?;
    meta.read_i32::<LittleEndian>()?;
    Ok(())
}

fn read_sprite(meta: &mut impl Read, texture_id: TextureId, atlas_size: Vec2) -> io::Result<Sprite> {
    let mut read_pair = || -> io::Result<Vec2> {
        let x = meta.read_i16::<LittleEndian>()?;
        let y = meta.read_i16::<LittleEndian>()?;
        Ok(egui::vec2(x as f32, y as f32))
    };
    Ok(Sprite {
        texture_id,
        atlas_size,
        atlas_pos: read_pair()?.to_pos2(),
        size: read_pair()?,
        trim: -read_pair()?,
        frame_size: read_pair()?,
    })
}

fn read_string(reader: &mut impl Read) -> io::Result<String> {
    let length = reader.read_u8()? as usize;
    let mut buffer = vec![0; length];
    reader.read_exact(&mut buffer)?;
    String::from_utf8(buffer).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

fn load_data_file(path: &Path) -> io::Result<ColorImage> {
    decode_image(&mut BufReader::new(File::open(path)?))
}

/// Run-length encoded BGR(A) pixels, with alpha already premultiplied.
fn decode_image(data: &mut impl Read) -> io::Result<ColorImage> {
    let width = data.read_i32::<LittleEndian>()? as usize;
    let height = data.read_i32::<LittleEndian>()? as usize;
    let has_alpha = data.read_u8()? != 0;

    let mut pixels = Vec::with_capacity(width * height);
    while pixels.len() < width * height {
        let repeat = data.read_u8()? as usize;
        let color = read_color(data, has_alpha)?;
        pixels.extend(std::iter::repeat_n(color, repeat));
    }
    pixels.truncate(width * height);

    Ok(ColorImage { size: [width, height], pixels })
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
        let image = decode_image(&mut data.as_slice()).unwrap();
        let translucent = Color32::from_rgba_premultiplied(30, 20, 10, 128);
        assert_eq!(image.pixels, [translucent, translucent, Color32::TRANSPARENT]);
    }

    #[test]
    fn truncated_image_is_an_error() {
        assert!(decode_image(&mut [9, 0, 0, 0, 9, 0, 0, 0, 1, 2].as_slice()).is_err());
    }

    #[test]
    fn placement_restores_trimmed_frame() {
        let rect = sprite().placed(pos2(8.0, 8.0), vec2(0.5, 0.5), vec2(1.0, 1.0));
        assert_eq!(rect, Rect::from_min_size(pos2(2.0, 4.0), vec2(10.0, 6.0)));
    }

    #[test]
    fn negative_scale_mirrors_around_anchor() {
        let rect = sprite().placed(pos2(8.0, 8.0), vec2(0.5, 0.5), vec2(-1.0, 1.0));
        assert_eq!((rect.min.x, rect.max.x), (14.0, 4.0));
    }

    #[test]
    fn region_uv_is_relative_to_sprite() {
        let uv = sprite().region_uv(Rect::from_min_size(pos2(8.0, 0.0), vec2(8.0, 8.0)));
        assert_eq!(uv.min, pos2(0.54, 0.5));
    }

    fn index(paths: &[&str]) -> HashMap<String, Vec<String>> {
        let paths: Vec<String> = paths.iter().map(|p| p.to_string()).collect();
        index_by_segment(paths.iter())
    }

    #[test]
    fn entity_lookup_prefers_idle_frames() {
        let index = index(&["objects/spring/white", "objects/spring/00", "objects/spring/idle00"]);
        assert_eq!(find_entity_path(&index, "Spring"), Some("objects/spring/idle00"));
    }

    #[test]
    fn entity_lookup_honours_direction() {
        let index = index(&["danger/spikes/default_down00", "danger/spikes/default_up00"]);
        assert_eq!(find_entity_path(&index, "spikesUp"), Some("danger/spikes/default_up00"));
        assert_eq!(find_entity_path(&index, "unknown"), None);
    }
}
