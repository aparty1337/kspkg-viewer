//! On-disk layout of the file table.

pub(crate) const RECORD: usize = 256;
/// Size of the table the game reads from the end of every package.
pub const TABLE_BYTES: u64 = 0x400_0000;
/// Records that fit into one table.
pub const TABLE_SLOTS: usize = (TABLE_BYTES / RECORD as u64) as usize;
/// Longest path a record can hold, in bytes.
pub const MAX_PATH: usize = 0xE0;

const KEY: [u8; 8] = 0x9F97_21A9_7D11_35C1_u64.to_le_bytes();

const DIRECTORY: u8 = 1;
const ENCRYPTED: u8 = 1;

/// XORs `data` with the package key; `phase` is the offset of `data` within its file.
pub(crate) fn xor(data: &mut [u8], phase: u64) {
    let mut key = KEY;
    key.rotate_left((phase % 8) as usize);
    let word = u64::from_le_bytes(key);
    let (chunks, rest) = data.as_chunks_mut::<8>();
    for chunk in chunks {
        *chunk = (u64::from_le_bytes(*chunk) ^ word).to_le_bytes();
    }
    for (byte, key) in rest.iter_mut().zip(key) {
        *byte ^= key;
    }
}

pub(crate) struct Record<'a> {
    pub path: &'a [u8],
    pub directory: bool,
    pub encrypted: bool,
    pub hash: u64,
    pub size: u64,
    pub offset: u64,
}

impl<'a> Record<'a> {
    /// Reads a decrypted record. A zero hash marks the end of the table.
    pub fn parse(raw: &'a [u8; RECORD]) -> Option<Self> {
        let word = |at: usize| u64::from_le_bytes(raw[at..at + 8].try_into().unwrap());
        let hash = word(0xE8);
        (hash != 0).then(|| Self {
            path: &raw[..usize::from(raw[0xE6]).min(MAX_PATH)],
            directory: raw[0xE4] & DIRECTORY != 0,
            encrypted: raw[0xE5] & ENCRYPTED != 0,
            hash,
            size: word(0xF0),
            offset: word(0xF8),
        })
    }

    pub fn write(&self, raw: &mut [u8; RECORD]) {
        raw.fill(0);
        raw[..self.path.len()].copy_from_slice(self.path);
        raw[0xE4] = u8::from(self.directory);
        raw[0xE5] = u8::from(self.encrypted);
        raw[0xE6] = self.path.len() as u8;
        raw[0xE8..0xF0].copy_from_slice(&self.hash.to_le_bytes());
        raw[0xF0..0xF8].copy_from_slice(&self.size.to_le_bytes());
        raw[0xF8..].copy_from_slice(&self.offset.to_le_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xor_continues_across_split_reads() {
        let plain: Vec<u8> = (0..100).collect();
        let mut whole = plain.clone();
        xor(&mut whole, 0);
        for split in 0..=plain.len() {
            let mut parts = plain.clone();
            let (head, tail) = parts.split_at_mut(split);
            xor(head, 0);
            xor(tail, split as u64);
            assert_eq!(parts, whole, "split at {split}");
        }
    }
}
