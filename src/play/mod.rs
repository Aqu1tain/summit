//! Trying a map in the game, and learning from how it goes.

pub mod profile;
pub mod recording;
pub mod remote;

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::data::assets::config_dir;
use crate::map::document::Document;
use crate::map::file::write_map;
use crate::play::recording::{Recording, Sample};
use crate::play::remote::Remote;

const MOD_NAME: &str = "SummitPlaytest";
const STEAM_APP_ID: &str = "504230";
const EVEREST_FILE: &str = "Celeste.Mod.mm.dll";
const LAUNCH_TIMEOUT: Duration = Duration::from_secs(90);
const SAMPLING: Duration = Duration::from_millis(100);
const MISSES_BEFORE_END: usize = 30;
/// Longer than any loading screen between two rooms or tries.
const AWAY_BEFORE_END: usize = 25;

/// Where to start playing.
#[derive(Debug, Clone)]
pub struct Start {
    pub room: String,
    pub position: Option<(f32, f32)>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Status {
    Launching,
    Playing,
    Failed(String),
    Finished,
}

pub enum Event {
    Status(Status),
    Sample(Sample),
    /// A line the game wrote in its log as an error.
    GameError(String),
}

/// A test going on in the game, followed from a thread of its own.
pub struct Playtest {
    pub status: Status,
    pub recording: Recording,
    pub errors: Vec<String>,
    events: Receiver<Event>,
    stop: Arc<AtomicBool>,
}

impl Playtest {
    /// Puts the map in the game as it is now, saved or not, and starts it if needed.
    pub fn start(
        document: &Document,
        map_name: &str,
        start: Start,
        mods_dir: &Path,
        game: Result<PathBuf, String>,
    ) -> io::Result<Self> {
        let area = deploy(document, map_name, mods_dir)?;
        let (sender, events) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let log = mods_dir.parent().map(|dir| dir.join("log.txt"));
        let follower = Follower {
            remote: Remote::default(),
            area,
            start,
            game,
            log,
            events: sender,
            stop: stop.clone(),
        };
        thread::spawn(move || follower.run());

        let started = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
        Ok(Self {
            status: Status::Launching,
            recording: Recording { map: map_name.to_string(), started, samples: Vec::new() },
            errors: Vec::new(),
            events,
            stop,
        })
    }

    /// Takes in what happened since last time. Returns whether anything did.
    pub fn update(&mut self) -> bool {
        let mut changed = false;
        for event in self.events.try_iter() {
            changed = true;
            match event {
                Event::Status(status) => self.status = status,
                Event::Sample(sample) => self.recording.samples.push(sample),
                Event::GameError(line) => self.errors.push(line),
            }
        }
        changed
    }

    pub fn is_over(&self) -> bool {
        matches!(self.status, Status::Finished | Status::Failed(_))
    }

    pub fn player(&self) -> Option<&Sample> {
        self.recording.samples.last().filter(|_| self.status == Status::Playing)
    }
}

impl Drop for Playtest {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Writes the map in a mod reserved for tests, so that nothing else has to be saved.
pub fn deploy(document: &Document, map_name: &str, mods_dir: &Path) -> io::Result<String> {
    let folder = mods_dir.join(MOD_NAME);
    let maps = folder.join("Maps").join(MOD_NAME);
    let file_name = plain_name(map_name);
    fs::create_dir_all(&maps)?;
    fs::write(folder.join("everest.yaml"), format!("- Name: {MOD_NAME}\n  Version: 1.0.0\n"))?;
    write_map(&document.to_value(), &maps.join(format!("{file_name}.bin")))?;
    Ok(format!("{MOD_NAME}/{file_name}"))
}

/// The console of the game cuts names at spaces and commas.
fn plain_name(name: &str) -> String {
    name.chars().map(|c| if c.is_alphanumeric() || "-_".contains(c) { c } else { '-' }).collect()
}

struct Follower {
    remote: Remote,
    area: String,
    start: Start,
    game: Result<PathBuf, String>,
    log: Option<PathBuf>,
    events: Sender<Event>,
    stop: Arc<AtomicBool>,
}

impl Follower {
    fn run(self) {
        let result = self.launch().and_then(|()| {
            let position = self.start.position;
            self.remote.play(&self.area, &self.start.room, position)
        });
        if let Err(e) = result {
            let _ = self.events.send(Event::Status(Status::Failed(explain(&e))));
            return;
        }
        if self.events.send(Event::Status(Status::Playing)).is_ok() {
            self.follow();
        }
    }

    fn launch(&self) -> io::Result<()> {
        if self.remote.is_up() {
            return Ok(());
        }
        let game = self.game.as_ref().map_err(|reason| io::Error::other(reason.clone()))?;
        let mut process = open_game(game)?;
        let deadline = Instant::now() + LAUNCH_TIMEOUT;
        while !self.remote.is_up() {
            if process.try_wait()?.is_some() {
                return Err(io::Error::other("Celeste closed while starting, see its log.txt"));
            }
            if Instant::now() > deadline || self.is_stopped() {
                return Err(io::Error::other(
                    "Celeste did not answer, see its log.txt",
                ));
            }
            thread::sleep(Duration::from_millis(500));
        }
        Ok(())
    }

