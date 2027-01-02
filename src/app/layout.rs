//! Where the panels are: on a side of the window, floating over the map or closed.

use eframe::egui::{pos2, vec2, Pos2, Rect, Vec2};

use crate::language::t;
use serde::{Deserialize, Serialize};

const SMALLEST_SHARE: f32 = 0.05;
pub const SMALLEST_FLOATING: Vec2 = Vec2::new(200.0, 120.0);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Panel {
    Rooms,
    Map,
    Properties,
    Objects,
    History,
    Test,
}

impl Panel {
    pub const ALL: [Self; 6] =
        [Self::Rooms, Self::Map, Self::Properties, Self::Objects, Self::History, Self::Test];

    pub fn title(self) -> &'static str {
        match self {
            Self::Rooms => t("Rooms"),
            Self::Map => t("Map"),
            Self::Properties => t("Properties"),
            Self::Objects => t("Objects"),
            Self::History => t("History"),
            Self::Test => t("Last test"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Side {
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Place {
    Side(Side),
    Floating { corner: [f32; 2], size: [f32; 2] },
}

impl Place {
    pub fn floating(rect: Rect) -> Self {
        let size = rect.size().max(SMALLEST_FLOATING);
        Self::Floating { corner: rect.min.into(), size: size.into() }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tab {
    pub panel: Panel,
    /// Closed panels keep their tab, to come back there.
    pub open: bool,
}

/// Panels sharing a place, one in front of the others.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Group {
    pub tabs: Vec<Tab>,
    front: Panel,
    pub place: Place,
    pub folded: bool,
    /// Part of the height of its side, next to those of the other groups.
    pub share: f32,
}

impl Group {
    pub fn has(&self, panel: Panel) -> bool {
        self.tabs.iter().any(|tab| tab.panel == panel)
    }

    pub fn open(&self) -> Vec<Panel> {
        self.tabs.iter().filter(|tab| tab.open).map(|tab| tab.panel).collect()
    }

    /// The panel that is shown, none when all are closed.
    pub fn front(&self) -> Option<Panel> {
        let open = self.open();
        open.contains(&self.front).then_some(self.front).or(open.first().copied())
    }
}

/// What the mouse takes: a panel out of its group, or all of them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Held {
    Panel(Panel),
    Group(Panel),
}

/// Groups of a side come in the order of the list, from top to bottom.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layout {
    groups: Vec<Group>,
    pub widths: [f32; 2],
}

impl Default for Layout {
    fn default() -> Self {
        let group = |panels: &[Panel], side, share| Group {
            // The last test shows itself when there is one.
            tabs: panels.iter().map(|&panel| Tab { panel, open: panel != Panel::Test }).collect(),
            front: panels[0],
            place: Place::Side(side),
            folded: false,
            share,
        };
        let groups = vec![
            group(&[Panel::Rooms], Side::Left, 3.0),
            group(&[Panel::Map], Side::Left, 1.0),
            group(&[Panel::Properties], Side::Right, 2.0),
            group(&[Panel::Objects, Panel::History, Panel::Test], Side::Right, 1.0),
        ];
        Self { groups, widths: [224.0, 320.0] }
    }
}

impl Layout {
    /// A layout read from a file, with every panel once.
    pub fn repaired(mut self) -> Self {
        let mut seen = Vec::new();
        for group in &mut self.groups {
            group.tabs.retain(|tab| {
                let new = !seen.contains(&tab.panel);
                seen.push(tab.panel);
                new
            });
        }
        for mut group in Self::default().groups {
            group.tabs.retain(|tab| !seen.contains(&tab.panel));
            self.groups.push(group);
        }
        self.groups.retain(|group| !group.tabs.is_empty());
        self
    }

    pub fn group(&self, panel: Panel) -> &Group {
        self.groups.iter().find(|group| group.has(panel)).expect("every panel is in a group")
    }

    pub fn group_mut(&mut self, panel: Panel) -> &mut Group {
        self.groups.iter_mut().find(|group| group.has(panel)).expect("every panel is in a group")
    }

    fn tab_mut(&mut self, panel: Panel) -> &mut Tab {
        let tabs = &mut self.group_mut(panel).tabs;
        tabs.iter_mut().find(|tab| tab.panel == panel).expect("the group has the panel")
    }

    pub fn is_open(&self, panel: Panel) -> bool {
        self.group(panel).open().contains(&panel)
    }

    /// Opens the panel if needed, and puts it before the others of its group.
    pub fn show(&mut self, panel: Panel) {
        self.tab_mut(panel).open = true;
        let group = self.group_mut(panel);
        (group.front, group.folded) = (panel, false);
    }

    pub fn close(&mut self, panel: Panel) {
        self.tab_mut(panel).open = false;
    }

    /// Panels in front on a side, from top to bottom.
    pub fn on(&self, side: Side) -> Vec<Panel> {
        let here = self.groups.iter().filter(|group| group.place == Place::Side(side));
        here.filter_map(Group::front).collect()
    }

    pub fn floating(&self) -> Vec<(Panel, Rect)> {
        let floating = self.groups.iter().filter_map(|group| match group.place {
            Place::Floating { corner: [x, y], size: [width, height] } => {
                Some((group.front()?, Rect::from_min_size(pos2(x, y), vec2(width, height))))
            }
            Place::Side(_) => None,
        });
        floating.collect()
    }

    pub fn is_held(&self, held: Held, panel: Panel) -> bool {
        match held {
            Held::Panel(one) => one == panel,
            Held::Group(one) => self.group(one).has(panel),
        }
    }

    /// Takes what is held out of the list, as a group of its own.
    fn take(&mut self, held: Held) -> Group {
        let (Held::Panel(panel) | Held::Group(panel)) = held;
        let at = self.groups.iter().position(|group| group.has(panel)).expect("every panel is in a group");
        if matches!(held, Held::Group(_)) || self.groups[at].tabs.len() == 1 {
            return self.groups.remove(at);
        }
        let group = &mut self.groups[at];
        group.tabs.retain(|tab| tab.panel != panel);
        Group { tabs: vec![Tab { panel, open: true }], front: panel, folded: false, ..group.clone() }
    }

    /// Puts what is held on a side, above the group that is there at `index`.
    pub fn dock(&mut self, held: Held, side: Side, index: usize) {
        // A group can be there without the panel in front of it, when that one is held.
        let groups = self.on(side).into_iter().skip(index).map(|front| &self.group(front).tabs);
        let below = groups.flatten().map(|tab| tab.panel).find(|&panel| !self.is_held(held, panel));
        let mut group = self.take(held);
        let others = self.groups.iter().filter(|other| other.place == Place::Side(side));
        let shares: Vec<f32> = others.map(|other| other.share).collect();
        if group.place != Place::Side(side) && !shares.is_empty() {
            group.share = shares.iter().sum::<f32>() / shares.len() as f32;
        }
        group.place = Place::Side(side);
        let at = below.and_then(|below| self.groups.iter().position(|group| group.has(below)));
        self.groups.insert(at.unwrap_or(self.groups.len()), group);
    }

    pub fn float(&mut self, held: Held, at: Rect) {
        let mut group = self.take(held);
        group.place = Place::floating(at);
        self.groups.push(group);
    }

    /// Adds what is held to the tabs of another panel, and shows it.
    pub fn join(&mut self, held: Held, with: Panel) {
        let (Held::Panel(one) | Held::Group(one)) = held;
        if self.group(one).has(with) {
            return;
        }
        let taken = self.take(held);
        let front = taken.front().unwrap_or(one);
        self.group_mut(with).tabs.extend(taken.tabs);
        self.show(front);
    }

    /// Gives height to one group and takes it from the other, both shares adding up to the same.
    pub fn share(&mut self, above: Panel, below: Panel, by: f32) {
        let (a, b) = (self.group(above).share, self.group(below).share);
        let moved = by.clamp(SMALLEST_SHARE - a, (b - SMALLEST_SHARE).max(SMALLEST_SHARE - a));
        self.group_mut(above).share = a + moved;
        self.group_mut(below).share = b - moved;
    }
}

/// Where a floating panel goes so that its header can always be reached.
pub fn within_reach(corner: Pos2, window: Rect) -> Pos2 {
    const SHOWN: f32 = 80.0;
    let last = window.max - vec2(SHOWN, 32.0);
    pos2(
        corner.x.min(last.x).max(window.min.x - SMALLEST_FLOATING.x + SHOWN),
        corner.y.min(last.y).max(window.min.y),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_move_between_sides() {
        let mut layout = Layout::default();
        layout.dock(Held::Group(Panel::Objects), Side::Left, 1);
        assert_eq!(layout.on(Side::Left), [Panel::Rooms, Panel::Objects, Panel::Map]);
        assert_eq!(layout.on(Side::Right), [Panel::Properties]);
        assert!(layout.group(Panel::Objects).has(Panel::History));
        layout.dock(Held::Panel(Panel::Rooms), Side::Left, 3);
        assert_eq!(layout.on(Side::Left), [Panel::Objects, Panel::Map, Panel::Rooms]);
        layout.dock(Held::Panel(Panel::Map), Side::Left, 1);
        assert_eq!(layout.on(Side::Left), [Panel::Objects, Panel::Map, Panel::Rooms]);
    }

    #[test]
    fn panels_join_and_leave_groups() {
        let mut layout = Layout::default();
        layout.join(Held::Panel(Panel::Map), Panel::Properties);
        assert_eq!(layout.group(Panel::Map).open(), [Panel::Properties, Panel::Map]);
        assert_eq!(layout.on(Side::Right), [Panel::Map, Panel::Objects]);
        assert_eq!(layout.on(Side::Left), [Panel::Rooms]);
        layout.join(Held::Group(Panel::Objects), Panel::Map);
        assert_eq!(layout.group(Panel::Map).open().len(), 4);
        layout.dock(Held::Panel(Panel::Properties), Side::Right, 0);
        assert_eq!(layout.on(Side::Right), [Panel::Properties, Panel::Objects]);
        let before = layout.clone();
        layout.join(Held::Panel(Panel::Map), Panel::History);
        assert_eq!(layout, before);
    }

    #[test]
    fn a_closed_panel_comes_back_to_its_group() {
        let mut layout = Layout::default();
        layout.close(Panel::Objects);
        assert_eq!(layout.on(Side::Right), [Panel::Properties, Panel::History]);
        layout.close(Panel::History);
        assert_eq!(layout.on(Side::Right), [Panel::Properties]);
        layout.show(Panel::Objects);
        assert_eq!(layout.group(Panel::Objects).open(), [Panel::Objects]);
        layout.show(Panel::History);
        assert_eq!(layout.on(Side::Right), [Panel::Properties, Panel::History]);
    }

    #[test]
    fn floating_groups_have_a_smallest_size() {
        let mut layout = Layout::default();
        let small = Rect::from_min_size(pos2(300.0, 200.0), vec2(240.0, 10.0));
        layout.float(Held::Panel(Panel::Map), small);
        let shown = Rect::from_min_size(small.min, vec2(240.0, SMALLEST_FLOATING.y));
        assert_eq!(layout.floating(), [(Panel::Map, shown)]);
        layout.close(Panel::Map);
        assert!(layout.floating().is_empty());
    }

    #[test]
    fn kept_layouts_have_every_panel_once() {
        let mut layout = Layout::default();
        layout.groups.truncate(2);
        layout.groups.push(layout.groups[0].clone());
        let repaired = layout.repaired();
        let tabs = repaired.groups.iter().flat_map(|group| &group.tabs);
        assert_eq!(tabs.map(|tab| tab.panel).collect::<Vec<_>>(), Panel::ALL);
    }

    #[test]
    fn heights_are_traded_without_vanishing() {
        let mut layout = Layout::default();
        layout.share(Panel::Rooms, Panel::Map, 50.0);
        let (rooms, map) = (layout.group(Panel::Rooms).share, layout.group(Panel::Map).share);
        assert!(map > 0.0 && (rooms + map - 4.0).abs() < 0.001);
    }

    #[test]
    fn floating_panels_stay_within_reach() {
        let window = Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 800.0));
        assert_eq!(within_reach(pos2(5000.0, -40.0), window), pos2(1200.0, 0.0));
        assert_eq!(within_reach(pos2(300.0, 200.0), window), pos2(300.0, 200.0));
    }
}
