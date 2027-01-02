//! What moves in the game: sprites that loop, and the grass on the edge of tiles.

use std::collections::HashMap;

use eframe::egui::{vec2, Vec2};
use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;

/// Loops the game starts from its code rather than from `Sprites.xml`.
const IN_CODE: [(&str, f32); 4] = [
    ("objects/refill/idle", 0.1),
    ("objects/refillTwo/idle", 0.1),
    ("objects/resortLantern/lantern", 0.3),
    ("scenery/flutterbird/idle", 0.1),
];

#[derive(Debug, Clone, PartialEq)]
pub struct Loop {
    pub delay: f32,
    /// Order of the images, when it is not simply all of them.
    pub frames: Option<Vec<usize>>,
}

/// Loops by the name of their images without the number.
pub type Loops = HashMap<String, Loop>;

/// Images standing on a tile, such as grass.
#[derive(Debug, Clone, PartialEq)]
pub struct TileSprite {
    pub path: String,
    pub delay: f32,
    pub offset: Vec2,
    pub origin: Vec2,
}

pub type TileSprites = HashMap<String, TileSprite>;

pub fn loops<'a>(files: impl IntoIterator<Item = &'a [u8]>) -> Loops {
    let in_code = IN_CODE.iter().map(|(name, delay)| {
        (name.to_string(), Loop { delay: *delay, frames: None })
    });
    let mut loops: Loops = in_code.collect();
    for file in files {
        read_loops(file, &mut loops);
    }
    loops
}

fn read_loops(xml: &[u8], loops: &mut Loops) {
    let mut folder = String::new();
    let mut own: HashMap<String, Vec<(String, Loop)>> = HashMap::new();
    let mut sprite = String::new();
    each_element(xml, |name, element| {
        if name != "Loop" {
            if let Some(path) = attribute(element, "path").filter(|_| name != "Anim") {
                sprite = name.to_string();
                folder = path;
                let copied = attribute(element, "copy").and_then(|source| own.get(&source).cloned());
                for (path, animation) in copied.into_iter().flatten() {
                    loops.entry(format!("{folder}{path}")).or_insert(animation);
                }
            }
            return;
        }
        let animation = Loop {
            delay: attribute(element, "delay").and_then(|d| d.parse().ok()).unwrap_or(0.1),
            frames: attribute(element, "frames").map(|frames| read_frames(&frames)),
        };
        let path = attribute(element, "path").unwrap_or_default();
        own.entry(sprite.clone()).or_default().push((path.clone(), animation.clone()));
        loops.entry(format!("{folder}{path}")).or_insert(animation);
    });
}

/// `0-3,5,7*2` stands for 0, 1, 2, 3, 5, 7 and 7.
fn read_frames(text: &str) -> Vec<usize> {
    let number = |text: &str| text.trim().parse::<usize>().ok();
    let expand = |part: &str| -> Option<Vec<usize>> {
        if let Some((frame, times)) = part.split_once('*') {
            return Some(vec![number(frame)?; number(times)?]);
        }
        if let Some((from, to)) = part.split_once('-') {
            let (from, to) = (number(from)?, number(to)?);
            return Some(if from <= to { (from..=to).collect() } else { (to..=from).rev().collect() });
        }
        Some(vec![number(part)?])
    };
    text.split(',').filter_map(expand).flatten().collect()
}

pub fn tile_sprites(xml: &[u8]) -> TileSprites {
    let mut sprites = TileSprites::new();
    each_element(xml, |name, element| {
        let text = |key: &str| attribute(element, key);
        let number = |key: &str| text(key).and_then(|n| n.parse().ok()).unwrap_or(0.0);
        if let Some((id, path)) = text("name").zip(text("path")).filter(|_| name == "sprite") {
            let sprite = TileSprite {
                path,
                delay: number("delay"),
                offset: vec2(number("posX"), number("posY")),
                origin: vec2(number("origX"), number("origY")),
            };
            sprites.insert(id, sprite);
        }
    });
    sprites
}

pub(super) fn each_element(xml: &[u8], mut read: impl FnMut(&str, &BytesStart)) {
    let mut reader = Reader::from_reader(xml);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(element) | Event::Empty(element)) => {
                let name = String::from_utf8_lossy(element.name().as_ref()).into_owned();
                read(&name, &element);
            }
            Ok(Event::Eof) | Err(_) => return,
            Ok(_) => {}
        }
    }
}

pub(super) fn attribute(element: &BytesStart, name: &str) -> Option<String> {
    let attribute = element.try_get_attribute(name).ok()??;
    Some(attribute.unescape_value().ok()?.into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loops_come_from_the_sprites_of_the_game() {
        let xml = br#"<Sprites>
            <berry path="collectables/berry/" start="idle"><Center/>
                <Loop id="idle" path="normal" delay=".2" frames="0-2,1*2"/>
                <Anim id="collect" path="collect" delay=".07"/>
            </berry>
            <ghost copy="berry" path="collectables/ghost/"/>
        </Sprites>"#;
        let loops = loops([&xml[..]]);
        let expected = Loop { delay: 0.2, frames: Some(vec![0, 1, 2, 1, 1]) };
        assert_eq!(loops["collectables/berry/normal"], expected);
        assert_eq!(loops["collectables/ghost/normal"], expected);
        assert!(!loops.contains_key("collectables/berry/collect"));
        assert!(loops.contains_key("objects/refill/idle"));
    }

    #[test]
    fn grass_knows_where_it_stands() {
        let xml = br#"<Data><sprite name="grass" path="animatedTiles/grass/a" delay="0.2"
            posX="0" posY="-8" origX="4" origY="4"/></Data>"#;
        let grass = &tile_sprites(xml)["grass"];
        assert_eq!((grass.offset, grass.origin), (vec2(0.0, -8.0), vec2(4.0, 4.0)));
    }
}
