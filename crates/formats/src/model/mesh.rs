//! `.mesh` files: vertex streams, sections and bones of every level of detail.

use std::ops::Range;

use serde::Serialize;

use super::message::Message;
use super::{Files, ModelError, read};
use crate::wire::varint;

const UV_FIELDS: [u32; 4] = [7, 14, 15, 16];
/// Bone of a vertex that has none.
const NO_BONE: u16 = u16::MAX;

/// The structure of a mesh; vertex data stays in the file.
#[derive(Debug)]
pub struct Mesh {
    pub lods: Vec<Lod>,
}

#[derive(Debug)]
pub struct Lod {
    distance: f32,
    pub batches: Vec<Batch>,
    pub bones: Vec<Bone>,
    vertices: usize,
}

/// A section as the file describes it.
#[derive(Debug)]
pub struct Batch {
    pub name: String,
    pub material: String,
    start: usize,
    count: usize,
}

#[derive(Debug)]
pub struct Bone {
    pub name: String,
    pub parent: String,
    /// Relative to the parent; row vectors, so the translation comes last.
    pub matrix: [f32; 16],
}

impl Mesh {
    pub fn parse(data: &[u8]) -> Result<Self, ModelError> {
        let mesh = Message::new(data)?;
        let lods = mesh.messages(5).map(|lod| Lod::parse(&lod?)).collect::<Result<Vec<_>, _>>()?;
        if lods.is_empty() {
            return Err(ModelError::Unsupported("the mesh is empty"));
        }
        Ok(Self { lods })
    }

    /// Entries in the lists that a scene has for this mesh.
    pub fn sections(&self) -> usize {
        self.lods.iter().map(|lod| 1 + lod.batches.len()).sum()
    }

    pub fn summary(&self) -> Vec<super::Lod> {
        let lods = self.lods.iter().map(|lod| super::Lod {
            distance: lod.distance,
            vertices: lod.vertices,
            triangles: lod.batches.iter().map(|batch| batch.count / 3).sum(),
        });
        lods.collect()
    }
}

impl Lod {
    fn parse(lod: &Message) -> Result<Self, ModelError> {
        // Every index takes at least one byte, which bounds the numbers below.
        let indices = stream(lod, 11)?.len() as u64;
        let batches = lod.messages(4).map(|batch| {
            let batch = batch?;
            let (start, count) = (batch.number(2), batch.number(3));
            let inside = start.checked_add(count).is_some_and(|end| end <= indices);
            if !inside || count % 3 != 0 {
                return Err(ModelError::Section(batch.text(1).to_owned()));
            }
            Ok(Batch {
                name: batch.text(1).to_owned(),
                material: batch.text(4).to_owned(),
                start: start as usize,
                count: count as usize,
            })
        });
        let bones = lod.messages(12).map(|bone| {
            let bone = bone?;
            Ok(Bone {
                name: bone.text(1).to_owned(),
                parent: bone.text(2).to_owned(),
                matrix: bone.vector(3)?,
            })
        });
        Ok(Self {
            distance: lod.float(3),
            batches: batches.collect::<Result<_, ModelError>>()?,
            bones: bones.collect::<Result<_, ModelError>>()?,
            vertices: stream(lod, 5)?.len() / 12,
        })
    }
}

/// Bytes of a packed field.
fn stream(lod: &Message, number: u32) -> Result<Range<usize>, ModelError> {
    let mut chunks = lod.ranges(number).filter(|range| !range.is_empty());
    let range = chunks.next().unwrap_or(0..0);
    match chunks.next() {
        Some(_) => Err(ModelError::Unsupported("a vertex stream of the mesh is split up")),
        None => Ok(range),
    }
}

/// Where everything is in the payload of [`geometry`]. Offsets are bytes; `f32`, `u32` and `u16`
/// arrays are aligned to 4 bytes, little-endian and tightly packed, with one entry per vertex.
#[derive(Debug, Serialize)]
pub struct Geometry {
    pub vertices: usize,
    /// 3 x `f32`
    pub position: usize,
    /// 3 x `f32`
    pub normal: Option<usize>,
    /// 4 x `f32`; the bitangent is `cross(normal, tangent.xyz) * tangent.w`.
    pub tangent: Option<usize>,
    /// 2 x `f32` for every texture coordinate set that is in use.
    pub uv: [Option<usize>; 4],
    /// 4 x `f32`
    pub color: Option<usize>,
    /// `u16` index into `bones` of the bone with the most influence, 65535 for none.
    pub bone: Option<usize>,
    pub bones: Vec<String>,
    /// `u32`, three per triangle.
    pub index: usize,
    pub indices: usize,
    pub sections: Vec<Section>,
    pub min: [f32; 3],
    pub max: [f32; 3],
}

