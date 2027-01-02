//! In a binary of its own, as the language is the same for the whole program.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use summit::app::CelesteMapEditor;
use summit::language::{self, LANGUAGES};

fn words(id: &str) -> BTreeMap<String, String> {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/lang").join(format!("{id}.txt"));
    let text = fs::read_to_string(file).unwrap();
    text.lines().filter_map(|line| line.split_once(" => ")).map(|(a, b)| (a.to_string(), b.to_string())).collect()
}

fn translated() -> impl Iterator<Item = &'static str> {
    LANGUAGES.iter().map(|language| language.id).filter(|id| *id != "english")
}

fn places(text: &str) -> Vec<&str> {
    let mut found: Vec<&str> =
        ["{}", "{0}", "{1}", "{2}", "{3}"].into_iter().filter(|place| text.contains(place)).collect();
    found.sort_unstable();
    found
}

#[test]
fn every_language_says_everything() {
    let french = words("french");
    for id in translated() {
        let own = words(id);
        let missing: Vec<_> = french.keys().filter(|key| !own.contains_key(*key)).collect();
        let odd: Vec<_> = own.keys().filter(|key| !french.contains_key(*key)).collect();
        assert!(missing.is_empty() && odd.is_empty(), "{id} lacks {missing:?} and alone has {odd:?}");
    }
}

#[test]
fn values_keep_their_place() {
    for id in translated() {
        for (english, own) in words(id) {
            let one = |text: &str| text.split('|').next().unwrap_or_default().to_string();
            assert_eq!(places(&one(&english)), places(&one(&own)), "{id}: {english}");
            assert!(!own.trim().is_empty(), "{id}: {english}");
        }
    }
}

/// Texts written in the code for `t`, `say` and `count` are in the files.
#[test]
fn texts_of_the_code_are_translated() {
    let french = words("french");
    let mut missing = BTreeSet::new();
    let mut folders = vec![Path::new(env!("CARGO_MANIFEST_DIR")).join("src")];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            if path.ends_with("language.rs") {
                continue;
            }
            let code = fs::read_to_string(&path).unwrap();
            let code = code.split("#[cfg(test)]").next().unwrap_or_default();
            for start in ["t(\"", "say(\"", "count(\""] {
                for (at, _) in code.match_indices(start) {
                    if code[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_' || c == '.') {
                        continue;
                    }
                    let text = code[at + start.len()..].split('"').next().unwrap_or_default();
                    if !french.contains_key(text) && text.contains(|c: char| c.is_lowercase()) {
                        missing.insert(text.to_string());
                    }
                }
            }
        }
    }
    // A name given as an example.
    missing.remove("Lou");
    assert!(missing.is_empty(), "{missing:#?}");
}

#[test]
fn passages_are_found_by_either_name() {
    let editor = CelesteMapEditor::default();
    let found = |query: &str| editor.found_blueprints(query).first().map(|&index| editor.plans.library[index].name);
    language::choose("french");
    let gap = language::t("Jump a gap").to_string();
    assert_ne!(gap, "Jump a gap");
    assert_eq!(found(&gap), Some("Jump a gap"));
    assert_eq!(found("Jump a gap"), Some("Jump a gap"));
    assert_eq!(language::with_step("Undo", "Move room"), "Annuler : Déplacer la salle");
    assert_eq!(language::name("Kevin (Horizontal)"), "Kevin (Horizontal)");
    language::choose("russian");
    let rooms = [1, 3, 5, 11, 21].map(|count| language::count("{} room|{} rooms", count));
    assert_eq!(rooms, ["1 комната", "3 комнаты", "5 комнат", "11 комнат", "21 комната"]);
    language::choose("klingon");
    assert_eq!(language::current().id, "english");
}
