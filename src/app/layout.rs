//! Where the panels are: on a side of the window, floating over the map or closed.

use eframe::egui::{pos2, vec2, Pos2, Rect, Vec2};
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
}

impl Panel {
    pub const ALL: [Self; 5] =
        [Self::Rooms, Self::Map, Self::Properties, Self::Objects, Self::History];

    pub fn title(self) -> &'static str {
        match self {
            Self::Rooms => "Rooms",
            Self::Map => "Map",
            Self::Properties => "Properties",
            Self::Objects => "Objects",
            Self::History => "History",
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
pub struct Placed {
    pub panel: Panel,
    /// Kept while closed, to come back there.
    pub place: Place,
    pub open: bool,
    pub folded: bool,
    /// Part of the height of its side, next to those of the other panels.
    pub share: f32,
}

/// Panels of a side come in the order of the list, from top to bottom.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layout {
    pub panels: Vec<Placed>,
    pub widths: [f32; 2],
}

impl Default for Layout {
    fn default() -> Self {
        let placed = |panel, side, open, share| {
            Placed { panel, place: Place::Side(side), open, folded: false, share }
        };
        let panels = vec![
            placed(Panel::Rooms, Side::Left, true, 3.0),
            placed(Panel::Map, Side::Left, true, 1.0),
            placed(Panel::Properties, Side::Right, true, 1.0),
            placed(Panel::Objects, Side::Right, true, 1.0),
            placed(Panel::History, Side::Right, false, 0.5),
        ];
        Self { panels, widths: [224.0, 320.0] }
    }
}

impl Layout {
    /// A layout read from a file, with every panel once.
    pub fn repaired(mut self) -> Self {
        let mut seen = Vec::new();
        self.panels.retain(|placed| {
            let new = !seen.contains(&placed.panel);
            seen.push(placed.panel);
            new
        });
        let missing = Self::default().panels.into_iter().filter(|placed| !seen.contains(&placed.panel));
        self.panels.extend(missing);
        self
    }

    pub fn get(&self, panel: Panel) -> &Placed {
        self.panels.iter().find(|placed| placed.panel == panel).expect("every panel is in the layout")
    }

    pub fn get_mut(&mut self, panel: Panel) -> &mut Placed {
        let found = self.panels.iter_mut().find(|placed| placed.panel == panel);
        found.expect("every panel is in the layout")
    }

    /// Open panels of a side, from top to bottom.
    pub fn on(&self, side: Side) -> Vec<Panel> {
        let here = self.panels.iter().filter(|placed| placed.open && placed.place == Place::Side(side));
        here.map(|placed| placed.panel).collect()
    }

    pub fn floating(&self) -> Vec<(Panel, Rect)> {
        let open = self.panels.iter().filter(|placed| placed.open);
        open.filter_map(|placed| match placed.place {
            Place::Floating { corner: [x, y], size: [width, height] } => {
                Some((placed.panel, Rect::from_min_size(pos2(x, y), vec2(width, height))))
            }
            Place::Side(_) => None,
        })
        .collect()
    }

    /// Puts a panel on a side, above the one that is there at `index`.
    pub fn dock(&mut self, panel: Panel, side: Side, index: usize) {
        let below = self.on(side).into_iter().skip(index).find(|other| *other != panel);
        let mut placed = self.get(panel).clone();
        placed.place = Place::Side(side);
        self.panels.retain(|other| other.panel != panel);
        let at = below.and_then(|below| self.panels.iter().position(|other| other.panel == below));
        self.panels.insert(at.unwrap_or(self.panels.len()), placed);
    }

    pub fn float(&mut self, panel: Panel, at: Rect) {
        self.get_mut(panel).place = Place::floating(at);
    }

    /// Gives height to one panel and takes it from the other, both shares adding up to the same.
    pub fn share(&mut self, above: Panel, below: Panel, by: f32) {
        let (a, b) = (self.get(above).share, self.get(below).share);
        let moved = by.clamp(SMALLEST_SHARE - a, (b - SMALLEST_SHARE).max(SMALLEST_SHARE - a));
        self.get_mut(above).share = a + moved;
        self.get_mut(below).share = b - moved;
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
    fn panels_move_between_sides() {
        let mut layout = Layout::default();
        layout.dock(Panel::Objects, Side::Left, 1);
        assert_eq!(layout.on(Side::Left), [Panel::Rooms, Panel::Objects, Panel::Map]);
        assert_eq!(layout.on(Side::Right), [Panel::Properties]);
        layout.dock(Panel::Rooms, Side::Left, 3);
        assert_eq!(layout.on(Side::Left), [Panel::Objects, Panel::Map, Panel::Rooms]);
        layout.dock(Panel::Map, Side::Left, 1);
        assert_eq!(layout.on(Side::Left), [Panel::Objects, Panel::Map, Panel::Rooms]);
    }

    #[test]
    fn a_closed_panel_comes_back_where_it_was() {
        let mut layout = Layout::default();
        layout.float(Panel::Map, Rect::from_min_size(pos2(300.0, 200.0), vec2(240.0, 10.0)));
        layout.get_mut(Panel::Map).open = false;
        assert!(layout.floating().is_empty());
        layout.get_mut(Panel::Map).open = true;
        let back = Rect::from_min_size(pos2(300.0, 200.0), vec2(240.0, SMALLEST_FLOATING.y));
        assert_eq!(layout.floating(), [(Panel::Map, back)]);
    }

    #[test]
    fn kept_layouts_have_every_panel_once() {
        let mut layout = Layout::default();
        layout.panels.truncate(2);
        layout.panels.push(layout.panels[0].clone());
        let repaired = layout.repaired();
        assert_eq!(repaired.panels.len(), Panel::ALL.len());
        Panel::ALL.iter().for_each(|panel| assert_eq!(repaired.get(*panel).panel, *panel));
    }

    #[test]
    fn heights_are_traded_without_vanishing() {
        let mut layout = Layout::default();
        layout.share(Panel::Rooms, Panel::Map, 50.0);
        let (rooms, map) = (layout.get(Panel::Rooms).share, layout.get(Panel::Map).share);
        assert!(map > 0.0 && (rooms + map - 4.0).abs() < 0.001);
    }

    #[test]
    fn floating_panels_stay_within_reach() {
        let window = Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 800.0));
        assert_eq!(within_reach(pos2(5000.0, -40.0), window), pos2(1200.0, 0.0));
        assert_eq!(within_reach(pos2(300.0, 200.0), window), pos2(300.0, 200.0));
    }
}
