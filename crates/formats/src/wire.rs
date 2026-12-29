//! Protobuf wire format.

use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("not a valid protobuf message (byte {0})")]
pub struct Malformed(pub usize);

#[derive(Debug, Clone, PartialEq)]
pub enum Raw {
    Varint(u64),
    Fixed32(u32),
    Fixed64(u64),
    /// Position of the payload in the buffer given to [`Fields::new`].
    Bytes(Range<usize>),
}

/// Fields of one message in file order. Stops after the first error.
pub struct Fields<'a> {
    data: &'a [u8],
    at: usize,
    end: usize,
}

impl<'a> Fields<'a> {
    pub fn new(data: &'a [u8], range: Range<usize>) -> Self {
        Self { data, at: range.start, end: range.end }
    }

    /// Where the next field starts.
    pub fn position(&self) -> usize {
        self.at
    }

    fn read(&mut self) -> Result<(u32, Raw), Malformed> {
        let start = self.at;
        let tag = varint(&self.data[..self.end], &mut self.at)?;
        let number = u32::try_from(tag >> 3).ok().filter(|&number| number > 0).ok_or(Malformed(start))?;
        let raw = match tag & 7 {
            0 => Raw::Varint(varint(&self.data[..self.end], &mut self.at)?),
            1 => Raw::Fixed64(u64::from_le_bytes(self.take()?)),
            2 => {
                let len = varint(&self.data[..self.end], &mut self.at)?;
                let end = usize::try_from(len).ok().and_then(|len| self.at.checked_add(len));
                let end = end.filter(|&end| end <= self.end).ok_or(Malformed(start))?;
                Raw::Bytes(std::mem::replace(&mut self.at, end)..end)
            }
            5 => Raw::Fixed32(u32::from_le_bytes(self.take()?)),
            _ => return Err(Malformed(start)),
        };
        Ok((number, raw))
    }

    fn take<const N: usize>(&mut self) -> Result<[u8; N], Malformed> {
        let bytes = self.data[self.at..self.end].first_chunk().ok_or(Malformed(self.at))?;
        self.at += N;
        Ok(*bytes)
    }
}

impl Iterator for Fields<'_> {
    type Item = Result<(u32, Raw), Malformed>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.at >= self.end {
            return None;
        }
        let field = self.read();
        if field.is_err() {
            self.at = self.end;
        }
        Some(field)
    }
}

/// Reads a varint and moves `at` past it.
pub fn varint(data: &[u8], at: &mut usize) -> Result<u64, Malformed> {
    let start = *at;
    let mut value = 0;
    for shift in (0..70).step_by(7) {
        let byte = *data.get(*at).ok_or(Malformed(start))?;
        *at += 1;
        if shift < 64 {
            value |= u64::from(byte & 0x7F) << shift;
        }
        if byte < 0x80 {
            return Ok(value);
        }
    }
    Err(Malformed(start))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_every_wire_type() {
        let data =
            [0x08, 0x96, 0x01, 0x12, 2, b'h', b'i', 0x1D, 0, 0, 0x80, 0x3F, 0x21, 1, 0, 0, 0, 0, 0, 0, 0];
        let fields: Vec<_> = Fields::new(&data, 0..data.len()).map(Result::unwrap).collect();
        assert_eq!(
            fields,
            [
                (1, Raw::Varint(150)),
                (2, Raw::Bytes(5..7)),
                (3, Raw::Fixed32(0x3F80_0000)),
                (4, Raw::Fixed64(1)),
            ]
        );
    }

    #[test]
    fn stops_at_damaged_input() {
        let damaged: [&[u8]; 6] = [
            &[0x08],
            &[0x12, 5, 0],
            &[0x1D, 0, 0],
            &[0x00, 1],
            &[0x0B],
            &[0x08, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 1],
        ];
        for data in damaged {
            let fields: Vec<_> = Fields::new(data, 0..data.len()).collect();
            assert!(matches!(fields[..], [Err(_)]), "{data:?}");
        }
    }
}
