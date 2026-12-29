use std::collections::BTreeSet;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};

use formats::texture::Texture;
use kspkg::{ExtractError, Package, replace_file, safe_join};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use tauri::State;
use tauri::ipc::Channel;

use crate::error::{Error, Result};
use crate::game::PACKAGE;
use crate::jobs::Job;
use crate::state::{App, Open};

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Selection {
    Files(Vec<u32>),
    Dir(u32),
    Query(String),
}

#[derive(Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum TextureOutput {
    Original,
    Png,
    Dds,
}

#[derive(Serialize, Default)]
pub struct Extracted {
    files: u32,
    bytes: u64,
    failed: Vec<Failure>,
    cancelled: bool,
}

#[derive(Serialize)]
struct Failure {
    path: String,
    error: String,
}

#[tauri::command(async)]
#[allow(clippy::too_many_arguments)]
pub fn extract(
    app: State<App>,
    job: u32,
    progress: Channel<u64>,
    package: u32,
    selection: Selection,
    target: PathBuf,
    textures: TextureOutput,
) -> Result<Extracted> {
    let open = app.package(package)?;
    let files = selection.files(&open)?;
    let package = &open.package;
    // A package may contain a file with the name of the game's own.
    for &file in files.iter().filter(|&&file| package.name(file).ends_with(PACKAGE)) {
        app.protect_game(&safe_join(&target, package.name(file)).unwrap_or_default())?;
    }

    let job = app.jobs.start(job, progress);
    let (raw, converted) = split(package, files, textures);
    app.jobs.run(|| {
        let result = kspkg::extract(package, &raw, &target, |bytes| job.advance(bytes));
        let mut out = Extracted {
            files: result.files,
            bytes: result.bytes,
            failed: result.failed.iter().map(|(file, error)| failure(package, *file, error)).collect(),
            cancelled: result.cancelled,
        };
        if !out.cancelled {
            convert(package, &converted, &target, textures, &job, &mut out);
        }
        Ok(out)
    })
}

impl Selection {
    fn files(self, open: &Open) -> Result<Vec<u32>> {
        match self {
            Self::Files(files) => files.into_iter().map(|file| open.check(file)).collect(),
            Self::Dir(dir) => Ok(open.tree.all_files(open.check_dir(dir)?).to_vec()),
            Self::Query(query) => Ok(open.search(&query).to_vec()),
        }
    }
}

fn failure(package: &Package, file: u32, error: &impl ToString) -> Failure {
    Failure { path: package.name(file).to_owned(), error: error.to_string() }
}

/// Separates `(header, pixels)` pairs that will be written as images from files written as they are.
fn split(package: &Package, files: Vec<u32>, textures: TextureOutput) -> (Vec<u32>, Vec<(u32, u32)>) {
    if textures == TextureOutput::Original {
        return (files, Vec::new());
    }
    let mut raw = Vec::new();
    let mut converted = BTreeSet::new();
    for file in files {
        let name = package.name(file);
        // Either half of a texture stands for both.
        let pair = match name.strip_suffix("mips").unwrap_or(name) {
            header if header.ends_with(".texture") => {
                package.find(header).zip(package.find(&format!("{header}mips")))
            }
            _ => None,
        };
        match pair {
            Some(pair) => _ = converted.insert(pair),
            None => raw.push(file),
        }
    }
    (raw, converted.into_iter().collect())
}

fn convert(
    package: &Package,
    textures: &[(u32, u32)],
    target: &Path,
    output: TextureOutput,
    job: &Job,
    out: &mut Extracted,
) {
    let (files, bytes) = (AtomicU32::new(0), AtomicU64::new(0));
    let failed = Mutex::new(Vec::new());
    let finished = textures.par_iter().try_for_each(|&(header, pixels)| {
        match convert_one(package, header, pixels, target, output) {
            Ok(written) => {
                files.fetch_add(1, Relaxed);
                bytes.fetch_add(written, Relaxed);
            }
            Err(error) => failed.lock().unwrap().push(failure(package, header, &error)),
        }
        job.advance(package.entry(header).size + package.entry(pixels).size).then_some(())
    });
    out.files += files.into_inner();
    out.bytes += bytes.into_inner();
    out.failed.extend(failed.into_inner().unwrap());
    out.cancelled = finished.is_none();
}

fn convert_one(
    package: &Package,
    header: u32,
    pixels: u32,
    target: &Path,
    output: TextureOutput,
) -> Result<u64> {
    let texture = Texture::parse(&package.read(header)?)?;
    let pixels = package.read(pixels)?;
    // A PNG holds one picture, so volumes, cube maps and arrays become DDS files.
    let (data, extension) = match output {
        TextureOutput::Png if texture.layers == 1 => (texture.to_png(&pixels)?, "png"),
        _ => (texture.to_dds(&pixels)?, "dds"),
    };
    // Some textures lie next to a picture of the same name.
    let name = package.name(header);
    let short = format!("{}.{extension}", name.trim_end_matches(".texture"));
    let name = if package.find(&short).is_none() { short } else { format!("{name}.{extension}") };
    let path =
        safe_join(target, &name).ok_or_else(|| Error::NoSuchFile(ExtractError::UnsafePath.to_string()))?;
    fs::create_dir_all(path.parent().unwrap_or(target))?;
    replace_file(&path, |file| file.write_all(&data).map(Some))?;
    Ok(data.len() as u64)
}
