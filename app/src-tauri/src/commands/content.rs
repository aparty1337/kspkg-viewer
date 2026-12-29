use std::ops::Range;
use std::sync::Arc;

use formats::decode::Node;
use formats::file_types::message_name;
use formats::model::{self, Files, Scene};
use formats::schema::{MessageId, Schema};
use formats::texture::{Format, Texture, TextureError};
use serde::Serialize;
use tauri::State;
use tauri::ipc::Response;

use crate::error::{Error, Result};
use crate::frame::frame;
use crate::state::{App, Open};

#[tauri::command(async)]
pub fn read_file(
    app: State<App>,
    package: u32,
    file: u32,
    start: u64,
    length: Option<u64>,
) -> Result<Response> {
    let open = app.package(package)?;
    let size = open.package.entry(open.check(file)?).size;
    let start = start.min(size);
    let mut data = vec![0; length.map_or(size - start, |length| length.min(size - start)) as usize];
    open.package.read_at(file, start, &mut data)?;
    Ok(Response::new(data))
}

#[derive(Serialize)]
pub struct FoundText {
    offset: usize,
    text: String,
}

#[derive(Serialize)]
pub struct FoundTexts {
    strings: Vec<FoundText>,
    /// There are more than fit into one answer.
    truncated: bool,
}

/// Readable text inside a binary file.
#[tauri::command(async)]
pub fn strings(app: State<App>, package: u32, file: u32) -> Result<FoundTexts> {
    const MIN: usize = 5;
    const MAX_FOUND: usize = 50_000;
    const MAX_TEXT: usize = 500;
    let open = app.package(package)?;
    let data = open.data(open.check(file)?)?;
    let mut offset = 0;
    let runs = data.split(|&byte| !(b' '..=b'~').contains(&byte)).filter_map(|run| {
        let at = offset;
        offset += run.len() + 1;
        (run.len() >= MIN).then(|| FoundText {
            offset: at,
            text: run.iter().take(MAX_TEXT).map(|&byte| char::from(byte)).collect(),
        })
    });
    let mut strings: Vec<FoundText> = runs.take(MAX_FOUND + 1).collect();
    let truncated = strings.len() > MAX_FOUND;
    strings.truncate(MAX_FOUND);
    Ok(FoundTexts { strings, truncated })
}

#[derive(Serialize)]
pub struct Decoded {
    type_name: Option<String>,
    nodes: Vec<Node>,
    /// The message has more fields than fit into one answer.
    truncated: bool,
}

/// Decodes a file, or the nested message of the given type at `range`.
#[tauri::command(async)]
pub fn decode_file(
    app: State<App>,
    package: u32,
    file: u32,
    range: Option<Range<usize>>,
    r#type: Option<u32>,
) -> Result<Decoded> {
    const MAX_NODES: usize = 200_000;
    let open = app.package(package)?;
    let data = open.data(open.check(file)?)?;
    let schema = app.schema()?;
    let message = match &range {
        Some(_) => r#type.filter(|&id| (id as usize) < schema.messages().len()),
        None => message_in(&schema, open.package.name(file)),
    };
    let range = range.filter(|range| range.start <= range.end && range.end <= data.len());
    let decoded = schema.decode(&data, range.unwrap_or(0..data.len()), message);
    let mut nodes: Vec<Node> = decoded.take(MAX_NODES + 1).collect::<std::result::Result<_, _>>()?;
    let truncated = nodes.len() > MAX_NODES;
    nodes.truncate(MAX_NODES);
    let type_name = message.map(|id| schema.message(id).name.clone());
    Ok(Decoded { type_name, nodes, truncated })
}

fn message_in(schema: &Schema, path: &str) -> Option<MessageId> {
    let extension = path.rsplit_once('.').map_or("", |(_, extension)| extension);
    message_name(&extension.to_lowercase()).and_then(|name| schema.find(name))
}

