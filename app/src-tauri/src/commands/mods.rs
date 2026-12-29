use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use kspkg::mount::{Mounted, Stack};
use kspkg::{Package, PackageBuilder, Source, path_hash, rearrange};
use serde::{Deserialize, Serialize};
use tauri::State;
use tauri::ipc::Channel;

use crate::error::{Error, Result};
use crate::game::mods_folder;
use crate::state::{App, Open};

/// How long to look for a table layout that makes every file win.
const BUDGET: Duration = Duration::from_secs(8);

#[derive(Serialize)]
pub struct Mods {
    folder: PathBuf,
    mods: Vec<Mod>,
}

#[derive(Serialize)]
struct Mod {
    path: PathBuf,
    name: String,
    bytes: u64,
    files: usize,
    replaced: usize,
    /// Files the game still takes from its own package.
    lost: Vec<String>,
    /// Files the game takes from another mod, by mod name.
    overridden: BTreeMap<String, u32>,
    error: Option<String>,
}

#[derive(Serialize)]
pub struct PlannedFile {
    source: PathBuf,
    path: String,
    size: u64,
    replaces: bool,
}

#[derive(Deserialize)]
pub struct ModFile {
    source: PathBuf,
    path: String,
}

#[derive(Serialize)]
pub struct Built {
    path: PathBuf,
    files: usize,
    replaced: usize,
    lost: Vec<String>,
    others_lost: usize,
}

impl Built {
    pub fn new(path: &Path, built: kspkg::Built) -> Self {
        Self {
            path: path.to_owned(),
            files: built.files,
            replaced: built.replaced,
            lost: built.lost,
            others_lost: built.others_lost,
        }
    }
}

/// The installed mods, and which of their files the game will really use.
#[tauri::command(async)]
pub fn mods(app: State<App>) -> Result<Mods> {
    let folder = mods_folder().ok_or(Error::NoGame)?;
    let stock = app.stock()?;
    let mut mounted = Mounted::default();
    let stock_owner = mounted.mount(stock.package.table()?.all);

    let mut opened = Vec::new();
    for path in installed(&folder)? {
        let package = Package::open(&path);
        let owner = match &package {
            Ok(package) => Some(mounted.mount(package.table()?.all)),
            Err(_) => None,
        };
        opened.push((path, owner, package));
    }

    let names: BTreeMap<u32, String> =
        opened.iter().filter_map(|(path, owner, _)| Some(((*owner)?, file_name(path)))).collect();
    let mods = opened.iter().map(|(path, owner, package)| {
        let mut item = Mod {
            path: path.clone(),
            name: file_name(path),
            bytes: fs::metadata(path).map_or(0, |metadata| metadata.len()),
            files: 0,
            replaced: 0,
            lost: Vec::new(),
            overridden: BTreeMap::new(),
            error: None,
        };
        let package = match package {
            Ok(package) => package,
            Err(error) => {
                item.error = Some(error.to_string());
                return item;
            }
        };
        item.files = package.entries().len();
        for (file, entry) in package.entries().iter().enumerate() {
            item.replaced += usize::from(stock.package.find_hash(entry.hash).is_some());
            let user = mounted.owner(entry.hash);
            if user == Some(stock_owner) {
                item.lost.push(package.name(file as u32).to_owned());
            } else if user != *owner
                && let Some(name) = user.and_then(|user| names.get(&user))
            {
                *item.overridden.entry(name.clone()).or_default() += 1;
            }
        }
        item
    });
    Ok(Mods { mods: mods.collect(), folder })
}

/// The installed mod the game reads a file from; `None` when it uses its own package.
pub fn used_mod(app: &App, path: &str) -> Result<Option<PathBuf>> {
    let mut mounted = Mounted::default();
    mounted.mount(app.stock()?.package.table()?.all);
    let mut owners = BTreeMap::new();
    for path in installed(&mods_folder().ok_or(Error::NoGame)?)? {
        if let Ok(package) = Package::open(&path) {
            owners.insert(mounted.mount(package.table()?.all), path);
        }
    }
    Ok(mounted.owner(path_hash(path)).and_then(|owner| owners.remove(&owner)))
}

/// Lists the files a mod built from these files and folders would contain.
///
/// A folder stands for the package root, unless its path contains one of the game's root folders:
/// `...\content\cars\x` is then mapped to `content\cars\x`.
#[tauri::command(async)]
pub fn plan_mod(app: State<App>, sources: Vec<PathBuf>) -> Result<Vec<PlannedFile>> {
    let stock = app.stock().ok();
    let mut planned = Vec::new();
    for source in &sources {
        let prefix = package_path(source, |path| known_depth(stock.as_deref(), path));
        let mut pending = vec![(source.clone(), prefix)];
        while let Some((source, path)) = pending.pop() {
            let metadata = fs::metadata(&source)?;
            if metadata.is_dir() {
                for child in fs::read_dir(&source)? {
                    let child = child?;
                    let name = child.file_name().to_string_lossy().into_owned();
                    let path = if path.is_empty() { name } else { format!(r"{path}\{name}") };
                    pending.push((child.path(), path));
                }
                continue;
            }
            let path = if path.is_empty() { file_name(&source) } else { path }.to_lowercase();
            let replaces = stock.as_ref().is_some_and(|stock| stock.package.find(&path).is_some());
            planned.push(PlannedFile { source, path, size: metadata.len(), replaces });
        }
    }
    planned.sort_unstable_by(|a, b| a.path.cmp(&b.path));
    Ok(planned)
}

