use eframe::egui::{self, Color32, DragValue, RichText, TextEdit, Ui};
use serde_json::{json, Value};

use crate::map::room::parse_color;
use crate::plugins::{Field, FieldOption};
use crate::ui::theme::{TEXT_MUTED, TEXT_SECONDARY};

const LABEL_WIDTH: f32 = 104.0;
const LONG_LIST: usize = 12;

/// Edits the attributes of an object. Returns the one that changed.
pub fn show(ui: &mut Ui, id: &str, fields: &[Field], item: &Value) -> Option<(String, Value)> {
    let mut change = None;
    egui::Grid::new(id).num_columns(2).min_col_width(LABEL_WIDTH).show(ui, |ui| {
        for field in fields {
            let label = ui.add(egui::Label::new(RichText::new(&field.label).color(TEXT_SECONDARY)).wrap(true));
            if !field.help.is_empty() {
                label.on_hover_text(&field.help);
            }
            let value = &item[&field.key];
            if let Some(new) = input(ui, (id, &field.key), field, value) {
                change = Some((field.key.clone(), new));
            }
            ui.end_row();
        }
    });
    change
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
        return number_input(ui, field, value, number);
    }
    text(ui, value)
}

fn number_input(ui: &mut Ui, field: &Field, value: &Value, number: f64) -> Option<Value> {
    let whole = field.kind == "integer" || (field.kind.is_empty() && !value.is_f64());
    let range = field.minimum.unwrap_or(f64::MIN)..=field.maximum.unwrap_or(f64::MAX);
    let mut number = number;
    let speed = if whole { 1.0 } else { 0.05 };
    let input = DragValue::new(&mut number).speed(speed).clamp_range(range);
    let input = if whole { input.max_decimals(0) } else { input.max_decimals(3) };
    if !ui.add(input).changed() {
        return None;
    }
    Some(if whole { (number.round() as i64).into() } else { json!(number) })
}

fn text(ui: &mut Ui, value: &Value) -> Option<Value> {
    let mut content = value.as_str().unwrap_or_default().to_string();
    let input = TextEdit::singleline(&mut content).desired_width(f32::INFINITY);
    ui.add(input).changed().then(|| content.into())
}

fn color(ui: &mut Ui, value: &Value) -> Option<Value> {
    let hex = value.as_str().unwrap_or_default();
    let mut change = None;
    ui.horizontal(|ui| {
        let mut color = parse_color(hex).unwrap_or(Color32::TRANSPARENT);
        if ui.color_edit_button_srgba(&mut color).changed() {
            change = Some(format!("{:02x}{:02x}{:02x}", color.r(), color.g(), color.b()).into());
        }
        if let Some(typed) = text(ui, value) {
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
    let shown = current.map_or_else(|| plain(value), |option| option.label.clone());
    let filter_id = ui.id().with(id).with("filter");
    let mut change = None;

    egui::ComboBox::from_id_source(id).width(144.0).selected_text(shown).show_ui(ui, |ui| {
        let mut filter = ui.data().get_temp::<String>(filter_id).unwrap_or_default();
        if options.len() > LONG_LIST || field.editable {
            ui.add(TextEdit::singleline(&mut filter).hint_text("Search"));
            ui.data().insert_temp(filter_id, filter.clone());
        }
        let wanted = filter.to_lowercase();
        let shown = options.iter().filter(|o| o.label.to_lowercase().contains(&wanted));
        for option in shown {
            if ui.selectable_label(same(&option.value, value), &option.label).clicked() {
                change = Some(option.value.clone());
                ui.data().remove::<String>(filter_id);
            }
        }
        if field.editable && !filter.is_empty() {
            let custom = RichText::new(format!("Use “{filter}”")).color(TEXT_MUTED);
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
