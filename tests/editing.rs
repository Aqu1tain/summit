use std::path::PathBuf;

use cairn::{encode_map, DecodedElement};
use eframe::egui::{
    pos2, vec2, Context, Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect,
};
use serde_json::{json, Value};
use summit::app::catalog::Shape;
use summit::app::layout::{Panel, Side};
use summit::app::workspace::Dialog;
use summit::app::{Action, CelesteMapEditor, Placing};
use summit::config::keybindings::InputBinding;
use summit::map::items::{ItemId, Layer, Part, TileLayer};
use summit::ui::tools::Tool;

struct Session {
    ctx: Context,
    editor: CelesteMapEditor,
    path: PathBuf,
    modifiers: Modifiers,
}

const ORIGIN: Pos2 = pos2(-960.0, -184.0);
const FILE_MENU: Pos2 = pos2(22.0, 16.0);
const REFILL: ItemId = ItemId { layer: Layer::Entities, index: 0 };
const ZIP: ItemId = ItemId { layer: Layer::Entities, index: 1 };

impl Session {
    fn start(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("summit-ui-{}-{name}.bin", std::process::id()));
        let map: DecodedElement = serde_json::from_value(json!({
            "__name": "Map", "package": "test",
            "__children": [{ "__name": "levels", "__children": [{
                "__name": "level", "name": "lvl_a-00", "x": ORIGIN.x as i32, "y": ORIGIN.y as i32,
                "width": 320, "height": 184,
                "__children": [
                    { "__name": "solids", "innerText": "" },
                    { "__name": "entities", "__children": [
                        { "__name": "refill", "id": 1, "x": 40, "y": 40 },
                        { "__name": "zipMover", "id": 2, "x": 80, "y": 80, "width": 32, "height": 32,
                          "__children": [{ "__name": "node", "x": 200, "y": 80 }] },
                    ]},
                ],
            }]}],
        }))
        .unwrap();
        encode_map(&map, &path).unwrap();

        let mut session = Self {
            ctx: Context::default(),
            editor: CelesteMapEditor::default(),
            path,
            modifiers: Modifiers::default(),
        };
        session.editor.request(Action::Open(session.path.clone()));
        session.frame(vec![]);
        session.frame(vec![]);
        session
    }

    fn with_tool(name: &str, tool: Tool) -> Self {
        let mut session = Self::start(name);
        session.editor.tool = tool;
        session
    }

    fn frame(&mut self, events: Vec<Event>) -> String {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1440.0, 900.0))),
            modifiers: self.modifiers,
            events,
            ..Default::default()
        };
        let editor = &mut self.editor;
        format!("{:?}", self.ctx.run(input, |ctx| editor.show(ctx)).shapes)
    }

    fn button(&mut self, pos: Pos2, button: PointerButton, pressed: bool) {
        let modifiers = self.modifiers;
        self.frame(vec![
            Event::PointerMoved(pos),
            Event::PointerButton { pos, button, pressed, modifiers },
        ]);
    }

    fn click(&mut self, pos: Pos2) -> String {
        self.button(pos, PointerButton::Primary, true);
        self.button(pos, PointerButton::Primary, false);
        self.frame(vec![])
    }

    /// Position on screen of a point of the room.
    fn at(&self, x: f32, y: f32) -> Pos2 {
        self.editor.camera.to_screen(ORIGIN + vec2(x, y))
    }

    fn drag_with(&mut self, button: PointerButton, from: (f32, f32), to: (f32, f32)) {
        let (from, to) = (self.at(from.0, from.1), self.at(to.0, to.1));
        self.button(from, button, true);
        self.frame(vec![Event::PointerMoved(from + (to - from) * 0.5)]);
        self.frame(vec![Event::PointerMoved(to)]);
        self.button(to, button, false);
        self.frame(vec![]);
    }

    fn drag(&mut self, from: (f32, f32), to: (f32, f32)) {
        self.drag_with(PointerButton::Primary, from, to);
    }

    fn press(&mut self, key: Key, modifiers: Modifiers) {
        self.modifiers = modifiers;
        self.frame(vec![Event::Key { key, pressed: true, modifiers }]);
        self.frame(vec![Event::Key { key, pressed: false, modifiers }]);
        self.modifiers = Modifiers::default();
    }

    fn undo(&mut self) {
        self.press(Key::Z, Modifiers { command: true, ..Default::default() });
    }

    fn is_modified(&self) -> bool {
        self.editor.map.as_ref().unwrap().is_modified()
    }

    fn item(&self, id: ItemId) -> &Value {
        self.editor.item(0, id).unwrap()
    }

    fn entity_count(&self) -> usize {
        (0..).take_while(|&index| self.editor.item(0, ItemId { index, ..REFILL }).is_some()).count()
    }

    fn tile(&self, x: usize, y: usize) -> char {
        self.editor.map.as_ref().unwrap().rooms[0].tiles(self.editor.tile_layer).get((x, y))
    }

    fn room_count(&self) -> usize {
        self.editor.map.as_ref().unwrap().rooms.len()
    }
}

const COMMAND: Modifiers =
    Modifiers { command: true, alt: false, ctrl: false, shift: false, mac_cmd: false };

