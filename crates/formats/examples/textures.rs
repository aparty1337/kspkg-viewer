//! Checks that every texture header of an installed game matches its pixel data, and writes the
//! textures whose path contains one of the given words as PNG to the current folder.
//!
//! `cargo run --release -p formats --example textures -- "<game folder>" [word...]`

use std::collections::BTreeMap;
use std::path::Path;

use formats::texture::Texture;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let game = args.next().ok_or("pass the game folder")?;
    let words: Vec<String> = args.collect();
    let package = kspkg::Package::open(Path::new(&game).join("content.kspkg"))?;
    let mut seen: BTreeMap<String, (u32, String)> = BTreeMap::new();
    for file in 0..package.entries().len() as u32 {
        let name = package.name(file);
        if !name.ends_with(".texture") {
            continue;
        }
        let actual =
            package.find(&format!("{name}mips")).map(|mips| (mips, package.entry(mips).size as usize));
        let kind = match (Texture::parse(&package.read(file)?), actual) {
            (Err(error), _) => format!("ERROR {error}"),
            (Ok(_), None) => "ERROR no pixel data".to_owned(),
            (Ok(texture), Some((mips, actual))) => {
                if words.iter().any(|word| name.contains(word.as_str())) {
                    let png = texture.to_png(&package.read(mips)?)?;
                    std::fs::write(format!("{}.png", name.rsplit('\\').next().unwrap()), png)?;
                }
                let fits = if texture.data_len() == Some(actual) { "ok" } else { "SIZE DIFFERS" };
                format!(
                    "{fits} {:12} tiled {:5} volume {:5} cube {:5} layers {}",
                    texture.format.name(),
                    texture.is_tiled(),
                    texture.volume,
                    texture.cubemap,
                    if texture.layers > 1 { "many" } else { "1" },
                )
            }
        };
        let entry = seen.entry(kind).or_insert_with(|| (0, name.to_owned()));
        entry.0 += 1;
    }
    seen.iter().for_each(|(kind, (count, name))| println!("{count:6} {kind}  {name}"));
    Ok(())
}
