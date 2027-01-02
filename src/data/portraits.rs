//! Characters that can speak, and the faces they have.

use std::collections::BTreeMap;

use crate::data::animations::{attribute, each_element};

const PREFIX: &str = "portrait_";
const FACE: &str = "idle_";

/// Expressions by character.
pub type Portraits = BTreeMap<String, Vec<String>>;

/// From the `Portraits.xml` of the game and of mods.
pub fn portraits<'a>(files: impl IntoIterator<Item = &'a [u8]>) -> Portraits {
    let mut portraits = Portraits::new();
    for file in files {
        let mut current = String::new();
        each_element(file, |name, element| {
            if let Some(name) = name.strip_prefix(PREFIX) {
                current = name.to_string();
                let source = attribute(element, "copy").unwrap_or_default();
                let copied = portraits.get(source.trim_start_matches(PREFIX)).cloned();
                portraits.entry(current.clone()).or_default().extend(copied.unwrap_or_default());
                return;
            }
            let face = attribute(element, "id").and_then(|id| Some(id.strip_prefix(FACE)?.to_string()));
            let faces = portraits.get_mut(&current);
            if let Some((face, faces)) = face.zip(faces).filter(|(face, faces)| !faces.contains(face)) {
                faces.push(face);
            }
        });
    }
    portraits.retain(|_, faces| !faces.is_empty());
    portraits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn characters_come_with_their_faces() {
        let xml = br#"<Sprites>
            <portrait_theo path="theo/"><sfxs><normal index="1"/></sfxs>
                <Loop id="idle_normal" path="normal"/><Anim id="talk_normal" path="t"/><Loop id="idle_wtf" path="w"/>
            </portrait_theo>
            <portrait_webcam_theo copy="portrait_theo" path="theo/"></portrait_webcam_theo>
        </Sprites>"#;
        let portraits = portraits([&xml[..]]);
        assert_eq!(portraits["theo"], ["normal", "wtf"]);
        assert_eq!(portraits["webcam_theo"], portraits["theo"]);
    }
}
