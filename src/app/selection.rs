use crate::map::items::Part;

/// Objects being worked on, all in the same room.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Selection {
    pub room: usize,
    pub parts: Vec<Part>,
}

impl Selection {
    pub fn is_empty(&self) -> bool {
        self.parts.is_empty()
    }

    pub fn contains(&self, room: usize, part: Part) -> bool {
        self.room == room && self.parts.contains(&part)
    }

    pub fn clear(&mut self) {
        self.parts.clear();
    }

    pub fn set(&mut self, room: usize, parts: Vec<Part>) {
        *self = Self { room, parts };
    }

    /// Adds the part, or takes it out when it is already there.
    pub fn toggle(&mut self, room: usize, part: Part) {
        if self.room != room {
            self.set(room, vec![part]);
            return;
        }
        match self.parts.iter().position(|p| *p == part) {
            Some(at) => drop(self.parts.remove(at)),
            None => self.parts.push(part),
        }
    }

    /// Whole objects, without the nodes selected on their own.
    pub fn items(&self) -> impl Iterator<Item = crate::map::items::ItemId> + '_ {
        self.parts.iter().filter(|part| part.node.is_none()).map(|part| part.item)
    }
}
