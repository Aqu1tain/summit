//! Tests run in a profile of their own: the player keeps their settings there,
//! while their saves and their everyday game stay out of reach.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const EVEREST_SETTINGS: &str = "modsettings-Everest.celeste";
/// Without debug mode, Everest does not listen to the editor.
const NEEDED: [(&str, &str); 2] = [("DebugModeInEverest", "true"), ("DebugRCPort", "32270")];

/// Where the game keeps the saves and settings of the player.
pub fn player_saves(game_folder: &Path) -> PathBuf {
    if cfg!(windows) {
        return game_folder.join("Saves");
    }
    dirs::data_dir().unwrap_or_default().join("Celeste/Saves")
}

/// The language that the player chose in the game.
pub fn language(player_saves: &Path) -> Option<String> {
    let settings = fs::read_to_string(player_saves.join("settings.celeste")).ok()?;
    let (_, after) = settings.split_once("<Language>")?;
    Some(after.split_once("</Language>")?.0.trim().to_lowercase())
}

/// Brings the settings of the player in the profile, with debug mode on.
pub fn prepare(player_saves: &Path, profile: &Path) -> io::Result<()> {
    let saves = profile.join("Saves");
    fs::create_dir_all(&saves)?;
    for entry in fs::read_dir(player_saves).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == "settings.celeste" || name.starts_with("modsettings-") {
            fs::write(saves.join(&name), fs::read(entry.path())?)?;
        }
    }
    let path = saves.join(EVEREST_SETTINGS);
    let settings = fs::read_to_string(&path).unwrap_or_default();
    fs::write(path, with_debug_mode(&settings))
}

fn with_debug_mode(settings: &str) -> String {
    let replaced = |line: &str| NEEDED.iter().any(|(key, _)| line.starts_with(&format!("{key}:")));
    let needed = NEEDED.iter().map(|(key, value)| format!("{key}: {value}"));
    let kept = settings.lines().filter(|line| !replaced(line)).map(String::from);
    needed.chain(kept).map(|line| line + "\n").collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_follow_the_player_but_saves_do_not() {
        let folder = std::env::temp_dir().join(format!("summit-profile-{}", std::process::id()));
        let (player, profile) = (folder.join("player"), folder.join("profile"));
        fs::create_dir_all(&player).unwrap();
        let everest = "LaunchWithoutIntro: true\nDebugModeInEverest: false\nDebugRCPort: 0\n";
        fs::write(player.join(EVEREST_SETTINGS), everest).unwrap();
        fs::write(player.join("settings.celeste"), "keys").unwrap();
        fs::write(player.join("0.celeste"), "save").unwrap();

        prepare(&player, &profile).unwrap();

        let saves = profile.join("Saves");
        assert_eq!(fs::read_to_string(saves.join("settings.celeste")).unwrap(), "keys");
        assert!(!saves.join("0.celeste").exists());
        assert_eq!(
            fs::read_to_string(saves.join(EVEREST_SETTINGS)).unwrap(),
            "DebugModeInEverest: true\nDebugRCPort: 32270\nLaunchWithoutIntro: true\n"
        );
        assert_eq!(fs::read_to_string(player.join(EVEREST_SETTINGS)).unwrap(), everest);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_player_without_settings_can_test_too() {
        let profile = std::env::temp_dir().join(format!("summit-new-{}", std::process::id()));
        prepare(Path::new("/nowhere"), &profile).unwrap();
        let settings = fs::read_to_string(profile.join("Saves").join(EVEREST_SETTINGS)).unwrap();
        assert!(settings.starts_with("DebugModeInEverest: true"));
        fs::remove_dir_all(profile).unwrap();
    }
}
