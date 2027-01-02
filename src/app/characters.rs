//! Characters of the mod, who can speak like those of the game.

use std::fs;
use std::io;
use std::path::PathBuf;

use eframe::egui::{Color32, ColorImage};

use crate::language::say;
use crate::app::art::{write_file, write_png};
use crate::app::CelesteMapEditor;
use crate::data::art_files::with_element;
use crate::data::portraits::IMAGES;

const FILE: &str = "Graphics/Portraits.xml";
/// Side of the faces of the game.
const SIDE: u32 = 160;
/// Characters with a voice, and the box their words are in.
pub const VOICES: [(&str, &str, &str); 7] = [
    ("madeline", "Madeline", "madeline"),
    ("badeline", "Badeline", "badeline"),
    ("theo", "Theo", "theo"),
    ("granny", "Granny", "granny"),
    ("oshiro", "Oshiro", "oshiro"),
    ("mom", "Mom", "default"),
    ("ex", "Ex", "default"),
];

pub struct NewCharacter {
    pub name: String,
    pub voice: usize,
    pub faces: Vec<NewFace>,
}

pub struct NewFace {
    pub name: String,
    pub image: ColorImage,
}

/// What maps and dialogs can call something: letters, digits and underscores.
fn plain(text: &str) -> String {
    let words = text.to_lowercase();
    let words = words.split(|c: char| !c.is_ascii_alphanumeric()).filter(|word| !word.is_empty());
    words.collect::<Vec<_>>().join("_")
}

/// What the names of the characters of a mod start with.
pub fn prefix(project: &str) -> String {
    format!("{}_", plain(project))
}

impl CelesteMapEditor {
    /// Writes a character in the mod. Returns what dialogs call it.
    pub fn add_character(&mut self, character: &NewCharacter) -> Result<String, String> {
        let project = self.project().ok_or("Characters are kept in a mod")?;
        let name = plain(&character.name);
        if name.is_empty() {
            return Err("The character needs a name, with letters".to_string());
        }
        // All mods share the names of characters.
        let id = format!("{}{name}", prefix(&project.name()));
        let taken = self.assets.as_ref().is_some_and(|assets| assets.portraits.contains_key(&id));
        if taken {
            return Err(say("{} already exists", &[&character.name.trim()]));
        }
        let folder = format!("{}/{name}/", project.name());
        let (voice, _, words) = VOICES[character.voice.min(VOICES.len() - 1)];
        let mut lines = String::from("    <Center/>\n    <sfxs>\n");
        let mut names: Vec<String> = Vec::new();
        for (index, face) in character.faces.iter().enumerate() {
            let wanted = if index == 0 { "normal".to_string() } else { plain(&face.name) };
            let free = (1..).map(|n| if n == 1 { wanted.clone() } else { format!("{wanted}{n}") });
            let free = free.into_iter().find(|name| !name.is_empty() && !names.contains(name));
            names.push(free.unwrap_or_default());
        }
        for name in &names {
            lines += &format!("      <{name} index=\"1\"/>\n");
        }
        lines += "    </sfxs>\n";
        for name in &names {
            for moment in ["idle", "talk"] {
                lines += &format!("    <Loop id=\"{moment}_{name}\" path=\"{name}\" delay=\"0.1\"/>\n");
            }
        }
        let element = format!(
            "  <portrait_{id} path=\"{folder}\" sfx=\"{voice}\" textbox=\"{words}\">\n{lines}  </portrait_{id}>\n"
        );
        let images = project.folder.join(IMAGES).join(&folder);
        let file = project.folder.join(FILE);
        let write = || -> io::Result<()> {
            for (face, name) in character.faces.iter().zip(&names) {
                write_png(&images.join(format!("{name}00.png")), &face.image)?;
            }
            let xml = match fs::read_to_string(&file) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                xml => xml.unwrap_or_default(),
            };
            write_file(&file, &with_element(&xml, "Sprites", &element))
        };
        write().map_err(|e| e.to_string())?;
        if let Some(assets) = &mut self.assets {
            assets.reload_portraits();
        }
        Ok(id)
    }
}

/// Faces named after their files, as large as those of the game.
pub fn read_faces(files: &[PathBuf]) -> Vec<NewFace> {
    let read = |file: &PathBuf| {
        let image = image::open(file).ok()?;
        let name = file.file_stem()?.to_string_lossy().into_owned();
        Some(NewFace { name, image: fitted(&image) })
    };
    files.iter().filter_map(read).collect()
}

/// Small drawings keep their pixels, large ones are made smaller. Both stay in the middle.
fn fitted(image: &image::DynamicImage) -> ColorImage {
    let longest = image.width().max(image.height()).max(1);
    let (width, height, filter) = match longest <= SIDE {
        true => {
            let times = SIDE / longest;
            (image.width() * times, image.height() * times, image::imageops::FilterType::Nearest)
        }
        false => {
            let scale = SIDE as f32 / longest as f32;
            let side = |side: u32| ((side as f32 * scale).round() as u32).max(1);
            (side(image.width()), side(image.height()), image::imageops::FilterType::Lanczos3)
        }
    };
    let small = image.resize_exact(width, height, filter).to_rgba8();
    let mut face = ColorImage::new([SIDE as usize; 2], Color32::TRANSPARENT);
    let (left, top) = ((SIDE - width) / 2, (SIDE - height) / 2);
    for (x, y, pixel) in small.enumerate_pixels() {
        let [r, g, b, a] = pixel.0;
        face[((left + x) as usize, (top + y) as usize)] = Color32::from_rgba_unmultiplied(r, g, b, a);
    }
    face
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_plain() {
        assert_eq!(plain("Léa du Nord !"), "l_a_du_nord");
        assert_eq!(plain("Night Climb"), "night_climb");
        assert_eq!(plain("!!"), "");
    }

    #[test]
    fn faces_get_the_size_of_the_game() {
        let small = image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(40, 20, image::Rgba([9, 9, 9, 255])));
        let face = fitted(&small);
        assert_eq!(face.size, [160, 160]);
        assert_eq!((face[(0, 39)].a(), face[(0, 40)].a(), face[(159, 119)].a()), (0, 255, 255));
        let large = image::DynamicImage::ImageRgba8(image::RgbaImage::new(1000, 500));
        assert_eq!(fitted(&large).size, [160, 160]);
    }
}