impl Drop for Session {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

#[test]
fn a_stroke_paints_without_gaps_and_is_undone_at_once() {
    let mut session = Session::with_tool("stroke", Tool::Brush);
    session.drag((4.0, 4.0), (84.0, 4.0));
    assert!((0..=10).all(|x| session.tile(x, 0) == '3'));
    session.undo();
    assert!((0..=10).all(|x| session.tile(x, 0) == '0'));
    assert!(!session.is_modified());
}

#[test]
fn tools_are_chosen_from_their_icons() {
    let mut session = Session::with_tool("icons", Tool::Select);
    session.click(pos2(234.0, 214.0));
    assert_eq!(session.editor.tool, Tool::Brush);
}

#[test]
fn right_drag_erases_and_rectangles_fill() {
    let mut session = Session::with_tool("rectangle", Tool::Rectangle);
    session.editor.tile_layer = TileLayer::Background;
    session.drag((4.0, 4.0), (28.0, 20.0));
    assert_eq!((session.tile(3, 2), session.tile(4, 2)), ('1', '0'));
    session.drag_with(PointerButton::Secondary, (12.0, 12.0), (20.0, 12.0));
    assert_eq!([session.tile(1, 1), session.tile(2, 1), session.tile(0, 0)], ['0', '0', '1']);
}

#[test]
fn filling_covers_the_connected_area() {
    let mut session = Session::with_tool("fill", Tool::Fill);
    session.click(session.at(100.0, 100.0));
    assert_eq!((session.tile(0, 0), session.tile(39, 22)), ('3', '3'));
}

#[test]
fn objects_move_on_the_grid_with_their_nodes() {
    let mut session = Session::start("move");
    session.drag((90.0, 90.0), (107.0, 90.0));
    assert_eq!(session.item(ZIP)["x"], 96);
    assert_eq!(session.item(ZIP)["__children"][0]["x"], 216);
    session.undo();
    assert_eq!(session.item(ZIP)["x"], 80);
}

#[test]
fn alt_drag_leaves_the_original_behind() {
    let mut session = Session::start("copy");
    session.modifiers.alt = true;
    session.drag((90.0, 90.0), (90.0, 130.0));
    assert_eq!(session.entity_count(), 3);
    assert_eq!(session.item(ZIP)["y"], 80);
    let copy = session.item(ItemId { index: 2, ..ZIP });
    assert_eq!((&copy["y"], &copy["id"]), (&json!(120), &json!(3)));
}

#[test]
fn sides_can_be_dragged_to_resize() {
    let mut session = Session::start("resize");
    session.click(session.at(90.0, 90.0));
    session.drag((111.0, 96.0), (127.0, 96.0));
    assert_eq!(session.item(ZIP)["width"], 48);
    assert_eq!(session.item(ZIP)["x"], 80);
}

#[test]
fn a_change_applies_to_every_selected_object() {
    let mut session = Session::start("lasso");
    session.drag((20.0, 20.0), (120.0, 120.0));
    let whole: Vec<ItemId> = session.editor.selection.items().collect();
    assert_eq!(whole, [REFILL, ZIP]);
    session.editor.set_attribute("flag", json!("on"));
    session.editor.set_attribute("flag", json!("one"));
    assert_eq!(session.item(REFILL)["flag"], "one");
    session.undo();
    assert!(session.item(ZIP)["flag"].is_null(), "typing is a single step");
}

#[test]
fn keys_delete_nudge_and_add_nodes() {
    let mut session = Session::start("keys");
    session.click(session.at(42.0, 42.0));
    session.press(Key::ArrowRight, Modifiers::default());
    assert_eq!(session.item(REFILL)["x"], 48);
    session.press(Key::N, Modifiers::default());
    assert_eq!(session.item(REFILL)["__children"][0]["x"], 64);
    session.click(session.at(50.0, 42.0));
    session.press(Key::Delete, Modifiers::default());
    assert_eq!(session.entity_count(), 1);
}

#[test]
fn placing_sizes_an_object_as_it_is_drawn() {
    let mut session = Session::with_tool("place", Tool::Place);
    session.editor.placing = Some(Placing {
        name: "Dream Block".into(),
        layer: Layer::Entities,
        shape: Shape::Rectangle,
        nodes: 0,
        item: json!({ "__name": "dreamBlock", "width": 8, "height": 8 }),
    });
    session.drag((161.0, 41.0), (190.0, 60.0));
    let placed = session.item(ItemId { index: 2, ..ZIP });
    assert_eq!((&placed["x"], &placed["width"]), (&json!(160), &json!(32)));
    session.undo();
    assert_eq!(session.entity_count(), 2);
}

#[test]
fn rooms_are_drawn_duplicated_and_restored() {
    let mut session = Session::with_tool("rooms", Tool::Rooms);
    session.press(Key::D, Modifiers { command: true, ..Default::default() });
    assert_eq!(session.room_count(), 2);
    let copy = session.editor.current_room().unwrap();
    assert_eq!((copy.name.as_str(), copy.bounds.min.x), ("a-01", ORIGIN.x + 320.0));

    session.press(Key::Delete, Modifiers::default());
    assert_eq!(session.room_count(), 1);
    session.undo();
    assert_eq!(session.room_count(), 2);

    session.editor.camera.zoom_by(0.4, session.editor.canvas_rect.center());
    session.drag((0.0, 220.0), (160.0, 300.0));
    assert_eq!(session.room_count(), 3);
}

#[test]
fn using_a_menu_leaves_the_map_alone() {
    let mut session = Session::with_tool("menu", Tool::Brush);
    assert!(session.click(FILE_MENU).contains("Save as"));
    assert!(!session.is_modified());

    assert!(!session.click(session.editor.canvas_rect.center()).contains("Save as"));
    assert!(!session.is_modified());

    session.click(session.editor.canvas_rect.center());
    assert!(session.is_modified());
}

#[test]
fn opening_another_map_asks_about_unsaved_changes() {
    let mut session = Session::with_tool("unsaved", Tool::Brush);
    session.click(session.editor.canvas_rect.center());
    session.editor.request(Action::Open("missing.bin".into()));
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

#[test]
fn nodes_are_selected_on_their_own() {
    let mut session = Session::start("nodes");
    session.click(session.at(204.0, 84.0));
    assert_eq!(session.editor.selection.parts, [Part { item: ZIP, node: Some(0) }]);
}

#[test]
fn groups_can_be_hidden_and_selected() {
    let mut session = Session::with_tool("groups", Tool::Select);
    session.editor.selection.set(0, vec![Part { item: REFILL, node: None }]);
    session.press(Key::G, COMMAND);
    assert_eq!(session.item(REFILL)["_editorLayer"], 1);

    session.editor.show_group(1, false);
    assert!(session.editor.selection.is_empty());
    session.click(session.at(40.0, 40.0));
    assert!(session.editor.selection.is_empty(), "hidden objects cannot be clicked");

    session.editor.select_group(1);
    assert_eq!(session.editor.selection.parts, [Part { item: REFILL, node: None }]);
    session.press(Key::G, Modifiers { shift: true, ..COMMAND });
    assert!(session.item(REFILL)["_editorLayer"].is_null());
    assert!(session.item(ZIP)["_editorLayer"].is_null());
}

#[test]
fn new_objects_join_the_active_group() {
    let mut session = Session::with_tool("active-group", Tool::Place);
    session.editor.groups.active = Some(4);
    session.editor.placing = Some(Placing {
        name: "Spring".into(),
        layer: Layer::Entities,
        shape: Shape::Point,
        nodes: 0,
        item: json!({ "__name": "spring" }),
    });
    session.click(session.at(120.0, 40.0));
    assert_eq!(session.item(ItemId { index: 2, ..REFILL })["_editorLayer"], 4);
}

#[test]
fn several_rooms_move_and_go_together() {
    let mut session = Session::with_tool("rooms", Tool::Rooms);
    session.editor.add_room(Rect::from_min_size(ORIGIN + vec2(320.0, 0.0), vec2(320.0, 184.0)));
    session.editor.toggle_room(0);
    assert_eq!(session.editor.selected_rooms().len(), 2);

    session.drag((40.0, 120.0), (40.0, 160.0));
    let bounds = |session: &Session, room: usize| session.editor.map.as_ref().unwrap().rooms[room].bounds.min;
    assert_eq!(bounds(&session, 0), ORIGIN + vec2(0.0, 40.0));
    assert_eq!(bounds(&session, 1), ORIGIN + vec2(320.0, 40.0));

    session.press(Key::D, COMMAND);
    assert_eq!(session.room_count(), 4);
    assert_eq!(bounds(&session, 3) - bounds(&session, 2), bounds(&session, 1) - bounds(&session, 0));
    session.press(Key::Delete, Modifiers::default());
    assert_eq!(session.room_count(), 2);
    session.undo();
    assert_eq!(session.room_count(), 4);
}

#[test]
fn ellipses_leave_the_corners_empty() {
    let mut session = Session::with_tool("ellipse", Tool::Ellipse);
    session.drag((84.0, 84.0), (140.0, 140.0));
    let air = summit::data::tile_xml::EMPTY_TILE;
    assert_eq!(session.tile(10, 10), air);
    assert_ne!(session.tile(13, 10), air);
    assert_ne!(session.tile(14, 14), air);
    assert_eq!(session.tile(17, 17), air);
}

#[test]
fn areas_take_tiles_and_objects_along() {
    let mut session = Session::with_tool("area", Tool::Rectangle);
    session.drag((36.0, 36.0), (44.0, 44.0));
    let tile = session.tile(4, 4);
    session.editor.tool = Tool::Area;
    session.drag((33.0, 33.0), (54.0, 54.0));
    session.drag((36.0, 36.0), (68.0, 36.0));
    let air = summit::data::tile_xml::EMPTY_TILE;
    assert_eq!((session.tile(4, 4), session.tile(8, 4)), (air, tile));
    let refill = (0..session.entity_count())
        .map(|index| session.item(ItemId { index, ..REFILL }))
        .find(|item| item["__name"] == "refill");
    assert_eq!(refill.unwrap()["x"], 72);

    session.press(Key::D, COMMAND);
    assert_eq!((session.tile(8, 4), session.tile(11, 4)), (tile, tile));
    session.press(Key::Delete, Modifiers::default());
    assert_eq!(session.tile(11, 4), air);
    (0..4).for_each(|_| session.undo());
    assert!(!session.is_modified());
}

#[test]
fn holding_shift_paints_a_trail_of_objects() {
    let mut session = Session::with_tool("trail", Tool::Place);
    session.editor.placing = Some(Placing {
        name: "Crystal".into(),
        layer: Layer::Entities,
        shape: Shape::Point,
        nodes: 0,
        item: json!({ "__name": "spinner" }),
    });
    session.modifiers = Modifiers { shift: true, ..Default::default() };
    session.drag((120.0, 120.0), (160.0, 120.0));
    session.modifiers = Modifiers::default();
    assert_eq!(session.entity_count(), 2 + 6);
    session.undo();
    assert_eq!(session.entity_count(), 2);
}

#[test]
fn copies_repeat_the_last_distance() {
    let mut session = Session::with_tool("repeat", Tool::Select);
    session.editor.selection.set(0, vec![Part { item: REFILL, node: None }]);
    session.press(Key::D, COMMAND);
    for _ in 0..3 {
        session.press(Key::ArrowRight, Modifiers::default());
    }
    session.press(Key::D, COMMAND);
    let x = |index: usize| session.item(ItemId { index, ..REFILL })["x"].clone();
    assert_eq!((x(0), x(2), x(3)), (json!(40), json!(72), json!(104)));
}

#[test]
fn one_click_replaces_a_tile_in_the_whole_room() {
    let mut session = Session::with_tool("replace", Tool::Rectangle);
    session.drag((4.0, 4.0), (4.0, 4.0));
    session.drag((100.0, 100.0), (100.0, 100.0));
    session.editor.set_tile('9');
    session.editor.tool = Tool::Fill;
    session.modifiers = Modifiers { alt: true, ..Default::default() };
    session.click(session.at(4.0, 4.0));
    assert_eq!((session.tile(0, 0), session.tile(12, 12)), ('9', '9'));
}

#[test]
fn arrows_with_alt_go_to_the_room_beside() {
    let mut session = Session::start("beside");
    session.editor.add_room(Rect::from_min_size(ORIGIN + vec2(0.0, 184.0), vec2(320.0, 184.0)));
    session.editor.add_room(Rect::from_min_size(ORIGIN + vec2(320.0, 0.0), vec2(320.0, 184.0)));
    session.editor.go_to_room(0);
    let alt = Modifiers { alt: true, ..Default::default() };
    session.press(Key::ArrowDown, alt);
    assert_eq!(session.editor.current_room, 1);
    session.press(Key::ArrowUp, alt);
    session.press(Key::ArrowRight, alt);
    assert_eq!(session.editor.current_room, 2);
    session.press(Key::ArrowRight, alt);
    assert_eq!(session.editor.current_room, 2);
}

#[test]
fn undoing_shows_the_room_that_changed() {
    let mut session = Session::with_tool("show", Tool::Select);
    session.editor.add_room(Rect::from_min_size(ORIGIN + vec2(0.0, 184.0), vec2(320.0, 184.0)));
    session.editor.selection.set(0, vec![Part { item: REFILL, node: None }]);
    session.press(Key::ArrowRight, Modifiers::default());
    session.editor.go_to_room(1);
    session.undo();
    assert_eq!(session.editor.current_room, 0);
}

#[test]
fn the_last_tool_comes_back() {
    let mut session = Session::with_tool("last-tool", Tool::Brush);
    session.frame(vec![]);
    session.press(Key::G, Modifiers::default());
    session.press(Key::S, Modifiers::default());
    assert_eq!(session.editor.tool, Tool::Brush);
    session.press(Key::S, Modifiers::default());
    assert_eq!(session.editor.tool, Tool::Fill);
}

#[test]
fn keys_chosen_by_the_user_do_nothing_else() {
    let mut session = Session::with_tool("bound-keys", Tool::Select);
    session.editor.key_bindings.zoom_in = InputBinding::Key(Key::B);
    let zoom = session.editor.camera.zoom();
    session.press(Key::B, Modifiers::default());
    assert_eq!(session.editor.tool, Tool::Select);
    assert!(session.editor.camera.zoom() > zoom);
}

#[test]
fn default_keys_never_do_two_things() {
    let editor = CelesteMapEditor::default();
    for tool in Tool::ALL {
        assert!(!editor.is_bound(tool.key(), Modifiers::default()), "{tool:?}");
    }
}

#[test]
fn every_dialog_shows_and_closes_with_escape() {
    let mut session = Session::with_tool("dialogs", Tool::Select);
    let dialogs: [fn() -> Dialog; 9] = [
        || Dialog::KeyBindings,
        || Dialog::Shortcuts,
        || Dialog::NewProject(Default::default()),
        || Dialog::Palette(Default::default()),
        || Dialog::Versions,
        || Dialog::MapSettings,
        || Dialog::SavePrefab(String::new()),
        || Dialog::PickBackground,
        || Dialog::Transition(None),
    ];
    for dialog in dialogs {
        session.editor.dialog = Some(dialog());
        session.frame(vec![]);
        session.frame(vec![]);
        assert!(session.editor.dialog.is_some());
        session.press(Key::Escape, Modifiers::default());
        assert!(session.editor.dialog.is_none());
    }
}

#[test]
fn leaving_unsaved_work_asks_and_escape_stays() {
    let mut session = Session::with_tool("leaving", Tool::Select);
    session.editor.selection.set(0, vec![Part { item: REFILL, node: None }]);
    session.press(Key::ArrowRight, Modifiers::default());
    session.editor.request(Action::Quit);
    session.frame(vec![]);
    assert!(session.editor.pending.is_some());
    session.press(Key::Escape, Modifiers::default());
    assert!(session.editor.pending.is_none() && session.is_modified());
}

#[test]
fn panels_hide_and_come_back() {
    let mut session = Session::with_tool("panels", Tool::Select);
    session.frame(vec![]);
    let narrow = session.editor.canvas_rect.width();
    session.press(Key::H, Modifiers::default());
    assert!(session.editor.canvas_rect.width() > narrow + 300.0);
    session.press(Key::H, Modifiers::default());
    assert_eq!(session.editor.canvas_rect.width(), narrow);
}

#[test]
fn every_tool_shows_its_panel() {
    for tool in Tool::ALL {
        let mut session = Session::with_tool("every-tool", tool);
        session.editor.selection.set(0, vec![Part { item: REFILL, node: None }]);
        session.frame(vec![]);
        session.frame(vec![]);
        assert_eq!(session.editor.tool, tool);
    }
}

#[test]
fn plus_and_minus_change_the_brush() {
    let mut session = Session::with_tool("brush-size", Tool::Brush);
    for text in ["+", "=", "]", "-"] {
        session.frame(vec![Event::Text(text.to_string())]);
    }
    assert_eq!(session.editor.brush_size, 3);
}

impl Session {
    fn header(&self, panel: Panel) -> Pos2 {
        let docked = self.editor.docks.rect_of(panel);
        let floating = self.editor.layout.floating().into_iter().find(|(other, _)| *other == panel);
        let rect = docked.or(floating.map(|(_, rect)| rect)).unwrap();
        rect.center_top() + vec2(0.0, 14.0)
    }

    fn tab(&self, panel: Panel) -> Pos2 {
        self.editor.docks.tab_of(panel).unwrap().center()
    }

    fn carry(&mut self, from: Pos2, to: Pos2) {
        self.button(from, PointerButton::Primary, true);
        self.frame(vec![Event::PointerMoved(from + (to - from) * 0.5)]);
        self.frame(vec![Event::PointerMoved(to)]);
        self.button(to, PointerButton::Primary, false);
        self.frame(vec![]);
    }
}

#[test]
fn panels_are_carried_by_their_headers() {
    let mut session = Session::with_tool("carry", Tool::Select);
    session.frame(vec![]);
    session.frame(vec![]);
    let map_before = session.editor.map.as_ref().unwrap().document().clone();

    let right = session.editor.docks.rect_of(Panel::Properties).unwrap();
    session.carry(session.header(Panel::Map), right.left_top() + vec2(60.0, 4.0));
    assert_eq!(session.editor.layout.on(Side::Right), [Panel::Map, Panel::Properties, Panel::Objects]);
    assert_eq!(session.editor.layout.on(Side::Left), [Panel::Rooms]);

    let over_map = session.editor.canvas_rect.center();
    session.carry(session.header(Panel::Objects), over_map);
    let floating = session.editor.layout.floating();
    assert_eq!(floating.len(), 1);
    assert!(floating[0].1.contains(over_map));

    session.carry(session.header(Panel::Objects), over_map + vec2(40.0, 30.0));
    assert_eq!(session.editor.layout.floating()[0].1.min, floating[0].1.min + vec2(40.0, 30.0));

    let rooms = session.editor.docks.rect_of(Panel::Rooms).unwrap();
    session.carry(session.header(Panel::Objects), rooms.center_bottom() - vec2(0.0, 4.0));
    assert_eq!(session.editor.layout.on(Side::Left), [Panel::Rooms, Panel::Objects]);
    assert!(session.editor.map.as_ref().unwrap().document().is_same(&map_before));
}

#[test]
fn panels_close_fold_and_come_back() {
    let mut session = Session::with_tool("close", Tool::Select);
    session.frame(vec![]);
    session.frame(vec![]);
    let map = session.editor.docks.rect_of(Panel::Map).unwrap();
    session.click(map.min + vec2(16.0, 14.0));
    assert!(session.editor.layout.group(Panel::Map).folded);
    session.frame(vec![]);
    let map = session.editor.docks.rect_of(Panel::Map).unwrap();
    assert!(map.height() < 30.0);
    session.click(map.right_top() + vec2(-16.0, 14.0));
    assert!(!session.editor.layout.is_open(Panel::Map));
    assert_eq!(session.editor.layout.on(Side::Left), [Panel::Rooms]);
}

#[test]
fn a_side_without_panels_takes_them_back() {
    let mut session = Session::with_tool("empty-side", Tool::Select);
    for panel in [Panel::Rooms, Panel::Map] {
        session.editor.layout.close(panel);
    }
    session.frame(vec![]);
    session.frame(vec![]);
    let edge = session.editor.canvas_rect.left_center() + vec2(10.0, 0.0);
    session.carry(session.header(Panel::Properties), edge);
    assert_eq!(session.editor.layout.on(Side::Left), [Panel::Properties]);
}

#[test]
fn panels_dropped_on_each_other_become_tabs() {
    let mut session = Session::with_tool("tabs", Tool::Select);
    session.frame(vec![]);
    session.frame(vec![]);
    let onto = session.editor.docks.rect_of(Panel::Properties).unwrap().center();
    session.carry(session.tab(Panel::Map), onto);
    let layout = &session.editor.layout;
    assert_eq!(layout.group(Panel::Map).open(), [Panel::Properties, Panel::Map]);
    assert_eq!(layout.on(Side::Right), [Panel::Map, Panel::Objects]);

    session.frame(vec![]);
    session.click(session.tab(Panel::Properties));
    assert_eq!(session.editor.layout.on(Side::Right), [Panel::Properties, Panel::Objects]);

    let over_map = session.editor.canvas_rect.center();
    session.carry(session.tab(Panel::History), over_map);
    assert_eq!(session.editor.layout.floating().len(), 1);
    assert_eq!(session.editor.layout.group(Panel::Objects).open(), [Panel::Objects]);

    session.frame(vec![]);
    session.carry(session.tab(Panel::Rooms), over_map + vec2(0.0, 40.0));
    assert_eq!(session.editor.layout.group(Panel::Rooms).open(), [Panel::History, Panel::Rooms]);
    session.frame(vec![]);
    let bar = session.editor.layout.floating()[0].1.right_top() + vec2(-60.0, 14.0);
    let rest = session.editor.docks.rect_of(Panel::Objects).unwrap();
    session.carry(bar, rest.center_bottom() - vec2(0.0, 6.0));
    assert_eq!(session.editor.layout.on(Side::Right), [Panel::Properties, Panel::Objects, Panel::Rooms]);
    assert!(session.editor.layout.group(Panel::Rooms).has(Panel::History));
}

#[test]
fn a_tab_leaves_its_group_for_the_place_above() {
    let mut session = Session::with_tool("split", Tool::Select);
    session.frame(vec![]);
    session.frame(vec![]);
    let group = session.editor.docks.rect_of(Panel::Objects).unwrap();
    session.carry(session.tab(Panel::History), group.center_top() + vec2(0.0, 6.0));
    let right = session.editor.layout.on(Side::Right);
    assert_eq!(right, [Panel::Properties, Panel::History, Panel::Objects]);
}

#[test]
fn history_goes_to_any_step() {
    let mut session = Session::with_tool("steps", Tool::Select);
    session.editor.selection.set(0, vec![Part { item: REFILL, node: None }]);
    let start = session.item(REFILL)["x"].clone();
    for _ in 0..3 {
        session.press(Key::ArrowRight, Modifiers::default());
        session.press(Key::ArrowDown, Modifiers::default());
    }
    let end = session.item(REFILL).clone();
    let steps = session.editor.map.as_ref().unwrap().history.past().len();
    session.editor.layout.show(Panel::History);
    session.frame(vec![]);
    session.editor.go_to_step(0);
    assert_eq!(session.item(REFILL)["x"], start);
    assert!(!session.is_modified());
    session.editor.go_to_step(steps);
    assert_eq!(session.item(REFILL), &end);
}

#[test]
fn closing_goes_back_to_the_start() {
    let command = Modifiers { command: true, ..Default::default() };
    let mut session = Session::with_tool("close-map", Tool::Select);
    session.editor.selection.set(0, vec![Part { item: REFILL, node: None }]);
    session.press(Key::ArrowRight, Modifiers::default());
    session.press(Key::W, command);
    assert!(session.editor.pending.is_some() && session.editor.map.is_some());
    session.editor.resume_pending();
    session.frame(vec![]);
    session.frame(vec![]);
    assert!(session.editor.map.is_none() && session.editor.selection.is_empty());

    let mut session = Session::with_tool("close-clean", Tool::Place);
    session.press(Key::W, command);
    session.frame(vec![]);
    assert!(session.editor.map.is_none());
}

fn refill_dropped_in_the_next_room(name: &str, always: bool) -> Session {
    let mut session = Session::with_tool(name, Tool::Select);
    session.editor.add_room(Rect::from_min_size(ORIGIN + vec2(320.0, 0.0), vec2(320.0, 184.0)));
    session.editor.tool = Tool::Select;
    session.editor.go_to_room(0);
    session.editor.drops_change_room = always;
    session.frame(vec![]);
    session.editor.show_map_whole();
    session.frame(vec![]);
    let item = session.item(REFILL).clone();
    let at = |key: &str| item[key].as_f64().unwrap() as f32;
    session.editor.selection.set(0, vec![Part { item: REFILL, node: None }]);
    session.drag((at("x"), at("y")), (at("x") + 320.0, at("y")));
    session
}

#[test]
fn objects_dropped_over_another_room_ask_where_they_belong() {
    let mut session = refill_dropped_in_the_next_room("ask-room", false);
    let count = session.entity_count();
    assert_eq!(session.editor.selection.room, 0);
    assert!(session.editor.dropped.is_some());
    let x = session.item(REFILL)["x"].as_i64().unwrap();
    let place = session.editor.selection_rect().unwrap();

    let target = session.editor.room_under_selection().unwrap();
    session.editor.move_to_room(target);
    assert_eq!((session.editor.selection.room, session.editor.current_room), (1, 1));
    assert_eq!(session.entity_count(), count - 1);
    let id = session.editor.selection.parts[0].item;
    assert_eq!(session.editor.item(1, id).unwrap()["x"], x - 320);
    assert_eq!(session.editor.selection_rect().unwrap(), place);
    session.frame(vec![]);
    assert!(session.editor.dropped.is_none());
    session.undo();
    assert_eq!(session.entity_count(), count);
}

#[test]
fn objects_can_always_change_room_when_dropped() {
    let mut session = refill_dropped_in_the_next_room("always-room", true);
    assert_eq!(session.editor.selection.room, 1);
    assert!(session.editor.dropped.is_none());
    let moved = session.entity_count();
    session.undo();
    assert_eq!(session.entity_count(), moved + 1);
    assert!(session.editor.map.as_ref().unwrap().history.undo_label() != Some("Move"));
}

#[test]
fn moving_within_a_room_asks_nothing() {
    let mut session = Session::with_tool("same-room", Tool::Select);
    let item = session.item(REFILL).clone();
    let at = |key: &str| item[key].as_f64().unwrap() as f32;
    session.drag((at("x"), at("y")), (at("x") + 16.0, at("y")));
    assert!(session.editor.dropped.is_none());
}

#[test]
fn what_is_being_placed_can_be_put_back() {
    let mut session = Session::with_tool("put-back", Tool::Place);
    session.editor.placing = Some(Placing {
        name: "Spring".into(),
        layer: Layer::Entities,
        shape: Shape::Point,
        nodes: 0,
        item: json!({ "__name": "spring" }),
    });
    session.press(Key::Escape, Modifiers::default());
    assert!(session.editor.placing.is_none());

    let (count, x) = (session.entity_count(), session.item(REFILL)["x"].as_f64().unwrap() as f32);
    session.click(session.at(160.0, 20.0));
    assert_eq!(session.entity_count(), count);
    let y = session.item(REFILL)["y"].as_f64().unwrap() as f32;
    session.click(session.at(x, y));
    assert_eq!(session.editor.selection.parts, [Part { item: REFILL, node: None }]);
}

#[test]
fn plans_are_drawn_moved_and_built() {
    use summit::map::plans::{cells, plans};
    let mut session = Session::with_tool("plan", Tool::Plan);
    session.drag((84.0, 44.0), (107.0, 60.0));
    let planned = |session: &Session| {
        let plans = plans(session.editor.level(0).unwrap());
        plans.iter().map(cells).map(|cells| (cells.x, cells.y, cells.width, cells.height)).collect::<Vec<_>>()
    };
    assert_eq!(planned(&session), [(10, 5, 4, 3)]);
    assert_eq!(session.tile(10, 5), '0', "planning leaves the room alone");

    session.drag((90.0, 50.0), (106.0, 66.0));
    assert_eq!(planned(&session), [(12, 7, 4, 3)]);
    session.press(Key::ArrowLeft, Modifiers::default());
    assert_eq!(planned(&session), [(11, 7, 4, 3)]);

    session.editor.build_plan();
    assert!(planned(&session).is_empty());
    assert_eq!([session.tile(11, 7), session.tile(14, 9), session.tile(15, 9)], ['3', '3', '0']);
    session.undo();
    assert_eq!((planned(&session), session.tile(11, 7)), (vec![(11, 7, 4, 3)], '0'));

    session.editor.plans.chosen = Some((0, 0));
    session.press(Key::Delete, Modifiers::default());
    assert!(planned(&session).is_empty());
    assert_eq!(session.entity_count(), 2, "objects are not what Delete is about here");
}

#[test]
fn passages_are_placed_with_a_click_and_stay_in_the_file() {
    use summit::map::plans::plans;
    let mut session = Session::with_tool("passage", Tool::Plan);
    let jump = session.editor.plans.library.iter().position(|plan| plan.name == "Jump a gap").unwrap();
    session.editor.hold_blueprint(jump, false);
    session.modifiers = Modifiers::SHIFT;
    session.click(session.at(160.0, 60.0));
    session.modifiers = Modifiers::default();
    session.click(session.at(160.0, 120.0));
    assert!(session.editor.plans.held.is_none(), "without Shift one click is for one plan");
    session.click(session.at(20.0, 20.0));
    assert!(session.editor.plans.chosen.is_none(), "a click beside plans only lets go of them");

    assert!(session.editor.save());
    session.editor.request(Action::Open(session.path.clone()));
    session.frame(vec![]);
    let names = |session: &Session| {
        let plans = plans(session.editor.level(0).unwrap());
        plans.iter().map(|plan| plan["name"].as_str().unwrap().to_string()).collect::<Vec<_>>()
    };
    assert_eq!(names(&session), ["Jump a gap", "Jump a gap"]);
    session.editor.build_all_plans();
    assert!(names(&session).is_empty());
    assert!((0..40).any(|x| session.tile(x, 18) == '3'));
}

#[test]
fn plans_on_top_are_built_over_the_others() {
    let mut session = Session::with_tool("order", Tool::Plan);
    session.editor.plans.sketch = summit::app::plans::Sketch::Note;
    session.drag((4.0, 4.0), (40.0, 20.0));
    session.editor.plans.sketch = summit::app::plans::Sketch::Ground;
    for tile in ['5', '7'] {
        session.editor.set_tile(tile);
        session.editor.sketch_plan(0, summit::map::areas::Cells { x: 20, y: 10, width: 3, height: 1 });
    }
    session.editor.build_all_plans();
    assert_eq!(session.tile(21, 10), '7');
    assert_eq!(summit::map::plans::plans(session.editor.level(0).unwrap()).len(), 1, "notes stay");
}

#[test]
fn the_name_of_a_note_is_typed_at_once() {
    use summit::app::plans::Sketch;
    let mut session = Session::with_tool("note", Tool::Plan);
    session.editor.plans.sketch = Sketch::Note;
    session.drag((84.0, 44.0), (180.0, 90.0));
    session.frame(vec![Event::Text("boss".to_string())]);
    session.frame(vec![Event::Text(" here".to_string())]);
    assert_eq!(session.editor.chosen_plan().unwrap()["name"], "boss here");
    assert_eq!(session.editor.tool, Tool::Plan, "letters go to the note, not to the tools");
    assert!(session.editor.plans_to_build().is_empty());
}

#[test]
fn nothing_is_drawn_over_the_map_unasked() {
    let mut session = Session::start("unasked");
    assert!(!session.editor.view.tests && !session.editor.view.flights);
    session.editor.edit("Spawn", |document| {
        let level = document.level_mut(0).unwrap();
        summit::map::items::add(level, Layer::Entities, json!({ "__name": "player", "x": 100, "y": 100 }))
    });
    let spawn = ItemId { layer: Layer::Entities, index: 2 };
    session.editor.selection.set(0, vec![Part { item: spawn, node: None }]);
    let quiet = session.frame(vec![]);
    assert!(session.editor.selection_throws());
    assert!(quiet.contains("Show where Madeline can go from it"));
    session.editor.view.flights = true;
    assert!(session.frame(vec![]).len() > quiet.len());
}

#[test]
fn results_of_tests_can_be_hidden_from_the_map() {
    let mut session = Session::start("results");
    session.editor.view.tests = true;
    assert!(session.frame(vec![]).contains("No test went through"));
    session.frame(vec![]);
    let canvas = session.editor.canvas_rect;
    for x in (0..40).map(|i| i as f32 * 6.0) {
        session.click(canvas.center_bottom() + vec2(x, -44.0));
    }
    assert!(!session.editor.view.tests);
}

impl Session {
    /// Right clicks a point of the room, then the entry with this label.
    fn choose(&mut self, x: f32, y: f32, label: &str) {
        let at = self.at(x, y);
        self.button(at, PointerButton::Secondary, true);
        self.button(at, PointerButton::Secondary, false);
        let shown = self.frame(vec![]);
        assert!(shown.contains(label), "{label} is not offered");
        let place = self.place_of(label);
        self.click(place);
    }

    /// Where a text is on screen.
    fn place_of(&mut self, label: &str) -> Pos2 {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1440.0, 900.0))),
            ..Default::default()
        };
        let editor = &mut self.editor;
        let shapes = self.ctx.run(input, |ctx| editor.show(ctx)).shapes;
        let found = shapes.into_iter().rev().find_map(|shape| match shape.1 {
            eframe::egui::Shape::Text(text) if text.galley.text() == label => Some(text.pos + text.galley.size() / 2.0),
            _ => None,
        });
        found.unwrap_or_else(|| panic!("{label} is not on screen"))
    }
}

