//! Characters that can speak, and the faces they have.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::rc::Rc;

use eframe::egui::{ColorImage, Context, TextureFilter, TextureHandle};

use crate::data::animations::{attribute, each_element};
use crate::data::celeste_atlas::{decode_file, decode_png};
use crate::data::mods::Mods;

const PREFIX: &str = "portrait_";
const FACE: &str = "idle_";
pub const IMAGES: &str = "Graphics/Atlases/Portraits";
/// Faces that only play for a moment during another.
const PASSING: [&str; 3] = ["_blink", "_shine", "_twitch"];

#[derive(Debug, Clone, PartialEq)]
pub struct Face {
    pub name: String,
    /// Its first image, without its number.
    pub image: String,
}

/// Faces by character.
pub type Portraits = BTreeMap<String, Vec<Face>>;

/// From the `Portraits.xml` of the game and of mods.
pub fn portraits<'a>(files: impl IntoIterator<Item = &'a [u8]>) -> Portraits {
    let mut portraits = Portraits::new();
    for file in files {
        let (mut current, mut folder) = (String::new(), String::new());
        each_element(file, |name, element| {
            if let Some(name) = name.strip_prefix(PREFIX) {
                current = name.to_string();
                folder = attribute(element, "path").unwrap_or_default();
                let source = attribute(element, "copy").unwrap_or_default();
                let copied = portraits.get(source.trim_start_matches(PREFIX)).cloned();
                let faces = portraits.entry(current.clone()).or_default();
                for face in copied.into_iter().flatten() {
                    // The same faces, drawn again in a folder of their own.
                    let file = face.image.rsplit('/').next().unwrap_or_default();
                    faces.push(Face { image: format!("{folder}{file}"), ..face });
                }
                return;
            }
            let face = attribute(element, "id").and_then(|id| Some(id.strip_prefix(FACE)?.to_string()));
            let Some((face, faces)) = face.zip(portraits.get_mut(&current)) else { return };
            let passes = PASSING.iter().any(|passing| face.contains(passing));
            if !passes && !faces.iter().any(|known| known.name == face) {
                let image = format!("{folder}{}", attribute(element, "path").unwrap_or_default());
                faces.push(Face { name: face, image });
            }
        });
    }
    portraits.retain(|_, faces| !faces.is_empty());
    portraits
}

/// Pictures of the faces, read the first time they are looked at.
pub struct FaceImages {
    folder: PathBuf,
    mods: Rc<Mods>,
    known: HashMap<String, Option<TextureHandle>>,
}

impl FaceImages {
    pub fn new(folder: PathBuf, mods: Rc<Mods>) -> Self {
        Self { folder, mods, known: HashMap::new() }
    }

    pub fn known(&self, face: &Face) -> Option<&Option<TextureHandle>> {
        self.known.get(&face.image)
    }

    pub fn read(&mut self, face: &Face, ctx: &Context) -> Option<TextureHandle> {
        if let Some(known) = self.known.get(&face.image) {
            return known.clone();
        }
        let image = ["00", "", "01"].iter().find_map(|number| self.image(&format!("{}{number}", face.image)));
        let texture = image.map(|image| ctx.load_texture("face", image, TextureFilter::Linear));
        self.known.insert(face.image.clone(), texture.clone());
        texture
    }

    fn image(&self, path: &str) -> Option<ColorImage> {
        let of_mod = self.mods.read(&format!("{IMAGES}/{path}.png")).and_then(|png| decode_png(&png));
        of_mod.or_else(|| decode_file(&self.folder.join(format!("{path}.data"))).ok())
    }

    pub fn forget(&mut self) {
        self.known.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn characters_come_with_their_faces() {
        let xml = br#"<Sprites>
            <portrait_theo path="theo/"><sfxs><normal index="1"/></sfxs>
                <Loop id="idle_normal" path="normal"/><Anim id="talk_normal" path="t"/><Loop id="idle_wtf" path="w"/>
                <Anim id="idle_normal_blink1" path="normal"/>
            </portrait_theo>
            <portrait_webcam_theo copy="portrait_theo" path="theomirror/"></portrait_webcam_theo>
        </Sprites>"#;
        let portraits = portraits([&xml[..]]);
        let faces = |name: &str| portraits[name].iter().map(|f| (f.name.as_str(), f.image.as_str())).collect::<Vec<_>>();
        assert_eq!(faces("theo"), [("normal", "theo/normal"), ("wtf", "theo/w")]);
        assert_eq!(faces("webcam_theo"), [("normal", "theomirror/normal"), ("wtf", "theomirror/w")]);
    }
}
