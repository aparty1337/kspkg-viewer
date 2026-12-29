use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};
use std::time::SystemTime;

use formats::schema::Schema;
use kspkg::{Package, Tree};

use crate::error::{Error, Result};
use crate::game::Game;
use crate::jobs::Jobs;

#[derive(Default)]
pub struct App {
    packages: RwLock<Packages>,
    game: Mutex<Option<Game>>,
    /// Schemas of the executable they were read from.
    schema: Mutex<Option<(PathBuf, Version, Arc<Schema>)>>,
    pub jobs: Jobs,
    /// Held while the mods folder is read for a change or changed.
    pub mods: Mutex<()>,
}

#[derive(Default)]
struct Packages {
    open: BTreeMap<u32, Arc<Open>>,
    next: u32,
}

/// Tells a replaced file from the one read earlier.
type Version = (u64, Option<SystemTime>);

/// An open package and what the views last asked about it.
pub struct Open {
    pub package: Package,
    pub tree: Tree,
    version: Version,
    search: Mutex<(String, Arc<Vec<u32>>)>,
    data: Mutex<Option<(u32, Arc<Vec<u8>>)>>,
}

impl App {
    /// The game, looked up once and remembered.
    pub fn game(&self) -> Result<Game> {
        let mut game = self.game.lock().unwrap();
        if game.is_none() {
            *game = Game::find();
        }
        game.clone().ok_or(Error::NoGame)
    }

    pub fn set_game(&self, game: Game) {
        *self.game.lock().unwrap() = Some(game);
    }

    /// Opens a package. One that is open already keeps its number and is read again only when the
    /// file has changed since.
    pub fn open(&self, path: &Path) -> Result<(u32, Arc<Open>)> {
        let path = path.canonicalize().map(simplified)?;
        let version = version(&path)?;
        let same = self.packages.read().unwrap().find(&path);
        if let Some((id, open)) = &same
            && open.version == version
        {
            return Ok((*id, open.clone()));
        }
        let opened = Arc::new(Open::new(Package::open(&path)?, version)?);
        let mut packages = self.packages.write().unwrap();
        let id = match packages.find(&path) {
            Some((id, _)) => id,
            None => {
                packages.next += 1;
                packages.next - 1
            }
        };
        packages.open.insert(id, opened.clone());
        Ok((id, opened))
    }

    /// The game's own package.
    pub fn stock(&self) -> Result<Arc<Open>> {
        Ok(self.open(&self.game()?.package())?.1)
    }

    pub fn close(&self, id: u32) {
        self.packages.write().unwrap().open.remove(&id);
    }

    pub fn package(&self, id: u32) -> Result<Arc<Open>> {
        self.packages.read().unwrap().open.get(&id).cloned().ok_or(Error::NotOpen)
    }

    /// Finds a file by path: in the given package first, then in the others.
    pub fn find(&self, id: u32, path: &str) -> Option<(u32, u32)> {
        let packages = self.packages.read().unwrap();
        let first = packages.open.get_key_value(&id).into_iter();
        let others = packages.open.iter().filter(|&(&other, _)| other != id);
        first.chain(others).find_map(|(&id, open)| Some((id, open.package.find(path)?)))
    }

    /// Message schemas of the installed game; empty when there is no executable.
    pub fn schema(&self) -> Result<Arc<Schema>> {
        let Ok(game) = self.game() else { return Ok(Arc::default()) };
        let path = game.executable();
        let version = match version(&path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Arc::default()),
            version => version?,
        };
        let mut schema = self.schema.lock().unwrap();
        match &*schema {
            Some((from, loaded, schema)) if *from == path && *loaded == version => Ok(schema.clone()),
            _ => {
                let loaded = Arc::new(Schema::from_executable(&fs::read(&path)?));
                *schema = Some((path, version, loaded.clone()));
                Ok(loaded)
            }
        }
    }

    /// Refuses to write over the game's own package, whatever path leads to it.
    pub fn protect_game(&self, target: &Path) -> Result<()> {
        let game = self.game().ok().and_then(|game| game.package().canonicalize().ok());
        match game.is_some() && target.canonicalize().ok() == game {
            true => Err(Error::Protected),
            false => Ok(()),
        }
    }
}

impl Packages {
    fn find(&self, path: &Path) -> Option<(u32, Arc<Open>)> {
        let mut open = self.open.iter();
        open.find(|(_, open)| open.package.path() == path).map(|(&id, open)| (id, open.clone()))
    }
}

impl Open {
    fn new(package: Package, version: Version) -> Result<Self> {
        let tree = Tree::new(&package)?;
        Ok(Self { package, tree, version, search: Mutex::default(), data: Mutex::default() })
    }

    /// Search results, kept until the query changes: the list asks for them page by page.
    pub fn search(&self, query: &str) -> Arc<Vec<u32>> {
        let mut last = self.search.lock().unwrap();
        if last.0 != query {
            *last = (query.to_owned(), Arc::new(self.package.search(&self.tree, query)));
        }
        last.1.clone()
    }

    /// Whole content of a file; the last one is kept because views read it in pieces.
    pub fn data(&self, file: u32) -> Result<Arc<Vec<u8>>> {
        let mut last = self.data.lock().unwrap();
        match &*last {
            Some((loaded, data)) if *loaded == file => Ok(data.clone()),
            _ => {
                let data = Arc::new(self.package.read(file)?);
                *last = Some((file, data.clone()));
                Ok(data)
            }
        }
    }

    pub fn check_dir(&self, dir: u32) -> Result<u32> {
        match (dir as usize) < self.tree.dirs().len() {
            true => Ok(dir),
            false => Err(Error::NoSuchFile(dir.to_string())),
        }
    }

    pub fn check(&self, file: u32) -> Result<u32> {
        match (file as usize) < self.package.entries().len() {
            true => Ok(file),
            false => Err(Error::NoSuchFile(file.to_string())),
        }
    }
}

fn version(path: &Path) -> io::Result<Version> {
    let metadata = fs::metadata(path)?;
    Ok((metadata.len(), metadata.modified().ok()))
}

/// Drops the `\\?\` prefix that canonical Windows paths carry and other programs do not expect.
fn simplified(path: PathBuf) -> PathBuf {
    match path.to_str().and_then(|text| text.strip_prefix(r"\\?\")) {
        Some(plain) if !plain.starts_with("UNC") => PathBuf::from(plain),
        _ => path,
    }
}
