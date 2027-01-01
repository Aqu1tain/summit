# Summit

Summit is a graphical editor for Celeste maps. It reads and writes the game's binary format through [Cairn](https://github.com/Aqu1tain/cairn).

## Features

- Draws rooms with the game's own tiles, decals and sprites
- Runs Lönn plugins, from the game and from installed mods
- Places and removes foreground tiles, with autotiling
- Lists every chapter and side of the installed game
- Customizable key bindings

## Requirements

- Rust, to build from source
- Celeste, for tiles and sprites. Steam installs are detected, any other folder can be chosen from File > Celeste folder

## Building from Source

```bash
git clone https://github.com/Aqu1tain/summit.git
cd summit
cargo build --release
```

The binary will be located in `target/release/summit`.

## Usage

Pick a chapter on the start screen, or open any `.bin` map. Maps of the game itself are saved as a copy, so the originals stay intact.

### Controls

- Pan: Middle Mouse Button
- Place tile: Left Mouse Button, held to paint
- Remove tile: Right Mouse Button
- Zoom: mouse wheel, pinch, or E and Q
- Save: Ctrl+S, or Cmd+S on macOS
- Open: Ctrl+O, or Cmd+O on macOS

All of them can be changed in View > Key bindings.

## Project Structure

```
src/
├── app/       Editor state and camera
├── config/    Key bindings
├── data/      Celeste assets: atlas, tilesets, install folder
├── map/       Map files, history, rooms and their objects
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
