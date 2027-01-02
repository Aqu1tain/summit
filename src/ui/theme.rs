use ab_glyph::{Font, FontRef};
use eframe::egui::style::{Margin, WidgetVisuals};
use eframe::egui::{
    self, Button, Color32, FontData, FontDefinitions, FontFamily, FontId, Frame, RichText, Rounding, Stroke, TextStyle, Vec2,
};

pub const CANVAS: Color32 = Color32::from_rgb(20, 20, 22);
pub const PANEL: Color32 = Color32::from_rgb(27, 27, 30);
/// Header of a panel, which can be grabbed.
pub const HEADER: Color32 = Color32::from_rgb(34, 34, 38);
pub const RAISED: Color32 = Color32::from_rgb(40, 40, 44);
pub const HOVERED: Color32 = Color32::from_rgb(50, 50, 55);
pub const HAIRLINE: Color32 = Color32::from_rgb(46, 46, 50);
/// Around what can be typed in, turned on or pressed.
pub const EDGE: Color32 = Color32::from_rgb(64, 64, 70);
const FIELD: Color32 = Color32::from_rgb(18, 18, 20);

pub const TEXT: Color32 = Color32::from_rgb(232, 230, 226);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(174, 172, 168);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(138, 136, 133);

/// Madeline's hair: only ever marks the current room.
pub const ACCENT: Color32 = Color32::from_rgb(226, 88, 76);

const CONTROL_ROUNDING: f32 = 6.0;
const WINDOW_ROUNDING: f32 = 12.0;

/// Where systems keep a font made for interfaces.
const SYSTEM_FONTS: [&str; 2] =
    ["/System/Library/Fonts/HelveticaNeue.ttc", "C:\\Windows\\Fonts\\segoeui.ttf"];

/// Reads like the other apps of the computer, with the font of egui where there is none.
fn use_system_font(ctx: &egui::Context) {
    let read = SYSTEM_FONTS.iter().filter_map(|path| std::fs::read(path).ok());
    let Some(font) = read.into_iter().find(|font| draws_letters(font)) else { return };
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert("system".to_string(), FontData::from_owned(font));
    if let Some(family) = fonts.families.get_mut(&FontFamily::Proportional) {
        family.insert(0, "system".to_string());
    }
    ctx.set_fonts(fonts);
}

/// Some system fonts only have outlines in formats that are not read here.
fn draws_letters(font: &[u8]) -> bool {
    let Ok(font) = FontRef::try_from_slice(font) else { return false };
    ['a', 'Z', '8'].into_iter().all(|letter| font.outline(font.glyph_id(letter)).is_some())
}

pub fn apply(ctx: &egui::Context) {
    use_system_font(ctx);
    let mut style = (*ctx.style()).clone();

    style.text_styles = [
        (TextStyle::Small, 11.0, FontFamily::Proportional),
        (TextStyle::Body, 13.0, FontFamily::Proportional),
        (TextStyle::Button, 13.0, FontFamily::Proportional),
        (TextStyle::Heading, 15.0, FontFamily::Proportional),
        (TextStyle::Monospace, 12.0, FontFamily::Monospace),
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
    style.spacing.scroll_bar_width = 6.0;

    let visuals = &mut style.visuals;
    visuals.widgets.noninteractive = widget(PANEL, HAIRLINE, TEXT_SECONDARY);
    visuals.widgets.inactive = widget(RAISED, EDGE, TEXT);
    visuals.widgets.hovered = widget(HOVERED, TEXT_MUTED, TEXT);
    visuals.widgets.active = widget(HAIRLINE, TEXT_MUTED, TEXT);
    visuals.widgets.open = widget(HOVERED, EDGE, TEXT);
    visuals.selection.bg_fill = HOVERED;
    visuals.selection.stroke = Stroke::new(1.0, TEXT);
    visuals.extreme_bg_color = FIELD;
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
