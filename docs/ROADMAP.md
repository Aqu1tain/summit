# Roadmap

Summit aims for the accessibility of Mario Maker, the ergonomics of Figma, the inspector of Unity and the diagnostics of VS Code, on top of the existing Lönn plugin ecosystem.

Priorities come from what mapmakers report on r/celestegame, on the issue trackers of Lönn and Rysy, and through the extensions they had to write. Beginners struggle with how to do things more than with missing features.

| Priority | Feature | State |
|---|---|---|
| P0 | Undo, redo, selection, clipboard | Done |
| P0 | Complete drawing tools | Done |
| P0 | Lönn plugin compatibility | Done, 724 entities with 14 mods installed |
| P0 | Full room management | Done |
| P0 | Autosave and recovery | Done |
| P1 | Search in the player's own words, with previews | Done, previews move under the cursor |
| P1 | Interactive inspector | Done, with lines from switches to what they open and between objects that share a flag |
| P1 | One key playtest | Done, checked with Celeste 1.4 and Everest on macOS. Everest does not support Celeste 1.5 yet |
| P1 | Diagnostics and dependencies | Done |
| P1 | Visual styleground editor | Done, images, effects, dark rooms, glow and tentacles look and move as in the game |
| P1 | Project manager | Done: chapters, sides, names of chapters and checkpoints, images, version, texts in every language of the game. Chapters are not reordered nor deleted yet |
| P2 | Reference mode | Done, one map at a time |
| P2 | Prefabs | Done |
| P2 | Plans and ready made passages | Done: 166 passages cover every object that matters to play, and the techniques that players name outside of tool-assisted runs. 124 of them are crossed by a solver in the tests, from both sides, the others depend on time, on a scene or on something carried |
| P2 | Camera and physics simulation | Done for jumps, one dash, springs, bubbles, bumpers and crystals, with walls, spikes and landings. Objects that move are taken where they start |
| P2 | Visual history | Done, each step and version shows what changed |
| P2 | Groups, areas and alignment | Done, groups are the ones Lönn reads |
| P2 | Tileset and decal registry editors | Done: tilesets made by recoloring others or from an image, decals brought in and given effects, characters with their own faces. Masks of tilesets are not drawn |
| P2 | Playtest analytics | Done without a companion mod, no comments from testers yet |
| P2 | First steps | Done: a first room made step by step, a simple mode, a right click that says what is possible, settings tried on the map |
| P2 | The languages of Celeste | Done for the ten of them, without native readers yet. Texts that mods bring stay as they are |
| P3 | Real-time collaboration | To be evaluated |

## Targets

| Task | Target |
|---|---|
| Create a playable project | under 30 seconds |
| Find an entity without knowing its name | under 5 seconds |
| Test a room with the game running | 1 shortcut |
| Edit 50 identical entities | 1 selection, 1 change |
| Spot a missing dependency | automatic |
| Create a variant of a room | 1 shortcut |
| Import an existing background | 2 interactions |
| Restore a deleted room | under 10 seconds |
| Export a working mod | 1 click |
| Navigate a representative map | 120 FPS |

## Measured against Lönn

Same Mac, same Celeste folder and mods, Lönn 1.0.13, best of two or three runs with a stopwatch added to both. Opening goes from launching the program to the whole map being drawn. Moving is one object in the room with the most entities.

| Map | Opening, Summit | Opening, Lönn | Moving, Summit | Moving, Lönn | Memory, Summit | Memory, Lönn |
|---|---|---|---|---|---|---|
| Forsaken City | 1.1 s | 9.5 s | 1 ms | 8 ms | 274 MB | 231 MB |
| The Summit | 1.8 s | 21.0 s | 8 ms | 16 ms | 455 MB | 304 MB |
| Farewell | 1.5 s | 24.3 s | 5 ms | 84 ms | 359 MB | 307 MB |
| The Sentient Forest | 2.5 s | 25.3 s | 8 ms | 72 ms | 374 MB | 303 MB |

With the whole map on screen, a frame takes Summit 1 to 6 ms and Lönn 0.6 to 6 ms. Summit draws what moved at once and looks at the rest of the room over the next frames, Lönn redraws all the entities of the room. Summit uses more memory, by 17 to 50%. Rysy was not timed, it needs .NET 10.

## References

[Celeste Maker concept](https://www.reddit.com/r/celestegame/comments/1hed1sn/), [playtest like Geometry Dash](https://www.reddit.com/r/celestegame/comments/1n2p4dc/), [spike ball things](https://www.reddit.com/r/celestegame/comments/1dr1onb/), [names of objects](https://www.reddit.com/r/celestegame/comments/17zwykl/), [help with Lönn](https://www.reddit.com/r/celestegame/comments/1bwe237/), [stylegrounds](https://www.reddit.com/r/celestegame/comments/16ow6yc/), [effects](https://www.reddit.com/r/celestegame/comments/12fhtbx/), [textures and XML](https://www.reddit.com/r/celestegame/comments/18jp12b/), [entities not updating](https://www.reddit.com/r/celestegame/comments/1vgpzmo/), [moving rooms between maps](https://www.reddit.com/r/celestegame/comments/1vi8fnj/), [playtests](https://www.reddit.com/r/celestegame/comments/1mvedmj/), [readability](https://www.reddit.com/r/celestegame/comments/1oeoug8/)