    /// Notes where the player is until they leave the map, or the game or the test ends.
    fn follow(&self) {
        let started = Instant::now();
        let mut log = self.log.clone().map(LogReader::at_end);
        let (mut misses, mut away, mut entered) = (0, 0, false);
        while !self.is_stopped() && misses < MISSES_BEFORE_END && away < AWAY_BEFORE_END {
            thread::sleep(SAMPLING);
            for line in log.as_mut().map(LogReader::new_errors).unwrap_or_default() {
                let _ = self.events.send(Event::GameError(line));
            }
            let Ok(session) = self.remote.session() else {
                misses += 1;
                continue;
            };
            misses = 0;
            let Some(session) = session.filter(|session| session.area == self.area) else {
                away += usize::from(entered);
                continue;
            };
            (away, entered) = (0, true);
            let sample = Sample {
                time: started.elapsed().as_secs_f32(),
                room: session.room,
                x: session.x,
                y: session.y,
            };
            if self.events.send(Event::Sample(sample)).is_err() {
                return;
            }
        }
        let _ = self.events.send(Event::Status(Status::Finished));
    }

    fn is_stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }
}

fn explain(error: &io::Error) -> String {
    let text = error.to_string();
    if text.starts_with("Chapter not found") {
        return "Restart Celeste once, it has yet to see the test map".to_string();
    }
    text
}

/// The game with Everest in it, which a game update can leave behind in another folder.
pub fn find_game(content_dir: &Path) -> Result<PathBuf, String> {
    let game_dir = content_dir.parent().unwrap_or(content_dir);
    let modded = ["", "../Resources", "../MacOS"]
        .iter()
        .map(|location| game_dir.join(location))
        .find(|dir| dir.join(EVEREST_FILE).is_file())
        .ok_or("Everest is not installed, add it to Celeste with Olympus")?;
    if !modded.join("Content").is_dir() {
        return Err("A Celeste update broke Everest, install it again once it supports this version".to_string());
    }
    ["Celeste.exe", "Celeste"]
        .iter()
        .map(|name| modded.join(name))
        .find(|path| path.is_file())
        .ok_or_else(|| "Celeste was not found next to Everest".to_string())
}

/// Without its identifier, Steam would start the game again and drop `--debug` on the way.
fn open_game(game: &Path) -> io::Result<Child> {
    let folder = game.parent().unwrap_or(game);
    let profile = config_dir().unwrap_or_default().join("playtest");
    profile::prepare(&profile::player_saves(folder), &profile)?;
    Command::new(game)
        .arg("--debug")
        .env("EVEREST_SAVEPATH", profile)
        .env("SteamAppId", STEAM_APP_ID)
        .env("SteamGameId", STEAM_APP_ID)
        .current_dir(folder)
        .spawn()
}

/// Follows the log of the game from the moment the test starts.
struct LogReader {
    path: PathBuf,
    position: usize,
}

impl LogReader {
    fn at_end(path: PathBuf) -> Self {
        let position = fs::metadata(&path).map_or(0, |m| m.len() as usize);
        Self { path, position }
    }

    fn new_errors(&mut self) -> Vec<String> {
        let length = fs::metadata(&self.path).map_or(0, |m| m.len() as usize);
        if length == self.position {
            return Vec::new();
        }
        let Ok(content) = fs::read(&self.path) else { return Vec::new() };
        let start = if content.len() < self.position { 0 } else { self.position };
        self.position = content.len();
        String::from_utf8_lossy(&content[start..])
            .lines()
            .filter_map(|line| Some(line.split_once("[Error] ")?.1.to_string()))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::file::read_map;

    fn temporary(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("summit-play-{}-{name}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn unsaved_maps_can_be_tested() {
        let mods = temporary("deploy");
        let area = deploy(&Document::empty("x"), "My map", &mods).unwrap();
        assert_eq!(area, "SummitPlaytest/My-map");
        let map = mods.join("SummitPlaytest/Maps/SummitPlaytest/My-map.bin");
        assert_eq!(read_map(&map).unwrap()["__name"], "Map");
        fs::remove_dir_all(mods).unwrap();
    }

    #[test]
    fn only_new_errors_are_read_from_the_log() {
        let folder = temporary("log");
        let path = folder.join("log.txt");
        fs::write(&path, "(1) [Everest] [Error] old\n").unwrap();
        let mut log = LogReader::at_end(path.clone());
        fs::write(&path, "(1) [Everest] [Error] old\n(2) [Everest] [Info] fine\n(3) [Everest] [Error] [map] bad room\n").unwrap();
        assert_eq!(log.new_errors(), ["[map] bad room"]);
        assert!(log.new_errors().is_empty());
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn the_game_is_started_from_where_everest_is() {
        let contents = temporary("find").join("Celeste.app/Contents");
        let content_dir = contents.join("MacOS/Content");
        fs::create_dir_all(&content_dir).unwrap();
        assert!(find_game(&content_dir).unwrap_err().starts_with("Everest is not installed"));

        let resources = contents.join("Resources");
        fs::create_dir_all(&resources).unwrap();
        fs::write(resources.join(EVEREST_FILE), "").unwrap();
        fs::write(resources.join("Celeste"), "").unwrap();
        assert!(find_game(&content_dir).unwrap_err().starts_with("A Celeste update broke Everest"));

        fs::create_dir_all(resources.join("Content")).unwrap();
        assert!(find_game(&content_dir).unwrap().ends_with("Resources/Celeste"));
        fs::remove_dir_all(temporary("find")).unwrap();
    }
}