/// A run of indices drawn with one material.
#[derive(Debug, Serialize)]
pub struct Section {
    pub name: String,
    pub start: usize,
    pub count: usize,
}

/// Vertex and index data of one level of detail, ready to upload.
pub fn geometry(files: &dyn Files, path: &str, lod: usize) -> Result<(Geometry, Vec<u8>), ModelError> {
    let data = read(files, path)?;
    let mesh = Message::new(&data)?;
    let lods = mesh.ranges(5).count();
    let lod = mesh.messages(5).nth(lod).ok_or(ModelError::Lod(lods))??;
    let Lod { batches, bones, vertices, .. } = Lod::parse(&lod)?;

    let mut payload = Vec::new();
    let mut copy = |number, components: usize, name| -> Result<Option<usize>, ModelError> {
        let range = stream(&lod, number)?;
        if range.is_empty() {
            return Ok(None);
        }
        if range.len() != vertices * components * 4 {
            return Err(ModelError::Stream { stream: name, vertices });
        }
        let bytes = &data[range];
        // Streams that a mesh does not use are filled with zeros.
        if number != 5 && bytes.iter().all(|&byte| byte == 0) {
            return Ok(None);
        }
        let at = payload.len();
        payload.extend_from_slice(bytes);
        Ok(Some(at))
    };
    let position = copy(5, 3, "positions")?.ok_or(ModelError::Unsupported("this level has no vertices"))?;
    let normal = copy(6, 3, "normals")?;
    let tangent = copy(8, 4, "tangents")?;
    let mut uv = [None; 4];
    for (slot, number) in uv.iter_mut().zip(UV_FIELDS) {
        *slot = copy(number, 2, "texture coordinates")?;
    }
    let color = copy(13, 4, "colours")?;

    let index = payload.len();
    let indices = read_indices(&data, &lod, vertices, &mut payload)?;
    let sections = batches.into_iter().map(|Batch { name, start, count, .. }| {
        if start + count > indices {
            Err(ModelError::Section(name))
        } else {
            Ok(Section { name, start, count })
        }
    });
    let sections = sections.collect::<Result<_, _>>()?;

    let bone = (bones.len() > 1).then_some(payload.len());
    if bone.is_some() {
        write_bones(&data, &lod, vertices, bones.len(), &mut payload)?;
    }

    let (mut min, mut max) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
    for point in payload[position..][..vertices * 12].chunks_exact(12) {
        for axis in 0..3 {
            let value = float_at(point, axis);
            min[axis] = min[axis].min(value);
            max[axis] = max[axis].max(value);
        }
    }
    let bones = bones.into_iter().map(|bone| bone.name).collect();
    let geometry = Geometry {
        vertices,
        position,
        normal,
        tangent,
        uv,
        color,
        bone,
        bones,
        index,
        indices,
        sections,
        min,
        max,
    };
    Ok((geometry, payload))
}

fn read_indices(
    data: &[u8],
    lod: &Message,
    vertices: usize,
    payload: &mut Vec<u8>,
) -> Result<usize, ModelError> {
    let Range { start: mut at, end } = stream(lod, 11)?;
    let start = payload.len();
    // An index takes at least one byte in the file and four in the payload.
    payload.reserve(data[at..end].iter().filter(|&&byte| byte < 0x80).count() * 4);
    while at < end {
        let index = varint(&data[..end], &mut at)?;
        if index >= vertices as u64 {
            return Err(ModelError::Index { index, vertices });
        }
        payload.extend_from_slice(&(index as u32).to_le_bytes());
    }
    Ok((payload.len() - start) / 4)
}

fn write_bones(
    data: &[u8],
    lod: &Message,
    vertices: usize,
    bones: usize,
    payload: &mut Vec<u8>,
) -> Result<(), ModelError> {
    let (weights, joints) = (stream(lod, 9)?, stream(lod, 10)?);
    if weights.len() != vertices * 16 || joints.len() != vertices * 16 {
        return Err(ModelError::Stream { stream: "bone weights", vertices });
    }
    let vertices = data[weights].chunks_exact(16).zip(data[joints].chunks_exact(16));
    for (weights, joints) in vertices {
        let heaviest = (0..4).max_by(|&a, &b| float_at(weights, a).total_cmp(&float_at(weights, b)));
        let bone = heaviest.map_or(-1.0, |at| float_at(joints, at));
        let known = bone >= 0.0 && (bone as usize) < bones.min(usize::from(NO_BONE));
        payload.extend_from_slice(&if known { bone as u16 } else { NO_BONE }.to_le_bytes());
    }
    Ok(())
}

fn float_at(bytes: &[u8], at: usize) -> f32 {
    f32::from_le_bytes([bytes[at * 4], bytes[at * 4 + 1], bytes[at * 4 + 2], bytes[at * 4 + 3]])
}
