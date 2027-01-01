use eframe::egui::style::{Margin, WidgetVisuals};
use eframe::egui::{
    self, Button, Color32, FontFamily, FontId, Frame, RichText, Rounding, Stroke, TextStyle, Vec2,
};

pub const CANVAS: Color32 = Color32::from_rgb(20, 20, 22);
pub const PANEL: Color32 = Color32::from_rgb(27, 27, 30);
pub const RAISED: Color32 = Color32::from_rgb(40, 40, 44);
pub const HOVERED: Color32 = Color32::from_rgb(50, 50, 55);
pub const HAIRLINE: Color32 = Color32::from_rgb(46, 46, 50);

pub const TEXT: Color32 = Color32::from_rgb(232, 230, 226);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(174, 172, 168);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(138, 136, 133);

/// Madeline's hair: only ever marks the current room.
pub const ACCENT: Color32 = Color32::from_rgb(226, 88, 76);

const CONTROL_ROUNDING: f32 = 6.0;
const WINDOW_ROUNDING: f32 = 12.0;

pub fn apply(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();

    style.text_styles = [
        (TextStyle::Small, 12.0, FontFamily::Proportional),
        (TextStyle::Body, 14.0, FontFamily::Proportional),
        (TextStyle::Button, 14.0, FontFamily::Proportional),
        (TextStyle::Heading, 16.0, FontFamily::Proportional),
        (TextStyle::Monospace, 13.0, FontFamily::Monospace),
    ]
    .into_iter()
    .map(|(name, size, family)| (name, FontId::new(size, family)))
    .collect();

    style.spacing.item_spacing = Vec2::new(8.0, 8.0);
    style.spacing.button_padding = Vec2::new(12.0, 4.0);
    style.spacing.interact_size = Vec2::new(40.0, 28.0);
    // Only tooltips and popups use it, windows come with `window_frame`.
    style.spacing.window_margin = Margin::symmetric(12.0, 8.0);
    style.spacing.combo_height = 320.0;

    let visuals = &mut style.visuals;
    visuals.widgets.noninteractive = widget(PANEL, HAIRLINE, TEXT_SECONDARY);
    visuals.widgets.inactive = widget(RAISED, Color32::TRANSPARENT, TEXT);
    visuals.widgets.hovered = widget(HOVERED, Color32::TRANSPARENT, TEXT);
    visuals.widgets.active = widget(HAIRLINE, Color32::TRANSPARENT, TEXT);
    visuals.widgets.open = widget(HOVERED, Color32::TRANSPARENT, TEXT);
    visuals.selection.bg_fill = HOVERED;
    visuals.selection.stroke = Stroke::new(1.0, TEXT);
    visuals.extreme_bg_color = CANVAS;
    visuals.window_rounding = Rounding::same(WINDOW_ROUNDING);

    ctx.set_style(style);
}

fn widget(fill: Color32, border: Color32, text: Color32) -> WidgetVisuals {
    WidgetVisuals {
        bg_fill: fill,
        bg_stroke: Stroke::new(1.0, border),
        rounding: Rounding::same(CONTROL_ROUNDING),
        fg_stroke: Stroke::new(1.0, text),
        expansion: 0.0,
    }
}

pub fn bar_frame() -> Frame {
    Frame::none().fill(PANEL).inner_margin(Margin::symmetric(12.0, 4.0))
}

pub fn window_frame(ctx: &egui::Context) -> Frame {
    Frame::window(&ctx.style()).inner_margin(Margin::same(20.0))
}

pub fn primary_button(text: &str) -> Button {
    Button::new(RichText::new(text).color(CANVAS)).fill(TEXT)
}

/// `1 test`, `2 tests`.
pub fn counted(count: usize, noun: &str) -> String {
    format!("{count} {noun}{}", if count == 1 { "" } else { "s" })
}