/// The part of a path from a game root folder on. Names like `content` also occur deeper in the
/// game's tree, so the candidate that leads furthest into the game wins, then the innermost.
fn package_path(source: &Path, known_depth: impl Fn(&str) -> usize) -> String {
    const ROOTS: [&str; 6] = ["content", "uiresources", "system", "editor", "serverconfig", "cfg"];
    let parts: Vec<_> = source.components().map(|part| part.as_os_str().to_string_lossy()).collect();
    let roots = (0..parts.len()).filter(|&at| ROOTS.contains(&parts[at].to_lowercase().as_str()));
    let candidates = roots.map(|at| (at, parts[at..].join(r"\")));
    let best = candidates.max_by_key(|(at, path)| (known_depth(path), *at));
    best.map_or(String::new(), |(_, path)| path)
}

/// How many leading folders of a path the game has; one more when the whole path is one of its files.
fn known_depth(stock: Option<&Open>, path: &str) -> usize {
    let Some(stock) = stock else { return 0 };
    let ends = path.match_indices('\\').map(|(at, _)| at).chain([path.len()]);
    let dirs = ends.take_while(|&end| stock.tree.find_dir(&stock.package, &path[..end]).is_some());
    dirs.count() + usize::from(stock.package.find(path).is_some())
}

#[tauri::command(async)]
pub fn build_mod(
    app: State<App>,
    job: u32,
    progress: Channel<u64>,
    files: Vec<ModFile>,
    target: PathBuf,
) -> Result<Option<Built>> {
    let mut builder = PackageBuilder::default();
    for file in files {
        builder.add(&file.path, Source::File(file.source))?;
    }
    let job = app.jobs.start(job, progress);
    let built = write(&app, builder, &target, |bytes| job.advance(bytes))?;
    Ok(built.map(|built| Built::new(&target, built)))
}

/// Builds a package laid out for the place it will have among the installed mods.
pub fn write(
    app: &App,
    builder: PackageBuilder,
    target: &Path,
    progress: impl FnMut(u64) -> bool + Send,
) -> Result<Option<kspkg::Built>> {
    let _changing = app.mods.lock().unwrap();
    app.protect_game(target)?;
    let stack = stack(app, target)?;
    if let Some(folder) = target.parent() {
        fs::create_dir_all(folder)?;
    }
    Ok(app.jobs.run(|| builder.write(target, &stack, BUDGET, progress))?)
}

/// Lays an installed mod out again so that the game uses its files.
#[tauri::command(async)]
pub fn fix_mod(app: State<App>, path: PathBuf) -> Result<Built> {
    let _changing = app.mods.lock().unwrap();
    app.protect_game(&path)?;
    let stack = stack(&app, &path)?;
    let package = Package::open(&path)?;
    let built = app.jobs.run(|| rearrange(package, &stack, BUDGET))?;
    Ok(Built::new(&path, built))
}

#[tauri::command(async)]
pub fn delete_mod(app: State<App>, path: PathBuf) -> Result<()> {
    let _changing = app.mods.lock().unwrap();
    let folder = mods_folder().ok_or(Error::NoGame)?;
    if !installed(&folder)?.contains(&path) {
        return Err(Error::NoSuchFile(path.display().to_string()));
    }
    Ok(fs::remove_file(&path)?)
}

/// What the game mounts before and after the package at `target`, which is assumed to be in the
/// mods folder even when it is built somewhere else first.
fn stack(app: &App, target: &Path) -> Result<Stack> {
    let mut stack = Stack::default();
    stack.before.push(app.stock()?.package.table()?);
    let folder = mods_folder().ok_or(Error::NoGame)?;
    let place = mount_order(target);
    for path in installed(&folder)? {
        // The game skips a package it cannot read, and so does this.
        let Ok(package) = Package::open(&path) else { continue };
        match mount_order(&path).cmp(&place) {
            std::cmp::Ordering::Less => stack.before.push(package.table()?),
            std::cmp::Ordering::Equal => {}
            std::cmp::Ordering::Greater => stack.after.push(package.table()?),
        }
    }
    Ok(stack)
}

/// Installed packages in the order the game mounts them.
fn installed(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut paths: Vec<PathBuf> =
        entries.map(|entry| Ok(entry?.path())).collect::<io::Result<Vec<PathBuf>>>()?;
    paths.retain(|path| path.extension().is_some_and(|extension| extension == "kspkg"));
    paths.sort_by_key(|path| mount_order(path));
    Ok(paths)
}

/// The game takes files in the order NTFS lists them: by upper-cased name.
fn mount_order(path: &Path) -> String {
    file_name(path).to_uppercase()
}

fn file_name(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_game_root_in_a_source_path() {
        let game = [r"content\cars", r"content\tracks\nurburgring\content\objects", "uiresources"];
        let known_depth = |path: &str| {
            let ends = path.match_indices('\\').map(|(at, _)| at).chain([path.len()]);
            let known =
                |dir: &str| game.iter().any(|have| *have == dir || have.starts_with(&format!(r"{dir}\")));
            ends.take_while(|&end| known(&path[..end])).count()
        };
        for (source, expected) in [
            (r"D:\work\content\cars\x", r"content\cars\x"),
            (r"D:\content\my mod\uiresources", "uiresources"),
            (
                r"D:\mod\content\tracks\nurburgring\content\objects",
                r"content\tracks\nurburgring\content\objects",
            ),
            (r"D:\work\my mod", ""),
        ] {
            assert_eq!(package_path(Path::new(source), known_depth), expected);
        }
    }
}