#[test]
fn a_right_click_offers_what_can_be_done() {
    let mut session = Session::with_tool("menu", Tool::Brush);
    session.choose(40.0, 40.0, "Delete");
    assert_eq!((session.entity_count(), session.editor.context.is_some()), (1, false));
    session.undo();

    session.choose(20.0, 100.0, "Add a spawn here");
    let spawn = session.item(ItemId { layer: Layer::Entities, index: 2 });
    assert_eq!((&spawn["__name"], &spawn["x"], &spawn["y"]), (&json!("player"), &json!(20), &json!(104)));

    session.editor.tool = Tool::Brush;
    session.drag((4.0, 140.0), (30.0, 140.0));
    session.choose(12.0, 140.0, "Erase this tile");
    assert_eq!([session.tile(0, 17), session.tile(1, 17), session.tile(2, 17)], ['3', '0', '3']);

    session.choose(100.0, -12.0, "New room here");
    assert_eq!(session.room_count(), 2);
}

#[test]
fn a_menu_closes_without_touching_the_map() {
    let mut session = Session::with_tool("dismissed", Tool::Brush);
    let at = session.at(100.0, 120.0);
    for at in [at, session.at(60.0, 20.0)] {
        session.button(at, PointerButton::Secondary, true);
        session.frame(vec![]);
        session.button(at, PointerButton::Secondary, false);
        assert!(session.editor.context.is_some());
    }
    session.press(Key::Escape, Modifiers::default());
    assert!(session.editor.context.is_none());
    session.button(at, PointerButton::Secondary, true);
    session.button(at, PointerButton::Secondary, false);
    session.click(session.at(8.0, 8.0));
    assert!(session.editor.context.is_none() && !session.is_modified());
}

