//! Changes the files that describe tilesets and decals, leaving the rest as it was written.

use std::borrow::Cow;
use std::ops::Range;

use quick_xml::escape::escape;
use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;

const BOM: char = '\u{feff}';

/// A tileset as its line of the file says.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TilesetLine {
    pub id: char,
    pub path: String,
    /// The one whose rules it follows.
    pub copy: Option<char>,
    /// Whether it joins the other tilesets it touches.
    pub joins: bool,
    /// What footsteps sound like, or the usual sound of the game.
    pub sound: Option<i64>,
}

/// Something a decal does in the game, such as `<parallax amount="0.1"/>`.
#[derive(Debug, Clone, PartialEq)]
pub struct Property {
    pub name: String,
    pub attributes: Vec<(String, String)>,
}

/// An element of a file, from its first character to its last.
struct Element {
    opening: Range<usize>,
    whole: Range<usize>,
    attributes: Vec<(String, String)>,
    children: Vec<Property>,
}

impl Element {
    fn get(&self, name: &str) -> Option<&str> {
        self.attributes.iter().find(|(key, _)| key == name).map(|(_, value)| value.as_str())
    }
}

pub fn tilesets(xml: &str) -> Vec<TilesetLine> {
    let line = |element: &Element| {
        Some(TilesetLine {
            id: element.get("id")?.chars().next()?,
            path: element.get("path")?.replace('\\', "/"),
            copy: element.get("copy").and_then(|copy| copy.chars().next()),
            joins: element.get("ignores") != Some("*"),
            sound: element.get("sound").and_then(|sound| sound.parse().ok()),
        })
    };
    elements(without_mark(xml), "Tileset").iter().filter_map(line).collect()
}

/// Adds a tileset after the others, or changes the one with the same letter.
pub fn with_tileset(xml: &str, tileset: &TilesetLine) -> String {
    let content = without_mark(xml);
    let id = tileset.id.to_string();
    let attributes = [
        ("id", Some(id.clone())),
        ("copy", tileset.copy.map(String::from)),
        ("path", Some(tileset.path.clone())),
        ("ignores", (!tileset.joins).then(|| "*".to_string())),
        ("sound", tileset.sound.map(|sound| sound.to_string())),
    ];
    let known = elements(content, "Tileset").into_iter().find(|element| element.get("id") == Some(&id));
    let changed = match known {
        Some(element) => {
            let closes = content[element.opening.clone()].ends_with("/>");
            // Joining again only takes back what was said of all tilesets.
            let others = element.attributes.iter().filter(|(key, value)| {
                let replaced = attributes.iter().any(|(name, _)| name == key);
                !replaced || (key == "ignores" && tileset.joins && value != "*")
            });
            let others = others.map(|(key, value)| (key.as_str(), Some(value.clone())));
            let tag = tag("Tileset", attributes.clone().into_iter().chain(others), closes);
            replaced(content, element.opening, &tag)
        }
        None => before_end(content, "Data", &format!("  {}\n", tag("Tileset", attributes, true))),
    };
    with_mark(xml, changed)
}

pub fn without_tileset(xml: &str, id: char) -> String {
    let content = without_mark(xml);
    let id = id.to_string();
    match elements(content, "Tileset").into_iter().find(|element| element.get("id") == Some(&id)) {
        Some(element) => with_mark(xml, replaced(content, whole_lines(content, element.whole), "")),
        None => xml.to_string(),
    }
}

/// What a decal does, by its path without `decals/` nor the number of its image.
pub fn decal(xml: &str, path: &str) -> Vec<Property> {
    let found = elements(without_mark(xml), "decal").into_iter().find(|element| is_decal(element, path));
    found.map(|element| element.children).unwrap_or_default()
}

pub fn with_decal(xml: &str, path: &str, properties: &[Property]) -> String {
    let xml = if xml.trim().is_empty() { "<decals>\n</decals>\n" } else { xml };
    let content = without_mark(xml);
    let lines: String = properties.iter().map(|property| format!("    {}\n", property_tag(property))).collect();
    let block = match properties.is_empty() {
        true => String::new(),
        false => format!("  <decal path=\"{}\">\n{lines}  </decal>\n", escape(path)),
    };
    let known = elements(content, "decal").into_iter().find(|element| is_decal(element, path));
    let changed = match known {
        Some(element) => replaced(content, whole_lines(content, element.whole), &block),
        None => before_end(content, "decals", &block),
    };
    with_mark(xml, changed)
}

/// Adds an element at the end of a file, which is made if it is empty.
pub fn with_element(xml: &str, root: &str, element: &str) -> String {
    let empty = format!("<{root}>\n</{root}>\n");
    let xml = if xml.trim().is_empty() { &empty } else { xml };
    with_mark(xml, before_end(without_mark(xml), root, element))
}

fn is_decal(element: &Element, path: &str) -> bool {
    element.get("path").is_some_and(|other| other.replace('\\', "/").eq_ignore_ascii_case(path))
}

fn property_tag(property: &Property) -> String {
    let attributes = property.attributes.iter().map(|(key, value)| (key.as_str(), Some(value.clone())));
    tag(&property.name, attributes, true)
}

fn tag<'a>(name: &str, attributes: impl IntoIterator<Item = (&'a str, Option<String>)>, closes: bool) -> String {
    let mut text = format!("<{name}");
    for (key, value) in attributes {
        if let Some(value) = value {
            text += &format!(" {key}=\"{}\"", escape(&value));
        }
    }
    text + if closes { "/>" } else { ">" }
}

