use std::path::PathBuf;

use kspkg::Tree;
use serde::Serialize;
use tauri::State;

use crate::error::{Error, Result};
use crate::game::Game;
use crate::state::{App, Open};

#[derive(Serialize)]
pub struct GameInfo {
    folder: PathBuf,
    build: Option<String>,
    package: PathBuf,
    schemas: bool,
}

#[derive(Serialize)]
pub struct PackageInfo {
    id: u32,
    name: String,
    path: PathBuf,
    files: u32,
    bytes: u64,
}

#[derive(Serialize)]
pub struct Listing {
    dirs: Vec<DirRow>,
    files: Vec<FileRow>,
}

#[derive(Serialize)]
struct DirRow {
    id: u32,
    name: String,
    files: u32,
    bytes: u64,
}

#[derive(Serialize)]
struct FileRow {
    id: u32,
    name: String,
    size: u64,
}

#[derive(Serialize)]
pub struct SearchPage {
    total: usize,
    bytes: u64,
    rows: Vec<PathRow>,
}

#[derive(Serialize)]
struct PathRow {
    id: u32,
    path: String,
    size: u64,
}

#[derive(Serialize)]
pub struct FileInfo {
    size: u64,
    offset: u64,
    encrypted: bool,
    /// Text, because a number in the page has 53 bits only.
    hash: String,
}

#[derive(Serialize)]
pub struct FileRef {
    package: u32,
    file: u32,
}

fn game_info(app: &App, game: Game) -> GameInfo {
    GameInfo {
        package: game.package(),
        schemas: app.schema().is_ok_and(|schema| !schema.is_empty()),
        folder: game.folder,
        build: game.build,
    }
}

#[tauri::command(async)]
pub fn game(app: State<App>) -> Option<GameInfo> {
    app.game().ok().map(|game| game_info(&app, game))
}

#[tauri::command(async)]
pub fn set_game_folder(app: State<App>, folder: PathBuf) -> Result<GameInfo> {
    let game = Game::at(folder).ok_or(Error::NoGame)?;
    app.set_game(game.clone());
    Ok(game_info(&app, game))
}

#[tauri::command(async)]
pub fn open_package(app: State<App>, path: PathBuf) -> Result<PackageInfo> {
    let (id, open) = app.open(&path)?;
    let path = open.package.path().to_owned();
    let root = open.tree.dir(Tree::ROOT);
    Ok(PackageInfo {
        id,
        name: path.file_name().unwrap_or_default().to_string_lossy().into_owned(),
        path,
        files: root.total_files,
        bytes: root.total_bytes,
    })
}

#[tauri::command]
pub fn close_package(app: State<App>, package: u32) {
    app.close(package);
}

#[tauri::command(async)]
pub fn list_dir(app: State<App>, package: u32, dir: u32) -> Result<Listing> {
    let open = app.package(package)?;
    let dir = open.check_dir(dir)?;
    let Open { package, tree, .. } = &*open;
    let dirs = tree.dir(dir).dirs.iter().map(|&id| {
        let dir = tree.dir(id);
        let name = tree.dir_name(package, id).to_owned();
        DirRow { id, name, files: dir.total_files, bytes: dir.total_bytes }
    });
    let files = tree.own_files(dir).iter().map(|&id| {
        let path = package.name(id);
        let name = path.rsplit('\\').next().unwrap_or(path).to_owned();
        FileRow { id, name, size: package.entry(id).size }
    });
    Ok(Listing { dirs: dirs.collect(), files: files.collect() })
}

/// Directories that lead to a file, from the root down.
#[tauri::command(async)]
pub fn reveal(app: State<App>, package: u32, file: u32) -> Result<Vec<u32>> {
    let open = app.package(package)?;
    let path = open.package.name(open.check(file)?);
    let dirs = path.match_indices('\\');
    Ok(dirs.filter_map(|(at, _)| open.tree.find_dir(&open.package, &path[..at])).collect())
}

#[tauri::command(async)]
pub fn search(app: State<App>, package: u32, query: &str, start: usize, count: usize) -> Result<SearchPage> {
    let open = app.package(package)?;
    let found = open.search(query);
    let rows = found.iter().skip(start).take(count).map(|&id| PathRow {
        id,
        path: open.package.name(id).to_owned(),
        size: open.package.entry(id).size,
    });
    Ok(SearchPage {
        total: found.len(),
        bytes: found.iter().map(|&id| open.package.entry(id).size).sum(),
        rows: rows.collect(),
    })
}

#[tauri::command(async)]
pub fn file_info(app: State<App>, package: u32, file: u32) -> Result<FileInfo> {
    let open = app.package(package)?;
    let entry = open.package.entry(open.check(file)?);
    Ok(FileInfo {
        size: entry.size,
        offset: entry.offset,
        encrypted: entry.encrypted,
        hash: format!("{:016x}", entry.hash),
    })
}

/// Whether the game's own package has a file.
#[tauri::command(async)]
pub fn in_game(app: State<App>, path: &str) -> bool {
    app.stock().is_ok_and(|stock| stock.package.find(path).is_some())
}

/// Shows a folder in Explorer. Only folders: a file would be run.
#[tauri::command(async)]
pub fn open_folder(folder: PathBuf) -> Result<()> {
    if !folder.is_dir() {
        return Err(Error::NotFolder(folder.display().to_string()));
    }
    Ok(tauri_plugin_opener::open_path(folder, None::<&str>)?)
}

#[tauri::command(async)]
pub fn find_file(app: State<App>, package: u32, path: &str) -> Option<FileRef> {
    app.find(package, path).map(|(package, file)| FileRef { package, file })
}
