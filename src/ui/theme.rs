use ab_glyph::{Font, FontRef};
use eframe::egui::style::{Margin, WidgetVisuals};
use eframe::egui::{
    self, Button, Color32, FontData, FontDefinitions, FontFamily, FontId, Frame, RichText, Rounding, Stroke, TextStyle, Vec2,
};

use crate::language::{self, t};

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

/// Where systems keep a font made for interfaces, and letters that it has to draw.
const SYSTEM_FONTS: (&str, &[&str]) = (
    "aZ8жщ",
    &[
        "/System/Library/Fonts/HelveticaNeue.ttc",
        "C:\\Windows\\Fonts\\segoeui.ttf",
        "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    ],
);
/// The same for the languages with letters of their own.
const OTHER_FONTS: [(&str, &str, &[&str]); 3] = [
    ("japanese", "あ開", &[
        "/System/Library/Fonts/ヒラギノ角ゴシック W3.ttc",
        "C:\\Windows\\Fonts\\YuGothM.ttc",
        "C:\\Windows\\Fonts\\meiryo.ttc",
        "C:\\Windows\\Fonts\\msgothic.ttc",
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
    ]),
    ("korean", "한글", &[
        "/System/Library/Fonts/AppleSDGothicNeo.ttc",
        "C:\\Windows\\Fonts\\malgun.ttf",
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
    ]),
    ("schinese", "开图", &[
        "/System/Library/Fonts/Hiragino Sans GB.ttc",
        "C:\\Windows\\Fonts\\msyh.ttc",
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
    ]),
];

/// The first font there that draws all of these letters. Some only have outlines in formats
/// that are not read here.
fn find_font(letters: &str, paths: &[&str]) -> Option<Vec<u8>> {
    let draws = |data: &Vec<u8>| {
        let Ok(font) = FontRef::try_from_slice(data) else { return false };
        letters.chars().all(|letter| font.outline(font.glyph_id(letter)).is_some())
    };
    paths.iter().filter_map(|path| std::fs::read(path).ok()).find(draws)
}

/// Reads like the other apps of the computer, with what these languages need. Nothing happens
/// when that is already so.
pub fn use_fonts(ctx: &egui::Context, languages: &[&str]) {
    let wanted = languages.join(" ");
    let id = egui::Id::new("languages that can be drawn");
    if ctx.data().get_temp::<String>(id).as_ref() == Some(&wanted) {
        return;
    }
    ctx.data().insert_temp(id, wanted);
    let mut fonts = FontDefinitions::default();
    let others = OTHER_FONTS.iter().filter(|(language, ..)| languages.contains(language));
    let others = others.map(|(language, letters, paths)| (*language, *letters, *paths));
    let (letters, paths) = SYSTEM_FONTS;
    let all = std::iter::once(("system", letters, paths)).chain(others);
    for (place, (name, letters, paths)) in all.enumerate() {
        let Some(font) = find_font(letters, paths) else { continue };
        fonts.font_data.insert(name.to_string(), FontData::from_owned(font));
        for (family, first) in [(FontFamily::Proportional, 0), (FontFamily::Monospace, 1)] {
            if name == "system" && family == FontFamily::Monospace {
                continue;
            }
            let Some(family) = fonts.families.get_mut(&family) else { continue };
            family.insert((first + place).min(family.len()), name.to_string());
        }
    }
    ctx.set_fonts(fonts);
}

pub fn apply(ctx: &egui::Context) {
    use_fonts(ctx, &[]);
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
    Button::new(RichText::new(t(text)).color(CANVAS)).fill(TEXT)
}

/// `1 test`, `2 tests`.
pub fn counted(count: usize, noun: &str) -> String {
    language::count(&format!("{{}} {noun}|{{}} {noun}s"), count)
}
