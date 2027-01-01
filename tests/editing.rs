use std::path::PathBuf;

use cairn::{encode_map, DecodedElement};
use eframe::egui::{pos2, vec2, Context, Event, PointerButton, Pos2, RawInput, Rect};
use serde_json::json;
use summit::app::{Action, CelesteMapEditor};

struct Session {
    ctx: Context,
    editor: CelesteMapEditor,
    path: PathBuf,
}

impl Session {
    fn start(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("summit-ui-{}-{name}.bin", std::process::id()));
        let map: DecodedElement = serde_json::from_value(json!({
            "__name": "Map", "package": "test",
            "__children": [{ "__name": "levels", "__children": [{
                "__name": "level", "name": "a-00", "x": -960, "y": -184, "width": 320, "height": 184,
                "__children": [{ "__name": "solids", "innerText": "" }],
            }]}],
        }))
        .unwrap();
        encode_map(&map, &path).unwrap();

        let mut session = Self { ctx: Context::default(), editor: CelesteMapEditor::default(), path };
        session.editor.request(Action::Open(session.path.clone()));
        session.frame(vec![]);
        session.frame(vec![]);
        session
    }

    fn frame(&mut self, events: Vec<Event>) -> String {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 800.0))),
            events,
            ..Default::default()
        };
        let editor = &mut self.editor;
        format!("{:?}", self.ctx.run(input, |ctx| editor.show(ctx)).shapes)
    }

    fn click(&mut self, pos: Pos2) -> String {
        for pressed in [true, false] {
            self.frame(vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                },
            ]);
        }
        self.frame(vec![])
    }

    fn is_modified(&self) -> bool {
        self.editor.map.as_ref().unwrap().is_modified()
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

const FILE_MENU: Pos2 = pos2(22.0, 12.0);

#[test]
fn clicking_the_canvas_places_a_tile() {
    let mut session = Session::start("canvas");
    session.click(session.editor.canvas_rect.center());
    assert!(session.is_modified());
}

#[test]
fn using_a_menu_leaves_the_map_alone() {
    let mut session = Session::start("menu");
    assert!(session.click(FILE_MENU).contains("Save as"));
    assert!(!session.is_modified());

    assert!(!session.click(session.editor.canvas_rect.center()).contains("Save as"));
    assert!(!session.is_modified());

    session.click(session.editor.canvas_rect.center());
    assert!(session.is_modified());
}

#[test]
fn opening_another_map_asks_about_unsaved_changes() {
    let mut session = Session::start("unsaved");
    session.click(session.editor.canvas_rect.center());
    session.editor.request(Action::Open("missing.bin".into()));
    assert!(session.editor.pending.is_some());
    session.frame(vec![]);
    session.click(session.editor.canvas_rect.left_top() + vec2(300.0, 300.0));
    assert!(session.editor.pending.is_some());

    session.editor.resume_pending();
    assert!(session.editor.error.is_some());
    assert!(session.is_modified(), "a failed open must keep the current map");
}

#[test]
fn opened_map_is_framed_on_its_first_room() {
    let session = Session::start("frame");
    let room = session.editor.camera.rect_to_screen(session.editor.current_room().unwrap().bounds);
    assert!(session.editor.canvas_rect.contains_rect(room));
}
