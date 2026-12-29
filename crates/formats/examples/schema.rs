//! Prints messages whose name contains one of the given words.
//!
//! `cargo run --release -p formats --example schema -- "<game folder>" TextureMetadata MeshData`

use std::path::Path;

use formats::schema::{Kind, Schema};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let game = args.next().ok_or("pass the game folder")?;
    let words: Vec<String> = args.collect();
    let schema = Schema::from_executable(&std::fs::read(Path::new(&game).join("AssettoCorsaEVO.exe"))?);
    if words.is_empty() {
        let names: Vec<_> = schema.messages().iter().map(|message| message.name.as_str()).collect();
        println!("{}", names.join(" "));
    }
    let exact = |name: &str| words.iter().any(|word| name == word || name.starts_with(&format!("{word}.")));
    for message in schema.messages().iter().filter(|message| exact(&message.name)) {
        println!("message {}", message.name);
        for field in &message.fields {
            let kind = match field.kind {
                Kind::Message(id) => schema.message(id).name.clone(),
                Kind::Enum(id) => {
                    let item = schema.enumeration(id);
                    let values = (0..64).filter_map(|n| Some(format!("{n}={}", item.value(n)?)));
                    format!("enum {} {{{}}}", item.name, values.collect::<Vec<_>>().join(", "))
                }
                kind => format!("{kind:?}"),
            };
            println!(
                "  {:4} {}{} : {kind}",
                field.number,
                if field.repeated { "[] " } else { "" },
                field.name
            );
        }
    }
    Ok(())
}
