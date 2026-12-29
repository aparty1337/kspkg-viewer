<div align="center">

<img src="docs/logo.svg" alt="kspkg viewer" width="378">

**Open up Assetto Corsa EVO: browse its files, see its cars in 3D, build mods that actually load, and teach the game new languages.**

[![CI](https://github.com/aparty1337/kspkg-viewer/actions/workflows/ci.yml/badge.svg)](https://github.com/aparty1337/kspkg-viewer/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/aparty1337/kspkg-viewer?color=6aa5ff)](https://github.com/aparty1337/kspkg-viewer/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/aparty1337/kspkg-viewer/total?color=8fb93e)](https://github.com/aparty1337/kspkg-viewer/releases)
[![Stars](https://img.shields.io/github/stars/aparty1337/kspkg-viewer?color=e3b341)](https://github.com/aparty1337/kspkg-viewer/stargazers)
[![License](https://img.shields.io/github/license/aparty1337/kspkg-viewer?color=8d8ff5)](LICENSE)

![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-0078d4)
![Rust](https://img.shields.io/badge/Rust-2024-b7410e?logo=rust&logoColor=white)
![Tauri](https://img.shields.io/badge/Tauri-2-24c8db?logo=tauri&logoColor=white)
![Svelte](https://img.shields.io/badge/Svelte-5-ff3e00?logo=svelte&logoColor=white)
![Languages](https://img.shields.io/badge/interface-14%20languages-4fc3b5)
![Slop](https://img.shields.io/badge/slop-100%25%20artisanal-d976b0?logo=claude&logoColor=white)

![A Porsche 992 GT3 Cup in the 3D view, with its liveries on the right](docs/car.webp)

</div>

> *"We took a perfectly good hand-written C++ core and had it professionally re-slopped in Rust. Thank you, Opus. It even has tests now, which is frankly insulting."*

## Features

- **Browse and search** every file of `content.kspkg` and of any mod, with tabs and a preview per file type.
- **Cars in 3D** with their liveries, rims and levels of detail. Any mesh, too.
- **Textures** from BC1 to BC7 and HDR, with mips, layers and single channels. Images, fonts and code as well; everything else as hex and strings.
- **Game data with real field names**: `.car`, `.material`, `.scene` and about a hundred other formats, decoded with the schemas in your own copy of the game. Paths inside files are links.
- **Extract** files, folders or search results, textures as PNG or DDS if you like.
- **Compare** two packages: text and game data line by line, textures side by side.
- **Mods**: build a package from files or folders, and see which files of your installed mods the game really uses.
- **New game languages**: Russian, Ukrainian, Polish, Brazilian Portuguese, Turkish, Czech, Hungarian and Japanese.

`content.kspkg` is only ever read. Everything you change goes into separate mod packages.

![Decoded physics data of a car, with links to its tyres, engine and setup](docs/data.webp)

## Install

Download from [Releases](https://github.com/aparty1337/kspkg-viewer/releases/latest):

- `kspkg-viewer-<version>-setup.exe` installs the app; no administrator rights needed.
- `kspkg-viewer-<version>-portable.exe` runs without installation. It needs the WebView2 runtime, which Windows 11 and most Windows 10 systems have.

The files are not code-signed, so Windows may warn you. To check that a file was built from this repository, run `gh attestation verify <file> --repo aparty1337/kspkg-viewer`.

The app finds the game through Steam; otherwise choose the game folder in the settings.

## Add a language to the game

1. Open **Game languages**, choose the languages, press **Install**.
2. Start the game and choose the language in its gameplay settings.

The pack is one mod, `Saved Games\ACE\mods\zz-languages.kspkg`. Install it again after a game update: it contains a changed copy of the game's interface script. New texts stay English until they are translated.

Translations live in [`locales/game`](locales/game) as `key=text` files. Corrections are welcome.

## Build a mod

Drop files or folders into **Mods**. A folder has to repeat the game's structure, for example `uiresources\css\ui.css`; everything in front of the game's own root folders is ignored.

### Why some mods have no effect

The game puts the file tables of all packages into one list, sorts it by path hash and takes the first entry it finds. When a mod and the game have the same file, chance decides which of the two entries comes first, and every further mod shuffles the list again. The mod builder reproduces the game's sorting and arranges the table until the files of all mods come first. **Mods** does the same check for what is installed and can repair it with **Fix**.

With hundreds of replaced files there may be no arrangement in which all of them win. The app then lists the files the game keeps using from its own package.

## Development

Requires Rust, Node.js and pnpm on Windows.

```sh
cd app
pnpm install
pnpm tauri dev      # run
pnpm tauri build    # installer in target/release/bundle
pnpm check          # types
cargo test          # Rust tests
```

| Path | Content |
| --- | --- |
| `crates/kspkg` | Package format: reading, searching, extracting, comparing, building |
| `crates/formats` | Game file formats: protobuf schemas and data, textures, models, localization |
| `app/src-tauri` | Commands the interface calls |
| `app/src` | Interface |
| `locales/game` | Translations of the game |

After a game update, `cargo run --release -p formats --example file_types -- "<game folder>"` shows whether the known file types still match, and the `textures` and `models` examples check every texture and mesh.

To release, raise the version in `Cargo.toml`, add a section to [CHANGELOG.md](CHANGELOG.md) and push a tag such as `v1.0.0`. The workflow tests, builds and publishes it.

## Credits

Format research: [ace-kspkg](https://github.com/ntpopgetdope/ace-kspkg), [ACEvo.Package](https://github.com/Nenkai/ACEvo.Package), [lsp-converter](https://github.com/La-Shush-Performance/lsp-converter).

Not affiliated with KUNOS Simulazioni. You need your own copy of the game.

## License

[MIT](LICENSE)
