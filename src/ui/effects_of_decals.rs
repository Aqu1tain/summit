//! What a decal of the mod does in the game: stand on it, glow, float, follow the camera…

use eframe::egui::{self, RichText, Ui, Vec2};
use serde_json::{json, Value};

use crate::language::t;
use crate::app::CelesteMapEditor;
use crate::data::art_files::Property;
use crate::plugins::Field;
use crate::ui::icons;
use crate::ui::theme::{TEXT, TEXT_MUTED};
use crate::ui::tilesets::{needs_mod, SOUNDS};
use crate::ui::widgets::{icon_button, section};
use crate::ui::form;

struct Effect {
    name: &'static str,
    label: &'static str,
    help: &'static str,
    /// Settings with what they start as, by their label.
    settings: Vec<(&'static str, &'static str, Value)>,
}

/// Those that the game knows, the ones used the most first. Boxes start as large as the image.
fn effects(size: Vec2) -> Vec<Effect> {
    let effect = |name, label, help, settings| Effect { name, label, help, settings };
    let (width, height) = (size.x.round() as i64, size.y.round() as i64);
    let area = || {
        vec![
            ("x", "X", json!(-width / 2)),
            ("y", "Y", json!(-height / 2)),
            ("width", "Width", json!(width)),
            ("height", "Height", json!(height)),
        ]
    };
    let solid = area().into_iter().chain([("index", "Sound", json!(14)), ("safe", "Safe", json!(true))]).collect();
    let offset = || vec![("offsetX", "X", json!(0.0)), ("offsetY", "Y", json!(0.0))];
    let with = |more: Vec<(&'static str, &'static str, Value)>| offset().into_iter().chain(more).collect();
    vec![
        effect("solid", "Solid", "Madeline can stand on it", solid),
        effect("parallax", "Parallax", "Moves with the camera, as if it were far away", vec![("amount", "Amount", json!(0.1))]),
        effect("depth", "Depth", "What it goes behind: lower is closer", vec![("value", "Depth", json!(-10500))]),
        effect("bloom", "Glow", "Spreads light around", with(vec![
            ("alpha", "Strength", json!(1.0)), ("radius", "Radius", json!(16.0)),
        ])),
        effect("light", "Light", "Lights up dark rooms", with(vec![
            ("color", "Color", json!("ffffff")), ("alpha", "Strength", json!(1.0)),
            ("startFade", "Full up to", json!(16)), ("endFade", "None from", json!(48)),
        ])),
        effect("floaty", "Floats", "Goes up and down slowly", Vec::new()),
        effect("banner", "Waves", "Moves like cloth in the wind", vec![
            ("speed", "Speed", json!(2.0)), ("amplitude", "Height", json!(2.0)), ("sliceSize", "Slices", json!(1)),
            ("sliceSinIncrement", "Curve", json!(0.05)), ("easeDown", "From the top", json!(true)),
            ("offset", "Start", json!(0.0)), ("onlyIfWindy", "Only with wind", json!(false)),
        ]),
        effect("animationSpeed", "Speed", "Images per second, when it has several", vec![("value", "Images", json!(12))]),
        effect("randomizeFrame", "Random start", "Does not move at the same time as the others", Vec::new()),
        effect("sound", "Sound", "Plays a sound of the game", vec![("event", "Event", json!("event:/env/local/03_resort/broken_window_small"))]),
        effect("smoke", "Smoke", "Lets smoke out", with(vec![("inbg", "Behind", json!(false))])),
        effect("staticMover", "Moves with blocks", "Follows the block it is on", area()),
        effect("lightOcclude", "Stops light", "Casts a shadow", area().into_iter().chain([("alpha", "Strength", json!(1.0))]).collect()),
        effect("mirror", "Mirror", "Shows a reflection", vec![("keepOffsetsClose", "Close", json!(false))]),
        effect("scared", "Hides", "Plays other images when Madeline is close", vec![
            ("hideRange", "Hides at", json!(32)), ("showRange", "Comes back at", json!(48)),
            ("idleFrames", "Idle images", json!("0")), ("hiddenFrames", "Hidden images", json!("0")),
            ("hideFrames", "Hiding images", json!("0")), ("showFrames", "Showing images", json!("0")),
        ]),
        effect("flagSwap", "Changes with a flag", "Shows another decal once a flag is on", vec![
            ("flag", "Flag", json!("")), ("offPath", "Off", json!("")), ("onPath", "On", json!("")),
        ]),
        effect("coreSwap", "Changes with the core", "Another decal when hot or cold", vec![
            ("hotPath", "Hot", json!("")), ("coldPath", "Cold", json!("")),
        ]),
        effect("scale", "Scale", "Larger than its image", vec![("multiply", "Times", json!(2.0))]),
    ]
}

/// Under the settings of a selected decal.
pub fn show(editor: &mut CelesteMapEditor, ui: &mut Ui, decal: &Value) {
    let texture = decal["texture"].as_str().unwrap_or_default().to_string();
    section(ui, "In the game", true, |ui| {
        if editor.project().is_none() {
            needs_mod(editor, ui, "Changes of decals");
            return;
        }
        let Some(path) = editor.own_decal(&texture) else {
            ui.label(RichText::new(t("Decals of the mod can glow, move or be solid")).color(TEXT_MUTED));
            if ui.button(t("Copy in the mod")).on_hover_text(t("And use the copy here")).clicked() {
                if let Some(name) = editor.copy_decal(&texture) {
                    editor.set_attribute("texture", format!("{name}.png").into());
                }
            }
            return;
        };
        properties(editor, ui, &path, &texture);
    });
}

