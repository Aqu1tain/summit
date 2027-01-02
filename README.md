# Summit

Summit is a graphical editor for Celeste maps. It reads and writes the game's binary format through [Cairn](https://github.com/Aqu1tain/cairn).

## Features

- Draws rooms with the game's own tiles, decals and sprites, and runs the Lönn plugins of installed mods
- Brushes, shapes and fills with autotiling, for both tile layers
- Takes any part of a room, tiles and objects together, to move or repeat it
- Finds objects by what players call them: `spike ball` gives Crystal Spinners, or by what they are for, such as Text, Hazards or Camera
- Writes what characters and triggers say, with who speaks and with which face, and keeps it in the mod
- Edits one object or fifty at once, with handles on the map and every setting explained
- Lists what a room is made of, and selects every object of a kind in one click
- Groups objects the way Lönn does, lines them up and spaces them evenly
- Asks which room objects belong to when they are dropped over another one
- Creates, moves, resizes and duplicates rooms, one or several, and copies them from a map to another
- Keeps the whole map in sight in a corner, and reopens maps where you left them
- Saves a room or the whole map as a picture
- Plays the map in Celeste with F5, unsaved changes included, and follows the player live
- Adds a Back to Summit button to the pause menu of tests, which closes the game and shows deaths and time per room, paths and hesitations. Tests of others can be imported
- Shows the transitions of the game to pick one, and makes new ones out of shapes
- Makes tilesets out of others or of an image, and follows what you draw over them in any program
- Brings in decals, and makes them solid, glow, float or wave without touching an XML file
- Writes what characters say, chosen by their face, and adds characters of your own
- Previews backgrounds, effects and lights as the game frames them, and takes them from any chapter
- Lists what would break in the game, with a button to fix it
- Shows hitboxes, where jumps, dashes, springs and bubbles lead, and what switches open
- Keeps prefabs whose copies can be updated together
- Lays blue plans and notes over the map, to build once they fit. 166 passages are ready to plan, for the objects of the game and for what players do with them, from a first jump to chained ultras
- Lets you move, float, fold, close and group its panels in tabs, and brings them back from the Window menu
- Undoes anything or jumps to any step, keeps a version every minute and recovers work after a crash
- Creates mods and exports them with the dependencies of all their maps
- Adds chapters to a mod with their B-sides and C-sides, and names them, their checkpoints and their images in File > Chapters and mod
- Keeps what a mod says in each of the ten languages of the game, starting from the English text
- Brings in images of yours as backgrounds
- Walks newcomers through a first room, from an empty one to playing it, and has a simple mode with only what most maps need
- Offers what can be done on a right click, and shows on the map what the setting under the mouse would change
- Speaks the ten languages of Celeste, and starts in the one the game is in. Help > Language changes it

## Download

The [latest version](https://github.com/Aqu1tain/summit/releases/latest) is there for macOS, Windows and Linux.

The app is not signed. On macOS, open it once, then allow it in System Settings > Privacy & Security. On Windows, choose More info, then Run anyway.

## Requirements

- Celeste, for tiles and sprites. Steam installs are detected, any other folder can be chosen from File > Celeste folder
- [Everest](https://everestapi.github.io/), to play maps from the editor

## Building from Source

With [Rust](https://www.rust-lang.org/tools/install) installed:

```bash
git clone https://github.com/Aqu1tain/summit.git
cd summit
cargo build --release
```

The binary will be located in `target/release/summit`. On macOS, `scripts/macos-app.sh` builds `target/release/Summit.app` instead.

## Usage

Create a project, pick a chapter on the start screen, or open any `.bin` map. `summit path/to/map.bin` opens one directly. Maps of the game itself are saved as a copy, so the originals stay intact.

Cmd+K (Ctrl+K elsewhere) reaches every command, room and object by name.

| Key | Action |
|---|---|
| ? | Every shortcut |
| V, A, P | Select, Area, Place |
| B, U, O, L, G | Brush, Rectangle, Ellipse, Line, Fill |
| M, D, K | Rooms, Plans, Backgrounds |
| S | Last tool |
| F5, Shift+F5, F6 | Play the room, from the beginning, from the mouse |
| Left and right drag | Draw and erase |
| Right click | What can be done with what is under the mouse |
| Double click | Select every object alike in the room |
| Cmd+F, 1 to 9 | Find an object to place, favorites |
| Shift+drag with Place | Place a trail |
| Alt+drag, Cmd+D | Copy, duplicate with the same step again |
| Cmd+G, Shift+Cmd+G | Group, ungroup |
| R, Shift+H, Shift+V, N, F | Rotate, flip, add a node, change decal side |
| Alt+click with Fill | Replace a tile in the whole room |
| I, T, - and + | Pick, other tile layer, brush size |
| Space, Alt+arrows, Z | Pan, next room over, fit |
| C, H, Tab | Player view, hide the panels, reference map |

Panning, drawing and zooming can be bound to other keys in Help > Key bindings. Those win over the keys of the tools.

## Translations

Texts are written in English in the code, and their translations are in `assets/lang`, one file per language with lines such as `Undo => Annuler`. They were not written by native speakers, corrections are welcome. What mods say about their own objects stays as they wrote it.

## Project Structure

```
src/
├── app/       Editor state and camera
├── config/    Key bindings
├── data/      Celeste assets: atlas, tilesets, install folder
├── map/       Map files, history, rooms and their objects
├── play/      Tests in the game and their recordings
├── plugins/   Lönn plugin runtime
└── ui/        Canvas, panels, dialogs, start screen and theme
tests/         Editing sessions driven through the interface
```

## Acknowledgments

- [Cairn](https://github.com/Aqu1tain/cairn) - Celeste Map Encoder/Decoder
- [egui](https://github.com/emilk/egui) - Immediate mode GUI library for Rust
- [Lönn](https://github.com/CelestialCartographers/Loenn) - The reference map editor. Its entity, trigger and effect definitions are bundled in `assets/loenn`, under their MIT license

## License

MIT License
