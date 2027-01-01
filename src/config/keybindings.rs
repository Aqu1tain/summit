use std::fmt;
use std::fs;
use std::io;
use std::path::PathBuf;

use eframe::egui::{Key, PointerButton};
use serde::{Deserialize, Serialize};

pub const KEYS: [Key; 27] = [
    Key::Space, Key::A, Key::B, Key::C, Key::D, Key::E, Key::F, Key::G, Key::H, Key::I, Key::J,
    Key::K, Key::L, Key::M, Key::N, Key::O, Key::P, Key::Q, Key::R, Key::S, Key::T, Key::U, Key::V,
    Key::W, Key::X, Key::Y, Key::Z,
];
pub const MOUSE_BUTTONS: [PointerButton; 3] =
    [PointerButton::Primary, PointerButton::Secondary, PointerButton::Middle];

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(into = "String", try_from = "String")]
pub enum InputBinding {
    Key(Key),
    MouseButton(PointerButton),
}

impl InputBinding {
    fn all() -> impl Iterator<Item = Self> {
        let buttons = MOUSE_BUTTONS.into_iter().map(Self::MouseButton);
        buttons.chain(KEYS.into_iter().map(Self::Key))
    }
}

impl fmt::Display for InputBinding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Key(key) => write!(f, "{key:?}"),
            Self::MouseButton(PointerButton::Primary) => write!(f, "Left click"),
            Self::MouseButton(PointerButton::Secondary) => write!(f, "Right click"),
            Self::MouseButton(PointerButton::Middle) => write!(f, "Middle click"),
            Self::MouseButton(button) => write!(f, "{button:?}"),
        }
    }
}

impl From<InputBinding> for String {
    fn from(binding: InputBinding) -> Self {
        match binding {
            InputBinding::Key(key) => format!("Key:{key:?}"),
            InputBinding::MouseButton(button) => format!("Mouse:{button:?}"),
        }
    }
}

impl TryFrom<String> for InputBinding {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        Self::all()
            .find(|binding| String::from(*binding) == text)
            .ok_or_else(|| format!("unknown binding {text}"))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct KeyBindings {
    pub pan: InputBinding,
    pub place_block: InputBinding,
    pub remove_block: InputBinding,
    pub zoom_in: InputBinding,
    pub zoom_out: InputBinding,
    pub save: InputBinding,
    pub open: InputBinding,
}

impl Default for KeyBindings {
    fn default() -> Self {
        Self {
            pan: InputBinding::MouseButton(PointerButton::Middle),
            place_block: InputBinding::MouseButton(PointerButton::Primary),
            remove_block: InputBinding::MouseButton(PointerButton::Secondary),
            zoom_in: InputBinding::Key(Key::E),
            zoom_out: InputBinding::Key(Key::Q),
            save: InputBinding::Key(Key::S),
            open: InputBinding::Key(Key::O),
        }
    }
}

impl KeyBindings {
    pub fn load() -> Self {
        config_file()
            .and_then(|path| fs::read_to_string(path).ok())
            .and_then(|json| serde_json::from_str(&json).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> io::Result<()> {
        let path = config_file()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "No config directory"))?;
        fs::write(path, serde_json::to_string_pretty(self)?)
    }
}

fn config_file() -> Option<PathBuf> {
    Some(dirs::config_dir()?.join("summit_editor_keys.json"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_binding_survives_a_restart() {
        for binding in InputBinding::all() {
            let bindings = KeyBindings { pan: binding, ..Default::default() };
            let json = serde_json::to_string(&bindings).unwrap();
            assert_eq!(serde_json::from_str::<KeyBindings>(&json).unwrap(), bindings);
        }
    }

    #[test]
    fn reads_files_from_earlier_versions() {
        let json = r#"{ "pan": "Key:Space", "place_block": "Mouse:Primary" }"#;
        let bindings: KeyBindings = serde_json::from_str(json).unwrap();
        assert_eq!(bindings.pan, InputBinding::Key(Key::Space));
        assert_eq!(bindings.zoom_in, KeyBindings::default().zoom_in);
    }
}
