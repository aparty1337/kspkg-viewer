//! Builds the pack with every language from an installed game and reports whether the game would
//! use it.
//!
//! `cargo run --release -p formats --example language_pack -- "<game folder>" <output.kspkg>`

use std::path::Path;
use std::time::{Duration, Instant};

use formats::localization::{LANGUAGES, pack};
use kspkg::mount::Stack;
use kspkg::{Package, PackageBuilder, Source};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let game = args.next().ok_or("pass the game folder")?;
    let target = args.next().ok_or("pass the output file")?;
    let stock = Package::open(Path::new(&game).join("content.kspkg"))?;
    let codes: Vec<String> = LANGUAGES.iter().map(|language| language.code.to_owned()).collect();

    let mut builder = PackageBuilder::default();
    for (name, data) in pack(&codes, |path| stock.read(stock.find(path)?).ok())? {
        builder.add(&name, Source::Bytes(data))?;
    }
    let stack = Stack { before: vec![stock.table()?], after: Vec::new() };
    let started = Instant::now();
    let built = builder.write(Path::new(&target), &stack, Duration::from_secs(10), |_| true)?;
    println!("{built:?} in {:?}", started.elapsed());
    Ok(())
}
