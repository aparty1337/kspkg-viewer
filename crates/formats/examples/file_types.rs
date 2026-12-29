//! Checks `src/file_types.rs` against an installed game: how many bytes of each file type its message
//! explains, and which messages explain more.
//!
//! `cargo run --release -p formats --example file_types -- "<game folder>"`

use std::collections::BTreeMap;
use std::path::Path;

use formats::file_types::message_name;
use formats::schema::Schema;
use rayon::prelude::*;

const NOT_PROTOBUF: &[&str] = &[
    "texturemips",
    "bank",
    "ttf",
    "otf",
    "png",
    "jpg",
    "css",
    "js",
    "html",
    "less",
    "loc",
    "svg",
    "json",
    "md",
    "txt",
    "dds",
    "csv",
    "lut",
    "ini",
    "0",
];

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let game = std::env::args().nth(1).ok_or("pass the game folder")?;
    let game = Path::new(&game);
    let schema = Schema::from_executable(&std::fs::read(game.join("AssettoCorsaEVO.exe"))?);
    println!("// {} messages", schema.messages().len());
    let package = kspkg::Package::open(game.join("content.kspkg"))?;

    let mut types: BTreeMap<String, Vec<u32>> = BTreeMap::new();
    for file in 0..package.entries().len() as u32 {
        let extension = package.name(file).rsplit_once('.').map_or("", |(_, extension)| extension);
        if package.entry(file).size > 0 && !NOT_PROTOBUF.contains(&extension) {
            types.entry(extension.to_owned()).or_default().push(file);
        }
    }
    let mut lines: Vec<_> = types
        .par_iter_mut()
        .map(|(extension, files)| {
            files.sort_by_key(|&file| std::cmp::Reverse(package.entry(file).size.min(200_000)));
            let step = files.len().div_ceil(40);
            let samples: Vec<Vec<u8>> = files
                .iter()
                .step_by(step)
                .filter(|&&file| package.entry(file).size < 30_000_000)
                .map(|&file| package.read(file).unwrap())
                .collect();
            let total: usize = samples.iter().map(Vec::len).sum();
            let coverage = |id| -> Option<usize> {
                samples.iter().map(|data| schema.coverage(data, 0..data.len(), id, 0)).sum()
            };
            let percent = |known: usize| known as f64 * 100.0 / total as f64;
            let current = message_name(extension).map(|name| match schema.find(name) {
                Some(id) => (name, coverage(id).unwrap_or(0)),
                None => (name, 0),
            });
            let threshold = current.map_or(0, |(_, known)| known + total / 50);
            let mut better: Vec<(usize, &str)> = (0..schema.messages().len() as u32)
                .into_par_iter()
                .filter_map(|id| Some((coverage(id)?, schema.message(id).name.as_str())))
                .filter(|&(known, _)| known > threshold)
                .collect();
            better.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(b.1)));
            let better: Vec<String> = better
                .iter()
                .take(4)
                .map(|&(known, name)| format!("{name} {:.1}%", percent(known)))
                .collect();
            let current =
                current.map_or("-".to_owned(), |(name, known)| format!("{name} {:.1}%", percent(known)));
            format!("{extension:36} {:6} files  {current:44} better: {}", files.len(), better.join(", "))
        })
        .collect();
    lines.sort();
    lines.iter().for_each(|line| println!("{line}"));
    Ok(())
}
