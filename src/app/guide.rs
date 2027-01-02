//! A first room made step by step in the editor itself.

use std::time::{Duration, Instant};

use eframe::egui::{pos2, Rect};

use crate::language::t;
use crate::app::workspace::{Dialog, NewProject};
use crate::app::CelesteMapEditor;
use crate::data::tile_xml::EMPTY_TILE;
use crate::map::document::{child, child_or_insert, children, children_mut, Document};
use crate::map::file::MapFile;
use crate::map::items::{tiles, Layer, TileLayer};
use crate::map::rooms::{self, SCREEN_SIZE};
use crate::ui::tools::Tool;

const NAME: &str = "First steps";
/// A floor on each side of a gap takes about that many tiles.
const ENOUGH_GROUND: usize = 40;
/// Time to see that a step is done before the next one.
const PAUSE: Duration = Duration::from_millis(900);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Ground,
    Spawn,
    Spikes,
    Strawberry,
    Passage,
    Play,
    End,
}

impl Step {
    pub const ALL: [Self; 7] =
        [Self::Ground, Self::Spawn, Self::Spikes, Self::Strawberry, Self::Passage, Self::Play, Self::End];

    pub fn title(self) -> &'static str {
        match self {
            Self::Ground => t("Draw the ground"),
            Self::Spawn => t("Choose where to start"),
            Self::Spikes => t("Make it dangerous"),
            Self::Strawberry => t("Give a reason to go further"),
            Self::Passage => t("Use a ready made passage"),
            Self::Play => t("Play it"),
            Self::End => t("That is a room"),
        }
    }

    pub fn text(self) -> &'static str {
        match self {
            Self::Ground => t("Drag to draw a floor on the left, then another on the right. Leave a gap to jump over."),
            Self::Spawn => t("Right click just above the floor on the left, then choose Add a spawn here."),
            Self::Spikes => t("Choose Spikes in the list, then drag at the bottom of the gap."),
            Self::Strawberry => t("Choose Strawberry in the list, then click where it is a little hard to reach."),
            Self::Passage => t("Choose a passage in the list, click in the room, then press Build."),
            Self::Play => t("Press Play. Celeste opens on this very room, and comes back here when you leave."),
            Self::End => t("Keep going, or turn it into a mod of your own to add rooms and share it."),
        }
    }

    /// The tool that it is about.
    pub fn tool(self) -> Option<Tool> {
        match self {
            Self::Ground => Some(Tool::Rectangle),
            Self::Spikes | Self::Strawberry => Some(Tool::Place),
            Self::Passage => Some(Tool::Plan),
            Self::Spawn | Self::Play | Self::End => None,
        }
    }

    /// What to look for among the objects to place.
    fn object(self) -> &'static str {
        match self {
            Self::Spikes => t("Spikes"),
            Self::Strawberry => t("Strawberry"),
            _ => "",
        }
    }
}

pub struct Guide {
    pub step: Step,
    /// When what the step asks for was done.
    pub done: Option<Instant>,
}

impl Guide {
    /// The tool to show, as long as the step is not done.
    pub fn points_to(&self) -> Option<Tool> {
        self.step.tool().filter(|_| self.done.is_none())
    }
}

impl CelesteMapEditor {
    /// Opens an empty room to learn in.
    pub fn start_guide(&mut self) {
        let mut document = Document::empty(NAME);
        document.levels.clear();
        rooms::add(&mut document, "a-00", Rect::from_min_size(pos2(0.0, 0.0), SCREEN_SIZE));
        // New rooms come with a spawn, which is for the second step to place.
        if let Some(entities) = document.level_mut(0).map(|level| child_or_insert(level, Layer::Entities.element())) {
            children_mut(entities).clear();
        }
        let folder = self.folder().unwrap_or_else(std::env::temp_dir);
        let path = folder.join(format!("{NAME}.bin"));
        self.show_map(MapFile::new(&path, document, self.assets.as_ref()));
        self.guide = Some(Guide { step: Step::Ground, done: None });
        self.show_step();
    }

    /// Gets ready for what the step asks for.
    pub fn show_step(&mut self) {
        let Some(step) = self.guide.as_ref().map(|guide| guide.step) else { return };
        if let Some(tool) = step.tool() {
            self.tool = tool;
        }
        self.search = step.object().to_string();
        self.library_layer = Layer::Entities;
        self.placing = None;
    }

    pub fn next_step(&mut self) {
        let Some(guide) = &mut self.guide else { return };
        let after = Step::ALL.iter().position(|step| *step == guide.step).and_then(|at| Step::ALL.get(at + 1));
        match after {
            Some(step) => *guide = Guide { step: *step, done: None },
            None => self.guide = None,
        }
        self.show_step();
    }

    /// Goes on by itself once a step is done.
    pub fn follow_guide(&mut self) {
        let Some((step, done)) = self.guide.as_ref().map(|guide| (guide.step, guide.done)) else { return };
        match done {
            Some(since) if since.elapsed() > PAUSE && self.gesture.is_none() => self.next_step(),
            None if self.gesture.is_none() && self.has_done(step) => {
                if let Some(guide) = &mut self.guide {
                    guide.done = Some(Instant::now());
                }
            }
            _ => {}
        }
    }

    fn has_done(&self, step: Step) -> bool {
        let Some(map) = &self.map else { return false };
        let has = |start: &str| {
            let entities = map.rooms.iter().flat_map(|room| children(child(&room.level, Layer::Entities.element())));
            entities.into_iter().any(|entity| entity["__name"].as_str().is_some_and(|name| name.starts_with(start)))
        };
        match step {
            Step::Ground => {
                let drawn = map.rooms.iter().flat_map(|room| tiles(&room.level, TileLayer::Foreground)).flatten();
                drawn.filter(|tile| *tile != EMPTY_TILE).count() >= ENOUGH_GROUND
            }
            Step::Spawn => has("player"),
            Step::Spikes => has("spikes"),
            Step::Strawberry => has("strawberry"),
            Step::Passage => map.history.steps().any(|label| label.starts_with("Build plan")),
            Step::Play => self.playing.test.is_some(),
            Step::End => false,
        }
    }

    pub fn keep_first_room(&mut self) {
        self.guide = None;
        self.dialog = Some(Dialog::NewProject(NewProject { with_map: true, ..Default::default() }));
    }
}
