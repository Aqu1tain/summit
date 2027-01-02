use eframe::egui::{
    self, pos2, vec2, Color32, Context, DragValue, Id, Rect, RichText, Sense, TextEdit, TextStyle, Ui,
};
use serde_json::{json, Value};

use crate::language::{say, t};
use crate::map::room::color_of;
use crate::plugins::{Field, FieldOption};
use crate::ui::theme::{TEXT_MUTED, TEXT_SECONDARY};
use crate::ui::widgets;

const LABEL_WIDTH: f32 = 104.0;
const ROW_HEIGHT: f32 = 28.0;
const LONG_LIST: usize = 12;

/// Numbers that go together, on one line.
const PAIRS: [(&str, &str, &str); 6] = [
    ("x", "y", "Position"),
    ("width", "height", "Size"),
    ("scaleX", "scaleY", "Scale"),
    ("scrollx", "scrolly", "Scroll"),
    ("speedx", "speedy", "Speed"),
    ("cameraOffsetX", "cameraOffsetY", "Camera"),
];

type Change = Option<(String, Value)>;

/// What a setting under the mouse would become, for the map to show it.
#[derive(Debug, Clone, PartialEq)]
pub struct Tried {
    /// The form it is in.
    pub form: String,
    pub key: String,
    pub value: Value,
    /// Name of the setting and of what it would be.
    pub says: String,
}

fn tried_id() -> Id {
    Id::new("setting under the mouse")
}

/// The setting under the mouse since the last time this was asked.
pub fn tried(ctx: &Context) -> Option<Tried> {
    let tried = ctx.data().get_temp::<Tried>(tried_id());
    ctx.data().remove::<Tried>(tried_id());
    tried
}

fn try_out(ui: &Ui, form: &str, field: &Field, value: Value, name: &str) {
    let says = format!("{}: {}", t(&field.label), t(name));
    let tried = Tried { form: form.to_string(), key: field.key.clone(), value, says };
    ui.data().insert_temp(tried_id(), tried);
}

/// Edits the attributes of an object. Returns the one that changed.
pub fn show(ui: &mut Ui, id: &str, fields: &[Field], item: &Value) -> Change {
    let mut change = None;
    let mut rest = fields;
    while let Some((field, after)) = rest.split_first() {
        rest = after;
        let second = after.first().filter(|_| item[&field.key].is_number());
        if let Some((second, label)) = second.and_then(|second| Some((second, pair(field, second)?))) {
            rest = &after[1..];
            change = change.or(pair_row(ui, label, [field, second], item));
            continue;
        }
        let top = ui.cursor().min;
        let new = row(ui, &field.label, &field.help, |ui| {
            input(ui, (id, &field.key), field, &item[&field.key])
        });
        let line = Rect::from_min_size(top, vec2(ui.available_width(), ROW_HEIGHT));
        if let Some(on) = item[&field.key].as_bool().filter(|_| ui.rect_contains_pointer(line)) {
            try_out(ui, id, field, (!on).into(), if on { "off" } else { "on" });
        }
        change = change.or(new.map(|new| (field.key.clone(), new)));
    }
    change
}

/// Whether a setting is easy to grasp: a place, a size, a color or a choice.
pub fn is_plain(field: &Field, item: &Value) -> bool {
    let value = &item[&field.key];
    let placed = PAIRS.iter().any(|(a, b, _)| [*a, *b].contains(&field.key.as_str()));
    placed || value.is_boolean() || field.kind == "color" || field.options.as_ref().is_some_and(|options| !options.is_empty())
}

fn pair(first: &Field, second: &Field) -> Option<&'static str> {
    let (_, _, label) = PAIRS.iter().find(|(a, b, _)| *a == first.key && *b == second.key)?;
    let plain = [first, second].iter().all(|field| field.options.is_none());
    plain.then_some(label)
}

fn pair_row(ui: &mut Ui, label: &str, fields: [&Field; 2], item: &Value) -> Change {
    // What plugins say of X alone would be wrong for both.
    let help = if ["Position", "Size"].contains(&label) { "" } else { &fields[0].help };
    row(ui, label, help, |ui| {
        let width = (ui.available_width() - ui.spacing().item_spacing.x) / 2.0;
        let mut change = None;
        for field in fields {
            let value = &item[&field.key];
            let number = value.as_f64().unwrap_or_default();
            let new = number_input(ui, field, value, number, width);
            change = change.or(new.map(|new| (field.key.clone(), new)));
        }
        change
    })
}

/// A label, and what it names in the width that is left.
pub fn row<R>(ui: &mut Ui, label: &str, help: &str, contents: impl FnOnce(&mut Ui) -> R) -> R {
    let line = ui.horizontal(|ui| {
        let font = TextStyle::Body.resolve(ui.style());
        let text = ui.painter().layout(t(label).to_string(), font, TEXT_SECONDARY, LABEL_WIDTH);
        let size = vec2(LABEL_WIDTH, text.size().y.max(ROW_HEIGHT));
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        let corner = pos2(rect.left(), rect.center().y - text.size().y / 2.0);
        ui.painter().galley(corner.round(), text);
        contents(ui)
    });
    if !help.is_empty() {
        line.response.on_hover_text(t(help));
    }
    line.inner
}

