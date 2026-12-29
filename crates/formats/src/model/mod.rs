//! Meshes, and the scenes that car files put together from them.
//!
//! [`scene`] says what to draw: parts with their placement, the material of every section and the
//! liveries and rims to choose from. [`geometry`] delivers the vertex data of one part.
//!
//! Positions are metres, right-handed, Y up; cars face +Z and their left side is +X.

mod car;
mod library;
mod livery;
mod material;
mod mesh;
mod message;
mod numbers;

use std::collections::HashSet;

use rayon::prelude::*;
use serde::Serialize;

pub use material::{Alpha, Color, Edit, Glass, Layer, Map, Material, Normal, Op, Splat, Surface, Value};
pub use mesh::{Geometry, Section, geometry};
pub use numbers::Number;

use library::Library;
use material::Materials;
use mesh::Mesh;
use message::Message;

#[derive(Debug, thiserror::Error)]
pub enum ModelError {
    #[error(transparent)]
    Malformed(#[from] crate::wire::Malformed),
    #[error("no such file: {0}")]
    Missing(String),
    #[error("{0}")]
    Unsupported(&'static str),
    #[error("the {stream} of the mesh do not fit its {vertices} vertices")]
    Stream { stream: &'static str, vertices: usize },
    #[error("the mesh refers to vertex {index}, but has only {vertices}")]
    Index { index: u64, vertices: usize },
    #[error("section \"{0}\" lies outside the index data")]
    Section(String),
    #[error("the mesh has only {0} levels of detail")]
    Lod(usize),
}

/// Reads package files by path, across every open package.
pub trait Files: Sync {
    fn read(&self, path: &str) -> Option<Vec<u8>>;
}

#[derive(Debug, Serialize)]
pub struct Scene {
    /// Everything that any livery shows; [`Shown::part`] is an index into this list.
    pub parts: Vec<Part>,
    pub materials: Vec<Material>,
    pub rims: Vec<Rim>,
    /// What can be shown. A single mesh has one entry without a name.
    pub liveries: Vec<Livery>,
    /// The livery to start with.
    pub livery: usize,
    pub shadow: Option<Shadow>,
    /// Files that are missing or damaged; the scene leaves out what depends on them.
    pub problems: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct Part {
    pub mesh: String,
    /// Column-major, for column vectors.
    pub matrix: [f32; 16],
    pub lods: Vec<Lod>,
}

#[derive(Debug, Serialize)]
pub struct Lod {
    /// Distance in metres from which the game uses this level.
    pub distance: f32,
    pub vertices: usize,
    pub triangles: usize,
}

#[derive(Debug, Serialize)]
pub struct Rim {
    pub name: String,
}

#[derive(Debug, Serialize)]
pub struct Livery {
    /// The preset it comes from.
    pub path: String,
    pub name: String,
    /// Version of the car it belongs to.
    pub version: String,
    /// A picture of the car in this livery.
    pub thumbnail: Option<String>,
    /// The rims it comes with.
    pub rim: usize,
    pub parts: Vec<Shown>,
    /// Rims and tyres for every entry of [`Scene::rims`].
    pub wheels: Vec<Vec<Shown>>,
    pub numbers: Vec<Number>,
}

/// A part as one livery shows it.
#[derive(Debug, Clone, Serialize)]
pub struct Shown {
    pub part: usize,
    /// Bones whose triangles another part replaces.
    pub hide: Vec<String>,
    /// Material of every section, for every level of detail.
    pub materials: Vec<Vec<usize>>,
}

/// The darkness a car casts on the ground, seen from above.
#[derive(Debug, Serialize)]
pub struct Shadow {
    pub texture: String,
    /// X and Z.
    pub center: [f32; 2],
    pub size: [f32; 2],
}

/// Describes what a `.mesh`, `.actor`, `.visualcarpreset` or `.carfinalstate` shows.
pub fn scene(files: &dyn Files, path: &str) -> Result<Scene, ModelError> {
    match path.rsplit('.').next().map(str::to_ascii_lowercase).as_deref() {
        Some("mesh") => single(files, path),
        Some("actor") => {
            let data = read(files, path)?;
            let actor = Message::new(&data)?;
            if actor.has(car::CAR) {
                car::scene(files, path, None)
            } else {
                let mesh = actor.message(car::STATIC_MESH)?.text(1);
                if mesh.is_empty() {
                    return Err(ModelError::Unsupported("this actor is neither a car nor a mesh"));
                }
                single(files, mesh)
            }
        }
        Some("visualcarpreset") => car::scene(files, &car::actor_of(path)?, Some(path)),
        Some("carfinalstate") => {
            let data = read(files, path)?;
            let actor = Message::new(&data)?.text(2);
            if actor.is_empty() {
                return Err(ModelError::Unsupported("this file does not name its car"));
            }
            car::scene(files, actor, Some(path))
        }
        _ => Err(ModelError::Unsupported("this file type has no 3D view")),
    }
}

fn read(files: &dyn Files, path: &str) -> Result<Vec<u8>, ModelError> {
    files.read(path).ok_or_else(|| ModelError::Missing(path.to_owned()))
}

/// Paths compare without case, and some files write `/`.
fn key(path: &str) -> String {
    path.replace('/', "\\").to_ascii_lowercase()
}

/// Every path once, in order; empty ones mean nothing.
fn unique<'a>(paths: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut seen = HashSet::new();
    let paths = paths.into_iter().filter(|path| !path.is_empty() && seen.insert(key(path)));
    paths.map(str::to_owned).collect()
}

/// File name without folder and extension.
fn stem(path: &str) -> &str {
    let name = path.rsplit(['\\', '/']).next().unwrap_or(path);
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

const IDENTITY: [f32; 16] = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

fn single(files: &dyn Files, path: &str) -> Result<Scene, ModelError> {
    let data = read(files, path)?;
    let mesh = Mesh::parse(&data)?;
    let library = Library::new(files);
    let mut materials = Materials::new(&library);
    library.spend(mesh.sections() * library::ENTRY)?;
    let sections = mesh.lods.iter().map(|lod| {
        lod.batches.iter().map(|batch| materials.plain(&batch.material)).collect::<Result<Vec<_>, _>>()
    });
    let shown = Shown { part: 0, hide: Vec::new(), materials: sections.collect::<Result<_, _>>()? };
    let livery = Livery {
        path: path.to_owned(),
        name: String::new(),
        version: String::new(),
        thumbnail: None,
        rim: 0,
        parts: vec![shown],
        wheels: Vec::new(),
        numbers: Vec::new(),
    };
    let (materials, problems) = materials.finish();
    Ok(Scene {
        parts: vec![Part { mesh: path.to_owned(), matrix: IDENTITY, lods: mesh.summary() }],
        materials,
        rims: Vec::new(),
        liveries: vec![livery],
        livery: 0,
        shadow: None,
        problems,
    })
}

/// Reads the structure of many meshes at once, without their vertex data.
fn outlines(files: &dyn Files, paths: &[String]) -> Vec<Result<Mesh, ModelError>> {
    paths.par_iter().map(|path| Mesh::parse(&read(files, path)?)).collect()
}

#[cfg(test)]
mod tests;
