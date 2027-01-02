use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// A jump this long between two looks at the player is not a move.
const RESPAWN_JUMP: f32 = 40.0;
const STILL: f32 = 1.5;
const HESITATION: f32 = 1.5;

/// The path of a player through a map, as seen from the outside.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Recording {
    pub map: String,
    /// Seconds since 1970.
    pub started: u64,
    pub samples: Vec<Sample>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Sample {
    /// Seconds since the start.
    pub time: f32,
    pub room: String,
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct RoomReport {
    pub seconds: f32,
    pub visits: usize,
    pub deaths: Vec<[f32; 2]>,
    /// Places where the player stood still for a while.
    pub pauses: Vec<[f32; 2]>,
    /// One path per life.
    pub paths: Vec<Vec<[f32; 2]>>,
}

impl Recording {
    pub fn report(&self) -> BTreeMap<String, RoomReport> {
        let mut rooms: BTreeMap<String, RoomReport> = BTreeMap::new();
        let mut previous: Option<&Sample> = None;
        let mut still_since: Option<&Sample> = None;

        for sample in &self.samples {
            let here = [sample.x, sample.y];
            let room = rooms.entry(sample.room.clone()).or_default();
            let Some(last) = previous.filter(|last| last.room == sample.room) else {
                room.visits += 1;
                room.paths.push(vec![here]);
                still_since = Some(sample);
                previous = Some(sample);
                continue;
            };
            room.seconds += sample.time - last.time;
            let moved = (sample.x - last.x).hypot(sample.y - last.y);
            if moved > RESPAWN_JUMP {
                room.deaths.push([last.x, last.y]);
                room.paths.push(Vec::new());
            }
            if moved > STILL {
                let paused = still_since.filter(|since| last.time - since.time > HESITATION);
                room.pauses.extend(paused.map(|since| [since.x, since.y]));
                still_since = Some(sample);
                if let Some(path) = room.paths.last_mut() {
                    path.push(here);
                }
            }
            previous = Some(sample);
        }
        rooms
    }

    /// Rooms in the order they were first entered.
    pub fn rooms(&self) -> Vec<(String, RoomReport)> {
        let mut reports = self.report();
        let order = self.samples.iter().filter_map(|sample| reports.remove_entry(&sample.room));
        order.collect()
    }

    pub fn save(&self, folder: &Path) -> io::Result<PathBuf> {
        fs::create_dir_all(folder)?;
        let path = folder.join(format!("{}-{}.json", self.map, self.started));
        fs::write(&path, serde_json::to_string(self)?)?;
        Ok(path)
    }

    pub fn open(path: &Path) -> io::Result<Self> {
        Ok(serde_json::from_str(&fs::read_to_string(path)?)?)
    }
}

/// Recordings of a map, latest first.
pub fn list(folder: &Path, map: &str) -> Vec<Recording> {
    let prefix = format!("{map}-");
    let mut found: Vec<Recording> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.file_name().is_some_and(|n| n.to_string_lossy().starts_with(&prefix)))
        .filter_map(|path| Recording::open(&path).ok())
        .filter(|recording| recording.map == map)
        .collect();
    found.sort_by_key(|recording| std::cmp::Reverse(recording.started));
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recording(points: &[(f32, &str, f32, f32)]) -> Recording {
        let samples = points
            .iter()
            .map(|&(time, room, x, y)| Sample { time, room: room.into(), x, y })
            .collect();
        Recording { map: "test".into(), started: 1, samples }
    }

    #[test]
    fn going_back_to_the_spawn_is_a_death() {
        let report = recording(&[
            (0.0, "a", 8.0, 100.0),
            (0.1, "a", 30.0, 100.0),
            (0.2, "a", 60.0, 80.0),
            (0.3, "a", 8.0, 100.0),
            (0.4, "a", 20.0, 100.0),
        ])
        .report();
        assert_eq!(report["a"].deaths, [[60.0, 80.0]]);
        assert_eq!(report["a"].paths.len(), 2);
    }

    #[test]
    fn rooms_come_in_the_order_of_the_visit() {
        let tried = recording(&[(0.0, "b", 1.0, 1.0), (1.0, "a", 1.0, 1.0), (2.0, "b", 1.0, 1.0)]);
        let rooms: Vec<String> = tried.rooms().into_iter().map(|(name, _)| name).collect();
        assert_eq!(rooms, ["b", "a"]);
    }

    #[test]
    fn changing_rooms_is_not_a_death() {
        let report = recording(&[
            (0.0, "a", 310.0, 10.0),
            (0.1, "b", 2.0, 10.0),
            (1.1, "b", 20.0, 10.0),
            (1.2, "a", 318.0, 10.0),
        ])
        .report();
        assert!(report.values().all(|room| room.deaths.is_empty()));
        assert_eq!((report["a"].visits, report["b"].visits), (2, 1));
        assert!((report["b"].seconds - 1.0).abs() < 0.001);
    }

    #[test]
    fn standing_still_marks_a_hesitation() {
        let report = recording(&[
            (0.0, "a", 50.0, 50.0),
            (1.0, "a", 50.0, 50.0),
            (2.0, "a", 50.5, 50.0),
            (2.1, "a", 60.0, 50.0),
        ])
        .report();
        assert_eq!(report["a"].pauses, [[50.0, 50.0]]);
    }

    #[test]
    fn recordings_are_listed_latest_first() {
        let folder = std::env::temp_dir().join(format!("summit-records-{}", std::process::id()));
        let mut first = recording(&[(0.0, "a", 0.0, 0.0)]);
        first.save(&folder).unwrap();
        first.started = 9;
        first.save(&folder).unwrap();
        let times: Vec<u64> = list(&folder, "test").iter().map(|r| r.started).collect();
        assert_eq!(times, [9, 1]);
        fs::remove_dir_all(folder).unwrap();
    }
}
