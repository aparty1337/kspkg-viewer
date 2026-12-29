//! Loads every mesh with all its levels of detail, and every car with all its presets, from an
//! installed game. Prints how many there are and what goes wrong with the rest.
//!
//! `cargo run --release -p formats --example models -- "<game folder>" [word...]`
//!
//! Words limit the check to paths that contain all of them.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Mutex;
use std::time::Instant;

use formats::model::{self, Files, ModelError};
use kspkg::Package;
use rayon::prelude::*;

struct Stock(Package);

impl Files for Stock {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        self.0.read(self.0.find(path)?).ok()
    }
}

/// Outcomes with how often each occurred and an example.
#[derive(Default)]
struct Tally(Mutex<BTreeMap<String, (usize, String)>>);

impl Tally {
    fn add(&self, outcome: String, path: &str) {
        let mut tally = self.0.lock().unwrap();
        tally.entry(outcome).or_insert_with(|| (0, path.to_owned())).0 += 1;
    }

    fn print(&self, title: &str) {
        println!("{title}");
        for (outcome, (count, path)) in self.0.lock().unwrap().iter() {
            println!("{count:8} {outcome}  {path}");
        }
    }
}

/// The error without the numbers and names that make each one unique.
fn class(error: &ModelError) -> String {
    match error {
        ModelError::Missing(path) => format!("missing .{}", path.rsplit('.').next().unwrap_or_default()),
        ModelError::Stream { stream, .. } => format!("{stream} do not fit"),
        ModelError::Index { .. } => "index out of range".to_owned(),
        ModelError::Section(_) => "section out of range".to_owned(),
        other => other.to_string(),
    }
}

fn check_mesh(files: &Stock, path: &str, tally: &Tally) -> [usize; 3] {
    let scene = match model::scene(files, path) {
        Ok(scene) => scene,
        Err(error) => {
            tally.add(format!("FAILED: {}", class(&error)), path);
            return [0; 3];
        }
    };
    for problem in &scene.problems {
        let kind = problem.split(':').next_back().unwrap_or_default();
        tally.add(
            format!(
                "a material is missing or damaged ({})",
                if problem.starts_with("no such file") { "missing" } else { kind }
            ),
            path,
        );
    }
    let mut totals = [0; 3];
    for lod in 0..scene.parts[0].lods.len() {
        match model::geometry(files, path, lod) {
            Ok((geometry, payload)) => {
                let index = geometry.index..geometry.index + geometry.indices * 4;
                assert!(index.start % 4 == 0 && index.end <= payload.len(), "{path}");
                assert_eq!(
                    geometry.sections.len(),
                    scene.liveries[0].parts[0].materials[lod].len(),
                    "{path}"
                );
                totals = [totals[0] + 1, totals[1] + geometry.vertices, totals[2] + geometry.indices / 3];
                tally.add("level of detail".to_owned(), path);
            }
            Err(error) => tally.add(format!("LEVEL FAILED: {}", class(&error)), path),
        }
    }
    totals
}

fn check_car(files: &Stock, path: &str, tally: &Tally) {
    let started = Instant::now();
    let scene = match model::scene(files, path) {
        Ok(scene) => scene,
        Err(error) => return tally.add(format!("FAILED: {}", class(&error)), path),
    };
    let took = started.elapsed();
    let kind = path.rsplit('.').next().unwrap_or_default();
    tally.add(format!(".{kind}"), path);
    let livery = &scene.liveries[scene.livery];
    if kind == "actor" {
        println!(
            "{:44} {:2} liveries {:2} rims {:3} parts {:4} materials {:5} ms  {} / {} / {}",
            path.rsplit('\\').next().unwrap_or_default(),
            scene.liveries.len(),
            scene.rims.len(),
            scene.parts.len(),
            scene.materials.len(),
            took.as_millis(),
            livery.version,
            livery.name,
            scene.rims.get(livery.rim).map_or("", |rim| &rim.name),
        );
    }
    for problem in &scene.problems {
        tally.add(format!("problem: {problem}"), path);
    }
    for livery in &scene.liveries {
        if livery.wheels.iter().any(|wheels| wheels.len() != 8) {
            tally.add("a wheel is missing".to_owned(), path);
        }
        if livery.thumbnail.is_none() {
            tally.add("livery without a picture".to_owned(), path);
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let game = args.next().ok_or("pass the game folder")?;
    let words: Vec<String> = args.map(|word| word.to_lowercase()).collect();
    let files = Stock(Package::open(Path::new(&game).join("content.kspkg"))?);
    let paths = |extensions: &[&str]| -> Vec<String> {
        let names = (0..files.0.entries().len() as u32).map(|file| files.0.name(file).to_lowercase());
        let mut paths: Vec<_> = names
            .filter(|name| extensions.iter().any(|extension| name.ends_with(extension)))
            .filter(|name| words.iter().all(|word| name.contains(word.as_str())))
            .collect();
        paths.sort_unstable();
        paths
    };

    let cars = Tally::default();
    for path in paths(&[".actor", ".visualcarpreset", ".carfinalstate"]) {
        check_car(&files, &path, &cars);
    }
    cars.print("\ncars");

    let meshes = Tally::default();
    let paths = paths(&[".mesh"]);
    let totals = paths
        .par_iter()
        .map(|path| check_mesh(&files, path, &meshes))
        .reduce(|| [0; 3], |a, b| std::array::from_fn(|at| a[at] + b[at]));
    println!(
        "\n{} meshes: {} levels, {} vertices, {} triangles",
        paths.len(),
        totals[0],
        totals[1],
        totals[2]
    );
    meshes.print("");
    Ok(())
}
