//! `.texture` headers and the pixel data in their `.texturemips`.
//!
//! Most textures are stored the way the GPU wants them for partial residency: each mip is cut into
//! tiles and every tile fills one 64 KiB page. [`Texture::level`] puts the rows back in order.

use std::ops::Range;

use rayon::prelude::*;

use crate::wire::{Fields, Malformed, Raw, varint};

const PAGE: usize = 0x1_0000;
const MAX_SIDE: usize = 1 << 15;

#[derive(Debug, thiserror::Error)]
pub enum TextureError {
    #[error(transparent)]
    Malformed(#[from] Malformed),
    #[error("pixel format {0} is not supported")]
    Format(u32),
    #[error("the header describes an impossible size")]
    Size,
    #[error("the pixel data is {actual} bytes long, {expected} expected")]
    Truncated { expected: usize, actual: usize },
    #[error("cannot write the image: {0}")]
    Png(#[from] png::EncodingError),
}

/// Pixel formats found in stock packages, numbered like the game's `PixelFormat`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum Format {
    R8 = 1,
    Rgba8 = 2,
    Rgba8Srgb = 3,
    Bgra8 = 5,
    Bgra8Srgb = 6,
    Rg16Float = 8,
    Rgba16Float = 9,
    R32Float = 10,
    Rgba32Float = 11,
    Bc1 = 12,
    Bc1Srgb = 13,
    Bc3 = 16,
    Bc3Srgb = 17,
    Rgba16 = 25,
    Bc6h = 26,
    Bc4 = 27,
    R16 = 28,
    Rg11b10Float = 30,
    Bc7 = 33,
    Bc7Srgb = 34,
    Bc5 = 35,
    R32Uint = 37,
}

impl Format {
    const ALL: [Self; 22] = [
        Self::R8,
        Self::Rgba8,
        Self::Rgba8Srgb,
        Self::Bgra8,
        Self::Bgra8Srgb,
        Self::Rg16Float,
        Self::Rgba16Float,
        Self::R32Float,
        Self::Rgba32Float,
        Self::Bc1,
        Self::Bc1Srgb,
        Self::Bc3,
        Self::Bc3Srgb,
        Self::Rgba16,
        Self::Bc6h,
        Self::Bc4,
        Self::R16,
        Self::Rg11b10Float,
        Self::Bc7,
        Self::Bc7Srgb,
        Self::Bc5,
        Self::R32Uint,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::R8 => "R8",
            Self::Rgba8 => "RGBA8",
            Self::Rgba8Srgb => "RGBA8 sRGB",
            Self::Bgra8 => "BGRA8",
            Self::Bgra8Srgb => "BGRA8 sRGB",
            Self::Rg16Float => "RG16F",
            Self::Rgba16Float => "RGBA16F",
            Self::R32Float => "R32F",
            Self::Rgba32Float => "RGBA32F",
            Self::Bc1 => "BC1",
            Self::Bc1Srgb => "BC1 sRGB",
            Self::Bc3 => "BC3",
            Self::Bc3Srgb => "BC3 sRGB",
            Self::Rgba16 => "RGBA16",
            Self::Bc6h => "BC6H",
            Self::Bc4 => "BC4",
            Self::R16 => "R16",
            Self::Rg11b10Float => "RG11B10F",
            Self::Bc7 => "BC7",
            Self::Bc7Srgb => "BC7 sRGB",
            Self::Bc5 => "BC5",
            Self::R32Uint => "R32UI",
        }
    }

    /// Pixels along one side of a block.
    fn block(self) -> usize {
        match self {
            Self::Bc1 | Self::Bc1Srgb | Self::Bc3 | Self::Bc3Srgb => 4,
            Self::Bc4 | Self::Bc5 | Self::Bc6h | Self::Bc7 | Self::Bc7Srgb => 4,
            _ => 1,
        }
    }

    pub fn is_compressed(self) -> bool {
        self.block() == 4
    }