#[test]
fn a_setting_under_the_mouse_is_shown_on_the_map() {
    let mut session = Session::with_tool("trying", Tool::Rooms);
    let underwater = session.place_of("Underwater");
    assert!(!session.frame(vec![]).contains("Underwater: on"));
    let shown = session.frame(vec![Event::PointerMoved(underwater)]);
    assert!(shown.contains("Underwater: on"));
    assert!(!session.is_modified(), "looking changes nothing");
    let canvas = session.editor.canvas_rect.center();
    session.frame(vec![Event::PointerMoved(canvas)]);
    assert!(!session.frame(vec![]).contains("Underwater: on"));
}

#[test]
fn simple_mode_shows_less_and_more_is_a_click_away() {
    let mut session = Session::with_tool("simple", Tool::Select);
    session.editor.simple = true;
    let shown = session.frame(vec![]);
    assert!(shown.contains("Brush") && !shown.contains("Ellipse"));
    session.press(Key::O, Modifiers::default());
    assert!(session.frame(vec![]).contains("Ellipse"), "a tool in use is always there");
    let more = session.place_of("More");
    session.click(more);
    assert!(!session.editor.simple);
}

#[test]
fn a_first_room_is_made_step_by_step() {
    use summit::app::guide::Step;
    use std::time::Duration;
    let mut session = Session::start("guide");
    session.editor.request(Action::Learn);
    session.frame(vec![]);
    session.frame(vec![]);
    let step = |session: &mut Session| {
        session.frame(vec![]);
        std::thread::sleep(Duration::from_millis(1000));
        session.frame(vec![]);
        session.frame(vec![]);
        session.editor.guide.as_ref().map(|guide| guide.step)
    };
    assert_eq!((session.editor.tool, session.room_count()), (Tool::Rectangle, 1));
    let at = |session: &Session, x: f32, y: f32| session.editor.camera.to_screen(pos2(x, y));
    let (from, to) = (at(&session, 4.0, 150.0), at(&session, 140.0, 180.0));
    session.button(from, PointerButton::Primary, true);
    session.frame(vec![Event::PointerMoved(to)]);
    session.button(to, PointerButton::Primary, false);
    assert_eq!(step(&mut session), Some(Step::Spawn));
    assert_eq!((step(&mut session), session.entity_count()), (Some(Step::Spawn), 0), "nothing was placed yet");

    session.editor.pointer = Some(pos2(20.0, 140.0));
    session.editor.add_spawn_here();
    assert_eq!(step(&mut session), Some(Step::Spikes));
    assert_eq!((session.editor.tool, session.editor.search.as_str()), (Tool::Place, "spikes"));

    for _ in [Step::Spikes, Step::Strawberry, Step::Passage, Step::Play] {
        session.editor.next_step();
    }
    assert!(session.frame(vec![]).contains("Make it my mod"));
    session.editor.keep_first_room();
    assert!(session.editor.guide.is_none());
    assert!(matches!(&session.editor.dialog, Some(Dialog::NewProject(form)) if form.with_map));
}
