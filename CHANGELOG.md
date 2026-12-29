# Changelog

## 1.0.0 (2026-12-29)

Rewritten from scratch in Rust, with a new interface.

**Current game versions work again.** The game's file table doubled in size, so version 0.4.0 saw only 19,981 of 145,982 files.

> **Do not use "Install Russian Language" of version 0.4.0 with a current game.** It writes an outdated file table into `content.kspkg`. If you did, let Steam verify the game files.

### New

- Cars in 3D with liveries, rims and levels of detail, and a viewer for every mesh
- Textures: BC1 to BC7, HDR, mips, layers, single channels
- Game data as a tree with real field names and links between files
- Search as you type, tabs, hex view, embedded strings, fonts
- Extraction in the background with progress, textures as PNG or DDS
- Comparison of two packages, for example the game and a mod
- Mod builder that arranges packages so that the game uses their files, and a check and repair for installed mods
- Russian brought up to date, plus Ukrainian, Polish, Brazilian Portuguese, Turkish, Czech, Hungarian and Japanese as game languages
- Interface in 14 languages

### Changed

- `content.kspkg` is never modified. Languages and mods are separate packages in `Saved Games\ACE\mods`, and "Remove All Patches" is gone: delete the mod instead.
- The game is found through Steam, so the app can be anywhere.

### Known limits

- Mods and languages were checked against the sorting code of the game's executable (build 27449094), not yet in every situation in the running game. Please report files that do not show up.
- A mod that replaces hundreds of files may lose some of them to the game. The app lists which.
- Lamps and displays stay dark in the 3D view.
