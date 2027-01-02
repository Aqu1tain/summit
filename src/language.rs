//! What Summit says, in the languages of Celeste. Texts are written in English in the code and
//! looked up in `assets/lang`, one file per language, with lines such as `Undo => Annuler`.

use std::collections::HashMap;
use std::fmt::Display;
use std::sync::atomic::{AtomicUsize, Ordering};

use once_cell::sync::Lazy;

pub struct Language {
    /// What the game calls it in its settings.
    pub id: &'static str,
    pub name: &'static str,
    /// Its name in itself.
    pub own_name: &'static str,
    source: &'static str,
    /// Which form goes with a number, among those separated by bars.
    plural: fn(usize) -> usize,
}

macro_rules! language {
    ($id:literal, $name:literal, $own:literal, $plural:expr) => {
        Language {
            id: $id,
            name: $name,
            own_name: $own,
            source: include_str!(concat!("../assets/lang/", $id, ".txt")),
            plural: $plural,
        }
    };
}

fn two_forms(count: usize) -> usize {
    usize::from(count != 1)
}

/// Nothing is singular too.
fn from_two(count: usize) -> usize {
    usize::from(count > 1)
}

fn slavic(count: usize) -> usize {
    match (count % 10, count % 100) {
        (1, tens) if tens != 11 => 0,
        (2..=4, tens) if !(12..=14).contains(&tens) => 1,
        _ => 2,
    }
}

fn one_form(_: usize) -> usize {
    0
}

pub static LANGUAGES: [Language; 10] = [
    Language { id: "english", name: "English", own_name: "English", source: "", plural: two_forms },
    language!("french", "French", "Français", from_two),
    language!("german", "German", "Deutsch", two_forms),
    language!("italian", "Italian", "Italiano", two_forms),
    language!("spanish", "Spanish", "Español", two_forms),
    language!("brazilian", "Brazilian Portuguese", "Português (Brasil)", from_two),
    language!("russian", "Russian", "Русский", slavic),
    language!("japanese", "Japanese", "日本語", one_form),
    language!("korean", "Korean", "한국어", one_form),
    language!("schinese", "Simplified Chinese", "简体中文", one_form),
];

type Words = HashMap<&'static str, &'static str>;

static WORDS: Lazy<Vec<Words>> = Lazy::new(|| LANGUAGES.iter().map(|language| read(language.source)).collect());
static CURRENT: AtomicUsize = AtomicUsize::new(0);

fn read(source: &'static str) -> Words {
    let lines = source.lines().filter(|line| !line.starts_with("//"));
    lines.filter_map(|line| line.split_once(" => ")).collect()
}

pub fn current() -> &'static Language {
    &LANGUAGES[CURRENT.load(Ordering::Relaxed)]
}

/// Changes the language, to English when there is none by that name.
pub fn choose(id: &str) {
    let index = LANGUAGES.iter().position(|language| language.id == id);
    CURRENT.store(index.unwrap_or_default(), Ordering::Relaxed);
}

/// A text in the chosen language, or as it is when it is not translated.
pub fn t(text: &str) -> &str {
    WORDS[CURRENT.load(Ordering::Relaxed)].get(text).copied().unwrap_or(text)
}

/// Marks a text that is translated later, where it is shown.
pub const fn n(text: &'static str) -> &'static str {
    text
}

/// Fills a text: each `{}` takes the next value, `{0}` and the like take theirs.
pub fn say(text: &str, values: &[&dyn Display]) -> String {
    let (mut said, mut rest, mut next) = (String::new(), t(text), 0);
    while let Some((before, after)) = rest.split_once('{') {
        let Some((place, after)) = after.split_once('}') else { break };
        let index = place.parse().unwrap_or(next);
        next += usize::from(place.is_empty());
        said += before;
        if let Some(value) = values.get(index) {
            said += &value.to_string();
        }
        rest = after;
    }
    said + rest
}

/// A number of things, such as `3 rooms`. Forms are separated by bars, the singular first.
pub fn count(text: &str, count: usize) -> String {
    let forms: Vec<&str> = t(text).split('|').collect();
    let form = forms.get((current().plural)(count)).or(forms.last()).copied().unwrap_or_default();
    form.replace("{}", &count.to_string())
}

/// What would be undone or done again.
pub fn with_step(verb: &str, step: &str) -> String {
    let step = t(step);
    let step = if current().id == "english" { step.to_lowercase() } else { step.to_string() };
    say(&format!("{verb} {{}}"), &[&step])
}

/// A message for the user, such as `Map not saved: no space left`, whose halves may be known apart.
pub fn message(text: &str) -> String {
    let whole = t(text);
    match text.split_once(": ").filter(|_| whole == text) {
        Some((what, why)) => format!("{}: {}", t(what), t(why)),
        None => whole.to_string(),
    }
}

/// The name of an object, such as `Spikes (Up, Default)`, piece by piece.
pub fn name(text: &str) -> String {
    let whole = t(text);
    let Some((base, variant)) = text.split_once(" (").filter(|_| whole == text) else { return whole.to_string() };
    let variant = variant.trim_end_matches(')');
    let parts: Vec<String> = variant
        .split(") (")
        .map(|part| part.split(", ").map(t).collect::<Vec<_>>().join(", "))
        .collect();
    format!("{} ({})", t(base), parts.join(") ("))
}

/// `Œuvre d'été` becomes `OEuvre d'ete`.
pub fn without_accents(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    for c in text.chars() {
        let letters = match c.to_lowercase().next().unwrap_or(c) {
            'à' | 'á' | 'â' | 'ã' | 'ä' => "a",
            'è' | 'é' | 'ê' | 'ë' => "e",
            'ì' | 'í' | 'î' | 'ï' => "i",
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' => "o",
            'ù' | 'ú' | 'û' | 'ü' => "u",
            'ç' => "c",
            'ñ' => "n",
            'œ' => "oe",
            'ß' => "ss",
            'ё' => "е",
            _ => {
                plain.push(c);
                continue;
            }
        };
        plain += &if c.is_uppercase() { letters.to_uppercase() } else { letters.to_string() };
    }
    plain
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_take_the_right_form() {
        let forms = |plural: fn(usize) -> usize| [0, 1, 2, 5, 11, 21, 22].map(plural);
        assert_eq!(forms(two_forms), [1, 0, 1, 1, 1, 1, 1]);
        assert_eq!(forms(from_two), [0, 0, 1, 1, 1, 1, 1]);
        assert_eq!(forms(slavic), [2, 0, 1, 2, 2, 0, 1]);
    }

    #[test]
    fn texts_are_filled_in_any_order() {
        assert_eq!(say("Room {}: {}", &[&"a", &2]), "Room a: 2");
        assert_eq!(say("{1} in {0}", &[&"a", &2]), "2 in a");
        assert_eq!(count("{} room|{} rooms", 1), "1 room");
        assert_eq!(count("{} room|{} rooms", 3), "3 rooms");
    }
}