fn input(ui: &mut Ui, id: (&str, &str), field: &Field, value: &Value) -> Option<Value> {
    if let Value::Bool(mut on) = *value {
        return ui.checkbox(&mut on, "").changed().then_some(on.into());
    }
    if let Some(options) = field.options.as_ref().filter(|options| !options.is_empty()) {
        return choice(ui, id, field, options, value);
    }
    if field.kind == "color" {
        return color(ui, value);
    }
    if let Some(number) = value.as_f64() {
        let width = (ui.available_width() - ui.spacing().item_spacing.x) / 2.0;
        return number_input(ui, field, value, number, width);
    }
    text(ui, value)
}

fn number_input(
    ui: &mut Ui,
    field: &Field,
    value: &Value,
    number: f64,
    width: f32,
) -> Option<Value> {
    let whole = field.kind == "integer" || (field.kind.is_empty() && !value.is_f64());
    let range = field.minimum.unwrap_or(f64::MIN)..=field.maximum.unwrap_or(f64::MAX);
    let mut number = number;
    let speed = if whole { 1.0 } else { 0.05 };
    let input = DragValue::new(&mut number).speed(speed).clamp_range(range);
    let input = if whole { input.max_decimals(0) } else { input.max_decimals(3) };
    let changed = ui
        .scope(|ui| {
            ui.spacing_mut().interact_size.x = width;
            ui.add(input).changed()
        })
        .inner;
    if !changed {
        return None;
    }
    Some(if whole { (number.round() as i64).into() } else { json!(number) })
}

fn text(ui: &mut Ui, value: &Value) -> Option<Value> {
    let mut content = if value.is_null() { String::new() } else { plain(value) };
    ui.add(widgets::field(&mut content)).changed().then(|| content.into())
}

fn color(ui: &mut Ui, value: &Value) -> Option<Value> {
    let mut change = None;
    ui.horizontal(|ui| {
        let mut color = color_of(value).unwrap_or(Color32::TRANSPARENT);
        if ui.color_edit_button_srgba(&mut color).changed() {
            change = Some(format!("{:02x}{:02x}{:02x}", color.r(), color.g(), color.b()).into());
        }
        // Maps keep colors made of digits as numbers, without their leading zeros.
        let shown = value.as_i64().map_or_else(|| value.clone(), |digits| format!("{digits:06}").into());
        if let Some(typed) = text(ui, &shown) {
            change = Some(typed);
        }
    });
    change
}

fn choice(
    ui: &mut Ui,
    id: (&str, &str),
    field: &Field,
    options: &[FieldOption],
    value: &Value,
) -> Option<Value> {
    let current = options.iter().find(|option| same(&option.value, value));
    let shown = current.map_or_else(|| plain(value), |option| t(&option.label).to_string());
    let shown = match shown.is_empty() {
        true => RichText::new(t("Not set")).color(TEXT_MUTED),
        false => RichText::new(shown),
    };
    let filter_id = ui.id().with(id).with("filter");
    let mut change = None;

    let width = ui.available_width() - ui.spacing().button_padding.x * 2.0;
    egui::ComboBox::from_id_source(id).width(width).selected_text(shown).show_ui(ui, |ui| {
        let mut filter = ui.data().get_temp::<String>(filter_id).unwrap_or_default();
        if options.len() > LONG_LIST || field.editable {
            ui.add(TextEdit::singleline(&mut filter).hint_text(t("Search")));
            ui.data().insert_temp(filter_id, filter.clone());
        }
        let wanted = filter.to_lowercase();
        let shown = options.iter().filter(|o| t(&o.label).to_lowercase().contains(&wanted));
        for option in shown {
            let label = if option.label.is_empty() { t("Not set") } else { t(&option.label) };
            let line = ui.selectable_label(same(&option.value, value), label);
            if line.hovered() {
                try_out(ui, id.0, field, option.value.clone(), label);
            }
            if line.clicked() {
                change = Some(option.value.clone());
                ui.data().remove::<String>(filter_id);
            }
        }
        if field.editable && !filter.is_empty() {
            let custom = RichText::new(say("Use “{}”", &[&filter])).color(TEXT_MUTED);
            if ui.selectable_label(false, custom).clicked() {
                change = Some(typed_like(value, &filter));
                ui.data().remove::<String>(filter_id);
            }
        }
    });
    change
}

/// Maps store the same number as an integer or not, depending on who wrote them.
fn same(a: &Value, b: &Value) -> bool {
    a == b || a.as_f64().zip(b.as_f64()).is_some_and(|(a, b)| a == b) || plain(a) == plain(b)
}

fn plain(value: &Value) -> String {
    value.as_str().map_or_else(|| value.to_string(), String::from)
}

fn typed_like(value: &Value, text: &str) -> Value {
    if value.is_number() {
        if let Ok(number) = text.parse::<i64>() {
            return number.into();
        }
        if let Ok(number) = text.parse::<f64>() {
            return json!(number);
        }
    }
    text.into()
}

/// A field for data that no plugin describes.
pub fn field(key: &str, label: &str, kind: &str, help: &str, options: &[(&str, Value)]) -> Field {
    Field {
        key: key.into(),
        label: label.into(),
        help: help.into(),
        kind: kind.into(),
        minimum: None,
        maximum: None,
        editable: false,
        options: (!options.is_empty()).then(|| {
            options
                .iter()
                .map(|(label, value)| FieldOption { label: label.to_string(), value: value.clone() })
                .collect()
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_match_across_number_types() {
        assert!(same(&json!(1), &json!(1.0)));
        assert!(same(&json!("3"), &json!(3)));
        assert!(!same(&json!("a"), &json!("b")));
    }

    #[test]
    fn typed_values_keep_their_type() {
        assert_eq!(typed_like(&json!(2), "14"), json!(14));
        assert_eq!(typed_like(&json!("2"), "14"), json!("14"));
    }
}