fn properties(editor: &mut CelesteMapEditor, ui: &mut Ui, path: &str, texture: &str) {
    let before = editor.decal_properties(path);
    let name = texture.trim_end_matches(".png");
    let sprite = editor.assets.as_ref().and_then(|assets| assets.atlas.sprite(&format!("decals/{name}")));
    let effects = effects(sprite.map_or(Vec2::splat(16.0), |sprite| sprite.frame_size));
    let mut now = before.clone();
    let mut removed = None;
    for (index, property) in now.iter_mut().enumerate() {
        let effect = effects.iter().find(|effect| effect.name == property.name);
        ui.horizontal(|ui| {
            let label = effect.map_or(property.name.as_str(), |effect| effect.label);
            let label = ui.label(RichText::new(t(label)).color(TEXT));
            if let Some(effect) = effect {
                label.on_hover_text(t(effect.help));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if icon_button(ui, icons::DELETE, "Remove", "").clicked() {
                    removed = Some(index);
                }
            });
        });
        let (fields, values) = settings(effect, property);
        if let Some((key, value)) = form::show(ui, &format!("{}{index}", property.name), &fields, &values) {
            set(property, &key, &text(&value));
        }
    }
    if let Some(index) = removed {
        now.remove(index);
    }
    egui::ComboBox::from_id_source("effects").width(160.0).selected_text(t("Add…")).show_ui(ui, |ui| {
        for effect in effects.iter().filter(|effect| !before.iter().any(|known| known.name == effect.name)) {
            if ui.selectable_label(false, t(effect.label)).on_hover_text(t(effect.help)).clicked() {
                let start = effect.settings.iter().flat_map(|(key, _, value)| written(key, &text(value)));
                now.push(Property { name: effect.name.to_string(), attributes: start.collect() });
            }
        }
    });
    if ui.button(t("Open image")).on_hover_text(t("Draw over it in any program, the map follows")).clicked() {
        editor.open_image("decals", name);
    }
    if now != before {
        editor.change_decal(path, &now);
    }
}

/// Settings of an effect as they are, those left out being as they start.
fn settings(effect: Option<&Effect>, property: &Property) -> (Vec<Field>, Value) {
    let mut values = json!({});
    let mut fields = Vec::new();
    let known = effect.map(|effect| effect.settings.as_slice()).unwrap_or_default();
    for (key, label, usual) in known {
        let value = property.attributes.iter().find(|(name, _)| name == key || (*key == "multiply" && name == "multiplyX"));
        values[*key] = value.map_or(usual.clone(), |(_, value)| typed(value, usual));
        let kind = match (*key, usual) {
            ("color", _) => "color",
            (_, Value::Bool(_)) => "boolean",
            (_, Value::Number(number)) if number.is_i64() => "integer",
            (_, Value::Number(_)) => "number",
            _ => "string",
        };
        let sounds: Vec<(&str, Value)> = match *key {
            "index" => SOUNDS.iter().map(|(sound, name)| (*name, json!(sound))).collect(),
            _ => Vec::new(),
        };
        fields.push(form::field(key, label, kind, "", &sounds));
    }
    // What another program wrote can be changed too.
    for (key, value) in &property.attributes {
        if !values.as_object().is_some_and(|known| known.contains_key(key)) && !key.starts_with("multiply") {
            values[key] = value.clone().into();
            fields.push(form::field(key, key, "string", "", &[]));
        }
    }
    (fields, values)
}

fn typed(value: &str, usual: &Value) -> Value {
    match usual {
        Value::Bool(_) => value.eq_ignore_ascii_case("true").into(),
        Value::Number(number) if number.is_i64() => value.parse::<f64>().map_or(usual.clone(), |n| json!(n.round() as i64)),
        Value::Number(_) => value.parse::<f64>().map_or(usual.clone(), |number| json!(number)),
        _ => value.into(),
    }
}

fn text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

/// How a setting is written: a single scale stands for both sides.
fn written(key: &str, value: &str) -> Vec<(String, String)> {
    let keys = if key == "multiply" { vec!["multiplyX", "multiplyY"] } else { vec![key] };
    keys.into_iter().map(|key| (key.to_string(), value.to_string())).collect()
}

fn set(property: &mut Property, key: &str, value: &str) {
    for (key, value) in written(key, value) {
        match property.attributes.iter_mut().find(|(name, _)| *name == key) {
            Some((_, old)) => *old = value,
            None => property.attributes.push((key, value)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_are_read_changed_and_written() {
        let effects = effects(Vec2::new(32.0, 16.0));
        let solid = effects.iter().find(|effect| effect.name == "solid").unwrap();
        let mut property = Property {
            name: "solid".into(),
            attributes: vec![("width".into(), "40".into()), ("later".into(), "a".into())],
        };
        let (fields, values) = settings(Some(solid), &property);
        assert_eq!((&values["x"], &values["width"], &values["later"]), (&json!(-16), &json!(40), &json!("a")));
        assert_eq!(fields.len(), 7);
        set(&mut property, "safe", "false");
        assert_eq!(settings(Some(solid), &property).1["safe"], false);
    }

    #[test]
    fn a_scale_is_for_both_sides() {
        let mut property = Property { name: "scale".into(), attributes: Vec::new() };
        set(&mut property, "multiply", "3");
        assert_eq!(property.attributes.len(), 2);
        let effects = effects(Vec2::ZERO);
        let scale = effects.iter().find(|effect| effect.name == "scale");
        let (fields, values) = settings(scale, &property);
        assert_eq!((fields.len(), &values["multiply"]), (1, &json!(3.0)));
    }
}