    pub fn is_srgb(self) -> bool {
        matches!(self, Self::Rgba8Srgb | Self::Bgra8Srgb | Self::Bc1Srgb | Self::Bc3Srgb | Self::Bc7Srgb)
    }

    /// Bytes per block, or per pixel for uncompressed formats.
    fn block_bytes(self) -> usize {
        match self {
            Self::R8 => 1,
            Self::R16 => 2,
            Self::Bc1 | Self::Bc1Srgb | Self::Bc4 | Self::Rgba16 | Self::Rgba16Float => 8,
            Self::Bc3 | Self::Bc3Srgb | Self::Bc5 | Self::Bc6h | Self::Bc7 | Self::Bc7Srgb => 16,
            Self::Rgba32Float => 16,
            _ => 4,
        }
    }

    fn dxgi(self) -> u32 {
        match self {
            Self::R8 => 61,
            Self::Rgba8 => 28,
            Self::Rgba8Srgb => 29,
            Self::Bgra8 => 87,
            Self::Bgra8Srgb => 91,
            Self::Rg16Float => 34,
            Self::Rgba16Float => 10,
            Self::R32Float => 41,
            Self::Rgba32Float => 2,
            Self::Bc1 => 71,
            Self::Bc1Srgb => 72,
            Self::Bc3 => 77,
            Self::Bc3Srgb => 78,
            Self::Rgba16 => 11,
            Self::Bc6h => 95,
            Self::Bc4 => 80,
            Self::R16 => 56,
            Self::Rg11b10Float => 26,
            Self::Bc7 => 98,
            Self::Bc7Srgb => 99,
            Self::Bc5 => 83,
            Self::R32Uint => 42,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Texture {
    pub width: usize,
    pub height: usize,
    pub mips: usize,
    /// Depth of a volume, or the number of array slices.
    pub layers: usize,
    pub volume: bool,
    pub cubemap: bool,
    pub format: Format,
    tiling: Option<Tiling>,
}

#[derive(Debug, Clone, Default)]
struct Tiling {
    width: usize,
    height: usize,
    /// First page of every mip, for one array slice after the other.
    offsets: Vec<usize>,
}

/// One mip of one layer, rows tightly packed.
#[derive(Debug, Clone)]
pub struct Level {
    pub width: usize,
    pub height: usize,
    pub data: Vec<u8>,
}

impl Texture {
    pub fn parse(header: &[u8]) -> Result<Self, TextureError> {
        let (mut width, mut height, mut mips, mut layers, mut format) = (0, 1, 1, 1, 0);
        let (mut cubemap, mut volume, mut tiled, mut tiling) = (false, false, false, None);
        for field in Fields::new(header, 0..header.len()) {
            match field? {
                (1, Raw::Varint(value)) => width = value as usize,
                (2, Raw::Varint(value)) => height = value as usize,
                (3, Raw::Varint(value)) => mips = value as usize,
                (4, Raw::Varint(value)) => format = value as u32,
                (6, Raw::Varint(value)) => layers = value as usize,
                (7, Raw::Varint(value)) => cubemap = value != 0,
                (8, Raw::Varint(value)) => volume = value != 0,
                (13, Raw::Varint(value)) => tiled = value != 0,
                (12, Raw::Bytes(range)) => tiling = Some(Tiling::parse(header, range)?),
                _ => {}
            }
        }
        let known = Format::ALL.into_iter().find(|&known| known as u32 == format);
        let sides = [width, height, layers];
        if sides.iter().any(|side| !(1..=MAX_SIDE).contains(side)) || !(1..=16).contains(&mips) {
            return Err(TextureError::Size);
        }
        // Some headers keep a tile table for data that is not tiled.
        let tiling = tiling.filter(|tiling| tiled && !tiling.offsets.is_empty());
        let format = known.ok_or(TextureError::Format(format))?;
        if tiling.as_ref().is_some_and(|tiling| !tiling.fits(format)) {
            return Err(TextureError::Size);
        }
        Ok(Self { width, height, mips, layers, volume, cubemap, format, tiling })
    }

    pub fn is_tiled(&self) -> bool {
        self.tiling.is_some()
    }

    /// Width and height of a mip.
    pub fn size(&self, mip: usize) -> (usize, usize) {
        ((self.width >> mip).max(1), (self.height >> mip).max(1))
    }

    /// Layers a mip has; volumes get thinner with every mip.
    fn layers_at(&self, mip: usize) -> usize {
        if self.volume { (self.layers >> mip).max(1) } else { self.layers }
    }

    /// Bytes per row and rows, counted in blocks.
    fn rows(&self, mip: usize) -> (usize, usize) {
        let (width, height) = self.size(mip);
        let block = self.format.block();
        (width.div_ceil(block) * self.format.block_bytes(), height.div_ceil(block))
    }

    /// Byte length of the `.texturemips` this header describes; `None` when it makes no sense.
    pub fn data_len(&self) -> Option<usize> {
        let last = self.mips - 1;
        self.span(last, self.layers_at(last) - 1).ok().map(|span| span.end)
    }

    /// Bytes of one layer of a mip with its rows in order.
    pub fn level_len(&self, mip: usize) -> usize {
        let (row, rows) = self.rows(mip);
        row * rows
    }

    fn tiles(&self, tiling: &Tiling, mip: usize) -> (usize, usize) {
        let (width, height) = self.size(mip);
        (width.div_ceil(tiling.width), height.div_ceil(tiling.height))
    }

    /// Where one mip of one layer is stored in the `.texturemips`.
    pub fn span(&self, mip: usize, layer: usize) -> Result<Range<usize>, TextureError> {
        if mip >= self.mips || layer >= self.layers_at(mip) {
            return Err(TextureError::Size);
        }
        if let Some(tiling) = &self.tiling {
            let page = *tiling.offsets.get(layer * self.mips + mip).ok_or(TextureError::Size)?;
            let (columns, rows) = self.tiles(tiling, mip);
            let start = page.checked_mul(PAGE).ok_or(TextureError::Size)?;
            let end = start.checked_add(columns * rows * PAGE).ok_or(TextureError::Size)?;
            return Ok(start..end);
        }
        let start = if self.volume {
            let above: usize = (0..mip).map(|mip| self.level_len(mip) * self.layers_at(mip)).sum();
            above + self.level_len(mip) * layer
        } else {
            let slice: usize = (0..self.mips).map(|mip| self.level_len(mip)).sum();
            slice * layer + (0..mip).map(|mip| self.level_len(mip)).sum::<usize>()
        };
        Ok(start..start + self.level_len(mip))
    }

    /// Extracts one mip of one layer.
    pub fn level(&self, data: &[u8], mip: usize, layer: usize) -> Result<Level, TextureError> {
        let span = self.span(mip, layer)?;
        let (expected, actual) = (span.end, data.len());
        let data = data.get(span).ok_or(TextureError::Truncated { expected, actual })?;
        Ok(self.assemble(mip, data))
    }

    /// Puts the rows of a mip in order, given the bytes at its [`span`](Self::span).
    pub fn assemble(&self, mip: usize, data: &[u8]) -> Level {
        let (width, height) = self.size(mip);
        let Some(tiling) = &self.tiling else { return Level { width, height, data: data.to_vec() } };
        let (row, rows) = self.rows(mip);
        let (columns, _) = self.tiles(tiling, mip);
        let tile_pitch = tiling.pitch(self.format);
        let tile_height = tiling.height / self.format.block();
        let mut out = vec![0; row * rows];
        for (y, out) in out.chunks_exact_mut(row).enumerate() {
            let tile_row = y / tile_height * columns;
            for (column, out) in out.chunks_mut(tile_pitch).enumerate() {
                let at = (tile_row + column) * PAGE + y % tile_height * tile_pitch;
                out.copy_from_slice(&data[at..at + out.len()]);
            }
        }
        Level { width, height, data: out }
    }

    /// Decodes a level to 8-bit RGBA. Values outside 0..1 are clamped.
    pub fn decode(&self, level: &Level) -> Vec<u8> {
        let (width, height) = (level.width, level.height);
        let mut out = vec![0; width * height * 4];
        if width * height == 0 {
            return out;
        }
        let row = level.data.len() / height.div_ceil(self.format.block());
        if self.format.is_compressed() {
            out.par_chunks_mut(width * 16).zip(level.data.par_chunks(row)).for_each(|(out, blocks)| {
                for (x, block) in blocks.chunks_exact(self.format.block_bytes()).enumerate() {
                    let pixels = decode_block(self.format, block);
                    for (out, pixels) in out.chunks_mut(width * 4).zip(pixels.chunks_exact(16)) {
                        let out = &mut out[x * 16..];
                        let count = out.len().min(16);
                        out[..count].copy_from_slice(&pixels[..count]);
                    }
                }
            });
        } else {
            let pixels = level.data.chunks_exact(self.format.block_bytes());
            for (out, pixel) in out.chunks_exact_mut(4).zip(pixels) {
                out.copy_from_slice(&decode_pixel(self.format, pixel));
            }
        }
        out
    }

    pub fn to_png(&self, data: &[u8]) -> Result<Vec<u8>, TextureError> {
        let level = self.level(data, 0, 0)?;
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, level.width as u32, level.height as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        encoder.write_header()?.write_image_data(&self.decode(&level))?;
        Ok(out)
    }

    /// The whole texture as a DDS file, in its original pixel format.
    pub fn to_dds(&self, data: &[u8]) -> Result<Vec<u8>, TextureError> {
        let mut out = Vec::with_capacity(148 + data.len());
        let mut words = [0_u32; 37];
        words[0] = u32::from_le_bytes(*b"DDS ");
        words[1] = 124;
        // Caps, height, width, pixel format, mip count, depth.
        words[2] = 0x2_1007 | if self.volume { 0x80_0000 } else { 0 };
        words[3] = self.height as u32;
        words[4] = self.width as u32;
        words[6] = if self.volume { self.layers as u32 } else { 0 };
        words[7] = self.mips as u32;
        words[19] = 32;
        words[20] = 4;
        words[21] = u32::from_le_bytes(*b"DX10");
        words[27] = 0x40_1008;
        words[28] = match (self.cubemap, self.volume) {
            (true, _) => 0xFE00,
            (_, true) => 0x20_0000,
            _ => 0,
        };
        words[32] = self.format.dxgi();
        words[33] = if self.volume { 4 } else { 3 };
        words[34] = if self.cubemap { 4 } else { 0 };
        words[35] = match (self.volume, self.cubemap) {
            (true, _) => 1,
            (_, true) => self.layers.div_ceil(6) as u32,
            _ => self.layers as u32,
        };
        out.extend(words.iter().flat_map(|word| word.to_le_bytes()));
        if self.volume {
            for mip in 0..self.mips {
                for layer in 0..self.layers_at(mip) {
                    out.extend(self.level(data, mip, layer)?.data);
                }
            }
        } else {
            for layer in 0..self.layers {
                for mip in 0..self.mips {
                    out.extend(self.level(data, mip, layer)?.data);
                }
            }
        }
        Ok(out)
    }
}

impl Tiling {
    /// Bytes per row of blocks in a tile.
    fn pitch(&self, format: Format) -> usize {
        self.width / format.block() * format.block_bytes()
    }

    /// Whether a tile consists of whole blocks and fits into its page.
    fn fits(&self, format: Format) -> bool {
        let sides = [self.width, self.height];
        sides.iter().all(|&side| (1..=MAX_SIDE).contains(&side) && side.is_multiple_of(format.block()))
            && self.pitch(format) * (self.height / format.block()) <= PAGE
    }

    fn parse(data: &[u8], range: Range<usize>) -> Result<Self, Malformed> {
        let mut tiling = Self::default();
        for field in Fields::new(data, range) {
            match field? {
                (1, Raw::Varint(value)) => tiling.width = value as usize,
                (2, Raw::Varint(value)) => tiling.height = value as usize,
                (4, Raw::Varint(value)) => tiling.offsets.push(value as usize),
                (4, Raw::Bytes(range)) => {
                    let mut at = range.start;
                    while at < range.end {
                        tiling.offsets.push(varint(&data[..range.end], &mut at)? as usize);
                    }
                }
                _ => {}
            }
        }
        Ok(tiling)
    }
}

/// Decodes one 4x4 block to RGBA rows.
fn decode_block(format: Format, block: &[u8]) -> [u8; 64] {
    let mut out = [0; 64];
    match format {
        Format::Bc1 | Format::Bc1Srgb => bcdec_rs::bc1(block, &mut out, 16),
        Format::Bc3 | Format::Bc3Srgb => bcdec_rs::bc3(block, &mut out, 16),
        Format::Bc7 | Format::Bc7Srgb => bcdec_rs::bc7(block, &mut out, 16),
        Format::Bc4 => {
            let mut grey = [0; 16];
            bcdec_rs::bc4(block, &mut grey, 4, false);
            for (out, grey) in out.chunks_exact_mut(4).zip(grey) {
                out.copy_from_slice(&[grey, grey, grey, 255]);
            }
        }
        Format::Bc5 => {
            let mut pairs = [0; 32];
            bcdec_rs::bc5(block, &mut pairs, 8, false);
            for (out, pair) in out.chunks_exact_mut(4).zip(pairs.chunks_exact(2)) {
                out.copy_from_slice(&[pair[0], pair[1], 0, 255]);
            }
        }
        Format::Bc6h => {
            let mut colors = [0.0; 48];
            bcdec_rs::bc6h_float(block, &mut colors, 12, false);
            for (out, color) in out.chunks_exact_mut(4).zip(colors.chunks_exact(3)) {
                out.copy_from_slice(&[unorm(color[0]), unorm(color[1]), unorm(color[2]), 255]);
            }
        }
        _ => unreachable!("{format:?} is not block-compressed"),
    }
    out
}

fn decode_pixel(format: Format, pixel: &[u8]) -> [u8; 4] {
    let half = |at: usize| unorm(half_to_float(u16::from_le_bytes([pixel[at], pixel[at + 1]])));
    let word = || u32::from_le_bytes([pixel[0], pixel[1], pixel[2], pixel[3]]);
    match format {
        Format::Rgba8 | Format::Rgba8Srgb => [pixel[0], pixel[1], pixel[2], pixel[3]],
        Format::Bgra8 | Format::Bgra8Srgb => [pixel[2], pixel[1], pixel[0], pixel[3]],
        Format::Rg16Float => [half(0), half(2), 0, 255],
        Format::Rgba16Float => [half(0), half(2), half(4), half(6)],
        Format::Rgba32Float => {
            std::array::from_fn(|at| unorm(f32::from_le_bytes(pixel[at * 4..][..4].try_into().unwrap())))
        }
        Format::Rgba16 => [pixel[1], pixel[3], pixel[5], pixel[7]],
        Format::Rg11b10Float => {
            let word = word();
            let small = |bits: u32, mantissa: u32| {
                // The same layout as a half without its sign and lowest mantissa bits.
                unorm(half_to_float((bits << (10 - mantissa)) as u16))
            };
            [small(word & 0x7FF, 6), small(word >> 11 & 0x7FF, 6), small(word >> 22, 5), 255]
        }
        _ => {
            let grey = match format {
                Format::R8 => pixel[0],
                Format::R16 => pixel[1],
                Format::R32Float => unorm(f32::from_bits(word())),
                _ => pixel[0],
            };
            [grey, grey, grey, 255]
        }
    }
}

fn unorm(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

fn half_to_float(half: u16) -> f32 {
    let sign = if half & 0x8000 == 0 { 1.0 } else { -1.0 };
    let mantissa = f32::from(half & 0x3FF);
    sign * match half >> 10 & 0x1F {
        0 => mantissa * 2f32.powi(-24),
        31 if mantissa == 0.0 => f32::INFINITY,
        31 => f32::NAN,
        exponent => (1.0 + mantissa / 1024.0) * 2f32.powi(i32::from(exponent) - 15),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn puts_tiles_back_in_order() {
        // 200 x 130 RGBA8 in 128 x 128 tiles: two columns, two rows of pages.
        let header = [
            0x08, 200, 1, 0x10, 130, 1, 0x18, 1, 0x20, 2, 0x30, 1, 0x62, 9, 0x08, 128, 1, 0x10, 128, 1, 0x22,
            1, 0, 0x68, 1,
        ];
        let texture = Texture::parse(&header).unwrap();
        assert_eq!((texture.width, texture.height, texture.data_len()), (200, 130, Some(4 * PAGE)));
        let mut data = vec![0; 4 * PAGE];
        for y in 0..130 {
            for x in 0..200 {
                let page = y / 128 * 2 + x / 128;
                let at = page * PAGE + y % 128 * 512 + x % 128 * 4;
                data[at..at + 4].copy_from_slice(&[x as u8, y as u8, 7, 255]);
            }
        }
        let level = texture.level(&data, 0, 0).unwrap();
        for y in 0..130 {
            for x in 0..200 {
                let at = (y * 200 + x) * 4;
                assert_eq!(level.data[at..at + 4], [x as u8, y as u8, 7, 255], "{x}, {y}");
            }
        }
        assert!(matches!(texture.level(&data[..PAGE], 0, 0), Err(TextureError::Truncated { .. })));
        assert!(texture.level(&data, 1, 0).is_err());
    }

    #[test]
    fn refuses_impossible_headers() {
        assert!(matches!(Texture::parse(&[]), Err(TextureError::Size)));
        assert!(matches!(Texture::parse(&[0x08, 4, 0x10, 4, 0x20, 99]), Err(TextureError::Format(99))));
        assert!(Texture::parse(&[0x08]).is_err());

        let tiled = |format: u8, tile: [u8; 2], page: &[u8]| {
            let tiling = [&[0x08, tile[0], 0x10, tile[1], 0x22, page.len() as u8], page].concat();
            let header = [0x08, 64, 0x10, 64, 0x18, 1, 0x20, format, 0x68, 1, 0x62, tiling.len() as u8];
            Texture::parse(&[&header[..], &tiling].concat())
        };
        for tile in [[2, 4], [4, 2], [7, 4], [0, 4]] {
            assert!(matches!(tiled(12, tile, &[0]), Err(TextureError::Size)), "{tile:?}");
        }
        // A page far beyond any file, and one whose byte offset does not even fit.
        for page in
            [&[0xFF, 0xFF, 0xFF, 0xFF, 0x7F][..], &[0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x7F]]
        {
            let texture = tiled(12, [64, 64], page).unwrap();
            assert!(texture.level(&[0; PAGE], 0, 0).is_err());
            assert!(texture.to_dds(&[0; PAGE]).is_err());
        }
    }

    #[test]
    fn converts_small_floats() {
        for (half, float) in [(0, 0.0), (0x3C00, 1.0), (0x3800, 0.5), (0xC000, -2.0), (1, 2f32.powi(-24))] {
            assert_eq!(half_to_float(half), float);
        }
        // 1.0 in every channel: exponent 15, no mantissa.
        let one = (15 << 6) | (15 << 17) | (15_u32 << 27);
        assert_eq!(decode_pixel(Format::Rg11b10Float, &one.to_le_bytes()), [255; 4]);
    }
}
