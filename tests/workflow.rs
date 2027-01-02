use std::path::{Path, PathBuf};
use std::sync::Arc;

use eframe::egui::{pos2, vec2, Rect};
use serde_json::json;
use summit::app::workspace::Dialog;
use summit::app::CelesteMapEditor;
use summit::map::document::Document;
use summit::map::file::{write_map, MapFile};
use summit::map::items::{ItemId, Layer, Part};
use summit::map::problems;
use summit::map::rooms;
use summit::map::styles::{self, Side};

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("summit-flow-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn map(&self, name: &str, document: &Document) -> PathBuf {
        let path = self.0.join(format!("{name}.bin"));
        write_map(&document.to_value(), &path).unwrap();
        path
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn two_rooms() -> Document {
    let mut document = Document::empty("test");
    for (i, name) in ["a-00", "a-01"].iter().enumerate() {
        let corner = pos2(i as f32 * 320.0, 0.0);
        rooms::add(&mut document, name, Rect::from_min_size(corner, vec2(320.0, 184.0)));
    }
    document
}

fn editor_with(path: &Path) -> CelesteMapEditor {
    let mut editor = CelesteMapEditor::default();
    editor.show_map(MapFile::open(path, None).unwrap());
    editor
}

fn entity(index: usize) -> ItemId {
    ItemId { layer: Layer::Entities, index }
}

#[test]
fn every_suggested_fix_solves_its_problem() {
    let folder = Folder::new("fixes");
    let mut document = two_rooms();
    let level = document.level_mut(0).unwrap();
    *level = json!({
        "__name": "level", "name": "lvl_a-01", "x": 0, "y": 0, "width": 320, "height": 184,
        "__children": [{ "__name": "entities", "__children": [
            { "__name": "refill", "id": 3 }, { "__name": "spring", "id": 3 },
        ]}],
    });
    let mut editor = editor_with(&folder.map("broken", &document));
    for _ in 0..5 {
        let document = editor.map.as_ref().unwrap().document();
        let found = problems::find(document, &Default::default(), None);
        let Some(problem) = found.first() else { return };
        editor.fix_problem(problem);
    }
    panic!("problems are left");
}

#[test]
fn a_reference_can_be_copied_from_but_not_changed() {
    let folder = Folder::new("reference");
    let mine = folder.map("mine", &Document::empty("mine"));
    let other = folder.map("other", &two_rooms());
    let mut editor = editor_with(&mine);

    editor.open_reference(&other);
    assert!(editor.read_only());
    assert_eq!(editor.map.as_ref().unwrap().rooms.len(), 2);
    editor.delete_rooms();
    assert_eq!(editor.map.as_ref().unwrap().rooms.len(), 2, "references are left alone");

    editor.restore_room();
    assert!(!editor.read_only());
    let map = editor.map.as_ref().unwrap();
    assert_eq!((map.path.as_path(), map.rooms.len()), (mine.as_path(), 1));
    editor.undo();
    assert!(editor.map.as_ref().unwrap().rooms.is_empty());
}

#[test]
fn a_deleted_room_comes_back_from_an_earlier_version() {
    let folder = Folder::new("versions");
    let path = folder.map("map", &two_rooms());
    let mut editor = editor_with(&path);
    editor.current_room = 1;
    editor.delete_rooms();
    assert_eq!(editor.map.as_ref().unwrap().rooms.len(), 1);

    editor.open_reference(&path);
    editor.current_room = 1;
    editor.restore_room();
    let names: Vec<&str> =
        editor.map.as_ref().unwrap().rooms.iter().map(|room| room.name.as_str()).collect();
    assert_eq!(names, ["a-00", "a-01"]);
}

#[test]
fn work_lost_in_a_crash_is_offered_again() {
    let folder = Folder::new("crash");
    let path = folder.map("map", &two_rooms());
    let config = folder.0.join("config");

    let mut editor = editor_with(&path);
    editor.use_folder(Some(config.clone()));
    editor.delete_rooms();
    editor.keep_up(&Default::default());
    drop(editor);

    let mut editor = CelesteMapEditor::default();
    editor.use_folder(Some(config.clone()));
    let Some(Dialog::Recover(unsaved)) = editor.dialog.take() else { panic!("nothing to recover") };
    editor.recover(&unsaved);
    let map = editor.map.as_ref().unwrap();
    assert_eq!((map.rooms.len(), map.is_modified()), (1, true));
    assert!(editor.save());

    let mut editor = CelesteMapEditor::default();
    editor.use_folder(Some(config));
    assert!(editor.dialog.is_none(), "saved work is not offered");
}

#[test]
fn prefab_copies_are_updated_together() {
    let folder = Folder::new("prefabs");
    let mut editor = editor_with(&folder.map("map", &two_rooms()));
    editor.use_folder(Some(folder.0.join("config")));
    let refill = json!({ "__name": "refill", "x": 40, "y": 40, "twoDash": false });
    editor.add_objects("Add", 0, vec![(Layer::Entities, refill)]);
    editor.save_prefab("refill");
    editor.place_prefab("refill");
    let first = editor.selection.parts[0].item;
    editor.place_prefab("refill");

    editor.set_attribute("twoDash", json!(true));
    editor.update_prefab();
    assert_eq!(editor.item(0, first).unwrap()["twoDash"], true);
    assert_eq!(editor.item(0, entity(1)).unwrap()["twoDash"], false, "the original is no copy");
}

#[test]
fn alike_objects_are_changed_at_once() {
    let folder = Folder::new("alike");
    let mut editor = editor_with(&folder.map("map", &two_rooms()));
    let refill = |x: i32| (Layer::Entities, json!({ "__name": "refill", "x": x, "y": 0 }));
    editor.add_objects("Add", 0, (0..50).map(refill).collect());
    editor.selection.set(0, vec![Part { item: entity(1), node: None }]);
    assert_eq!(editor.select_similar(), 50);
    editor.set_attribute("oneUse", json!(true));
    assert!((1..=50).all(|index| editor.item(0, entity(index)).unwrap()["oneUse"] == true));
    editor.undo();
    assert!(editor.item(0, entity(9)).unwrap()["oneUse"].is_null());
}

#[test]
fn backgrounds_come_from_another_map() {
    let folder = Folder::new("decor");
    let mut source = two_rooms();
    styles::add(&mut source, Side::Background, styles::parallax("bgs/01/bg0"));
    let source = folder.map("source", &source);
    let mut editor = editor_with(&folder.map("map", &two_rooms()));
    let before = editor.map.as_ref().unwrap().document().clone();
    editor.import_background(&source);
    let after = editor.map.as_ref().unwrap().document();
    assert_eq!(styles::list(after, Side::Background).len(), 1);
    assert!(Arc::ptr_eq(&before.levels[0], &after.levels[0]), "rooms are left alone");
}