/// A decoded file as text, for comparing versions.
#[tauri::command(async)]
pub fn decode_text(app: State<App>, package: u32, file: u32) -> Result<String> {
    const LIMIT: usize = 4 << 20;
    let open = app.package(package)?;
    let data = open.package.read(open.check(file)?)?;
    let schema = app.schema()?;
    Ok(schema.print(&data, message_in(&schema, open.package.name(file)), LIMIT)?)
}

#[derive(Serialize)]
struct TextureHeader {
    width: usize,
    height: usize,
    mips: usize,
    layers: usize,
    volume: bool,
    format: &'static str,
    encoding: &'static str,
    srgb: bool,
    levels: Vec<LevelHeader>,
}

#[derive(Serialize)]
struct LevelHeader {
    width: usize,
    height: usize,
    offset: usize,
    length: usize,
}

/// Pixels of one layer: the largest mip that fits `max_side`, and the smaller ones with `all_mips`.
#[tauri::command(async)]
pub fn texture(
    app: State<App>,
    package: u32,
    path: &str,
    layer: usize,
    max_side: usize,
    all_mips: bool,
) -> Result<Response> {
    let find = |path: &str| -> Result<(Arc<Open>, u32)> {
        let (package, file) = app.find(package, path).ok_or_else(|| Error::NoSuchFile(path.to_owned()))?;
        Ok((app.package(package)?, file))
    };
    let (open, header) = find(path)?;
    let texture = Texture::parse(&open.package.read(header)?)?;
    let (open, pixels) = find(&format!("{path}mips"))?;

    let fits = |&mip: &usize| {
        let (width, height) = texture.size(mip);
        width.max(height) <= max_side
    };
    let first = (0..texture.mips).find(fits).unwrap_or(texture.mips - 1);
    let last = if all_mips { texture.mips - 1 } else { first };
    let compressed = texture.format.is_compressed();
    let mut offset = 0;
    let levels = (first..=last).map(|mip| {
        let (width, height) = texture.size(mip);
        let length = if compressed { texture.level_len(mip) } else { width * height * 4 };
        offset += length;
        LevelHeader { width, height, offset: offset - length, length }
    });
    let header = TextureHeader {
        width: texture.width,
        height: texture.height,
        mips: texture.mips,
        layers: texture.layers,
        volume: texture.volume,
        format: texture.format.name(),
        encoding: match texture.format {
            Format::Bc1 | Format::Bc1Srgb => "bc1",
            Format::Bc3 | Format::Bc3Srgb => "bc3",
            Format::Bc4 => "bc4",
            Format::Bc5 => "bc5",
            Format::Bc6h => "bc6h",
            Format::Bc7 | Format::Bc7Srgb => "bc7",
            _ => "rgba8",
        },
        srgb: texture.format.is_srgb(),
        levels: levels.collect(),
    };

    let mut out = frame(&header)?;
    for mip in first..=last {
        let span = texture.span(mip, layer)?;
        let actual = open.package.entry(pixels).size as usize;
        if span.end > actual {
            return Err(TextureError::Truncated { expected: span.end, actual }.into());
        }
        let mut data = vec![0; span.len()];
        open.package.read_at(pixels, span.start as u64, &mut data)?;
        let level = texture.assemble(mip, &data);
        match compressed {
            true => out.extend_from_slice(&level.data),
            false => out.extend(texture.decode(&level)),
        }
    }
    Ok(Response::new(out))
}

/// Reads files across all open packages, the given one first.
struct OpenFiles<'a> {
    app: &'a App,
    package: u32,
}

impl Files for OpenFiles<'_> {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        let (package, file) = self.app.find(self.package, path)?;
        self.app.package(package).ok()?.package.read(file).ok()
    }
}

#[tauri::command(async)]
pub fn model_scene(app: State<App>, package: u32, path: &str) -> Result<Scene> {
    Ok(model::scene(&OpenFiles { app: &app, package }, path)?)
}

#[tauri::command(async)]
pub fn model_geometry(app: State<App>, package: u32, path: &str, lod: usize) -> Result<Response> {
    let (header, payload) = model::geometry(&OpenFiles { app: &app, package }, path, lod)?;
    let mut out = frame(&header)?;
    out.extend(payload);
    Ok(Response::new(out))
}