/// Elements with a name, whatever they are in. What is in comments is left out.
fn elements(xml: &str, name: &str) -> Vec<Element> {
    let mut reader = Reader::from_str(xml);
    reader.check_end_names(false);
    let mut found: Vec<Element> = Vec::new();
    let mut open = false;
    loop {
        let start = reader.buffer_position();
        let Ok(event) = reader.read_event() else { break };
        let here = start..reader.buffer_position();
        match &event {
            Event::Eof => break,
            Event::Start(tag) | Event::Empty(tag) if tag.name().as_ref() == name.as_bytes() => {
                open = matches!(event, Event::Start(_));
                let (whole, attributes) = (here.clone(), attributes(tag));
                found.push(Element { opening: here, whole, attributes, children: Vec::new() });
            }
            Event::Start(tag) | Event::Empty(tag) if open => {
                let name = String::from_utf8_lossy(tag.name().as_ref()).into_owned();
                let property = Property { name, attributes: attributes(tag) };
                found.iter_mut().last().into_iter().for_each(|element| element.children.push(property.clone()));
            }
            Event::End(tag) if open && tag.name().as_ref() == name.as_bytes() => {
                open = false;
                found.iter_mut().last().into_iter().for_each(|element| element.whole.end = here.end);
            }
            _ => {}
        }
    }
    found
}

fn attributes(tag: &BytesStart) -> Vec<(String, String)> {
    let read = tag.attributes().flatten().map(|attribute| {
        let value = attribute.unescape_value().unwrap_or(Cow::Borrowed("")).into_owned();
        (String::from_utf8_lossy(attribute.key.as_ref()).into_owned(), value)
    });
    read.collect()
}

/// The lines an element is on, when there is nothing else on them.
fn whole_lines(xml: &str, span: Range<usize>) -> Range<usize> {
    let start = xml[..span.start].rfind('\n').map_or(0, |at| at + 1);
    let end = xml[span.end..].find('\n').map_or(xml.len(), |at| span.end + at + 1);
    let alone = xml[start..span.start].trim().is_empty() && xml[span.end..end].trim().is_empty();
    if alone { start..end } else { span }
}

fn replaced(xml: &str, span: Range<usize>, by: &str) -> String {
    format!("{}{by}{}", &xml[..span.start], &xml[span.end..])
}

fn before_end(xml: &str, root: &str, text: &str) -> String {
    let end = xml.rfind(&format!("</{root}")).unwrap_or(xml.len());
    let start = xml[..end].rfind('\n').map_or(end, |at| at + 1);
    let at = if xml[start..end].trim().is_empty() { start } else { end };
    replaced(xml, at..at, text)
}

fn without_mark(xml: &str) -> &str {
    xml.trim_start_matches(BOM)
}

fn with_mark(before: &str, now: String) -> String {
    if before.starts_with(BOM) { format!("{BOM}{now}") } else { now }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TILES: &str = "\u{feff}<Data>\n  <!-- <Tileset id=\"A\" path=\"no\"/> -->\n  <Tileset id=\"z\" path=\"template\">\n    <set mask=\"center\" tiles=\"0,0\"/>\n  </Tileset>\n  <Tileset id=\"1\" copy=\"z\" path=\"dirt\" ignores=\"g\" debris=\"x\"/>\n</Data>\n";

    fn ice() -> TilesetLine {
        TilesetLine { id: 'A', path: "Night Climb/ice".into(), copy: Some('z'), joins: false, sound: Some(4) }
    }

    #[test]
    fn tilesets_are_added_changed_and_removed_without_touching_the_rest() {
        let added = with_tileset(TILES, &ice());
        let line = "  <Tileset id=\"A\" copy=\"z\" path=\"Night Climb/ice\" ignores=\"*\" sound=\"4\"/>\n</Data>\n";
        assert!(added.ends_with(line) && added.starts_with(&TILES[..TILES.len() - 8]), "{added}");
        assert_eq!(tilesets(&added).len(), 3);
        assert_eq!(tilesets(&added)[2], ice());

        let joined = with_tileset(&added, &TilesetLine { joins: true, sound: None, ..ice() });
        assert!(joined.contains("<Tileset id=\"A\" copy=\"z\" path=\"Night Climb/ice\"/>"), "{joined}");
        assert_eq!(without_tileset(&joined, 'A'), TILES);
    }

    #[test]
    fn what_is_not_known_of_a_tileset_stays() {
        let dirt = tilesets(TILES)[1].clone();
        let changed = with_tileset(TILES, &TilesetLine { sound: Some(3), ..dirt });
        assert!(changed.contains("path=\"dirt\" sound=\"3\" ignores=\"g\" debris=\"x\"/>"), "{changed}");
        let wood = TilesetLine { sound: Some(5), ..tilesets(TILES)[0].clone() };
        let changed = with_tileset(TILES, &wood);
        assert!(changed.contains("<Tileset id=\"z\" path=\"template\" sound=\"5\">\n    <set"), "{changed}");
    }

    #[test]
    fn decals_get_properties() {
        let amount = Property { name: "parallax".into(), attributes: vec![("amount".into(), "0.1".into())] };
        let floaty = Property { name: "floaty".into(), attributes: Vec::new() };
        let first = with_decal("", "Climb/tree", &[amount.clone(), floaty.clone()]);
        let block = "<decals>\n  <decal path=\"Climb/tree\">\n    <parallax amount=\"0.1\"/>\n    <floaty/>\n  </decal>\n</decals>\n";
        assert_eq!(first, block);
        assert_eq!(decal(&first, "climb/Tree"), [amount.clone(), floaty]);

        let both = with_decal(&first, "Climb/a & b", std::slice::from_ref(&amount));
        assert_eq!(decal(&both, "Climb/a & b"), [amount]);
        assert_eq!(with_decal(&both, "Climb/a & b", &[]), first);
        assert_eq!(with_decal(&first, "Climb/tree", &[]), "<decals>\n</decals>\n");
    }
}
