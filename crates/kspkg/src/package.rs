use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};

use crate::mount::Table;
use crate::record::{RECORD, Record, TABLE_BYTES, xor};
use crate::{Error, Result, path_hash};

/// Table sizes to look for, largest first: a smaller window into a larger table looks valid too.
/// The game used 32 MiB in early access and uses 64 MiB now.
const TABLE_SIZES: [u64; 4] = [4 * TABLE_BYTES, 2 * TABLE_BYTES, TABLE_BYTES, TABLE_BYTES / 2];

#[derive(Debug, Clone, Copy)]
pub struct Entry {
    pub hash: u64,
    pub size: u64,
    pub offset: u64,
    pub encrypted: bool,
    name_len: u8,
    name_at: u32,
}

/// An open package. Reads take `&self` and may run on any number of threads.
#[derive(Debug)]
pub struct Package {
    file: File,
    path: PathBuf,
    table_offset: u64,
    /// Sorted by hash, without duplicates.
    entries: Vec<Entry>,
    names: String,
    /// `names` in lower case, when that is a different text.
    folded: Option<String>,
}

impl Package {
    pub fn open(path: impl Into<PathBuf>) -> Result<Self> {
        let path = path.into();
        let file = File::open(&path)?;
        let len = file.metadata()?.len();
        let table_offset = find_table(&file, len)?;

        let mut entries = Vec::new();
        let mut names = String::new();
        for_each_record(&file, table_offset, len, |slot, raw| {
            let Some(record) = Record::parse(raw) else { return Ok(false) };
            if record.directory {
                return Ok(true);
            }
            let name = std::str::from_utf8(record.path)
                .ok()
                .filter(|name| !name.is_empty())
                .ok_or(Error::BadPath { slot })?;
            if record.offset.checked_add(record.size).is_none_or(|end| end > table_offset) {
                return Err(Error::OutOfBounds { slot, path: name.to_owned() });
            }
            entries.push(Entry {
                hash: record.hash,
                size: record.size,
                offset: record.offset,
                encrypted: record.encrypted,
                name_len: name.len() as u8,
                name_at: names.len() as u32,
            });
            names.extend(name.chars().map(|c| if c == '/' { '\\' } else { c }));
            Ok(true)
        })?;
        entries.sort_by_key(|entry| entry.hash);
        entries.dedup_by_key(|entry| entry.hash);

        let folded = names.bytes().any(|byte| byte.is_ascii_uppercase()).then(|| names.to_ascii_lowercase());
        Ok(Self { file, path, table_offset, entries, names, folded })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Bytes in front of the file table.
    pub fn data_len(&self) -> u64 {
        self.table_offset
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn entry(&self, file: u32) -> &Entry {
        &self.entries[file as usize]
    }

    /// Path inside the package, with `\` separators.
    pub fn name(&self, file: u32) -> &str {
        &self.names[self.name_range(file)]
    }

    /// The path in lower case, as the game compares it.
    pub(crate) fn folded_name(&self, file: u32) -> &str {
        &self.folded.as_ref().unwrap_or(&self.names)[self.name_range(file)]
    }

    fn name_range(&self, file: u32) -> std::ops::Range<usize> {
        let entry = self.entry(file);
        let start = entry.name_at as usize;
        start..start + usize::from(entry.name_len)
    }

    pub fn find(&self, path: &str) -> Option<u32> {
        self.find_hash(path_hash(path))
    }

    pub fn find_hash(&self, hash: u64) -> Option<u32> {
        self.entries.binary_search_by_key(&hash, |entry| entry.hash).ok().map(|at| at as u32)
    }

    pub fn read(&self, file: u32) -> io::Result<Vec<u8>> {
        let mut data = vec![0; self.entry(file).size as usize];
        self.read_at(file, 0, &mut data)?;
        Ok(data)
    }

    /// Fills `buf` with the decrypted bytes of `file` starting at `start`.
    pub fn read_at(&self, file: u32, start: u64, buf: &mut [u8]) -> io::Result<()> {
        self.read_raw_at(file, start, buf)?;
        if self.entry(file).encrypted {
            xor(buf, start);
        }
        Ok(())
    }

    pub(crate) fn read_raw_at(&self, file: u32, start: u64, buf: &mut [u8]) -> io::Result<()> {
        let entry = self.entry(file);
        if start.checked_add(buf.len() as u64).is_none_or(|end| end > entry.size) {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        read_exact_at(&self.file, buf, entry.offset + start)
    }

    pub fn table(&self) -> Result<Table> {
        let mut all = Vec::with_capacity(self.entries.len());
        self.for_each_record(|record| all.push(record.hash))?;
        Ok(Table { all, files: self.entries.iter().map(|entry| entry.hash).collect() })
    }

    pub(crate) fn for_each_record(&self, mut visit: impl FnMut(Record)) -> Result<()> {
        let len = self.file.metadata()?.len();
        for_each_record(&self.file, self.table_offset, len, |_, raw| {
            let record = Record::parse(raw);
            let more = record.is_some();
            record.into_iter().for_each(&mut visit);
            Ok(more)
        })
    }
}

fn find_table(file: &File, len: u64) -> Result<u64> {
    for size in TABLE_SIZES {
        let Some(offset) = len.checked_sub(size) else { continue };
        let mut raw = [0; RECORD];
        read_exact_at(file, &mut raw, offset)?;
        xor(&mut raw, 0);
        let valid = match Record::parse(&raw) {
            Some(record) => std::str::from_utf8(record.path).is_ok_and(|path| path_hash(path) == record.hash),
            None => size == TABLE_BYTES && raw == [0; RECORD],
        };
        if valid {
            return Ok(offset);
        }
    }
    Err(Error::NoTable)
}

/// Visits decrypted records until `visit` returns `false`, reading no more than it needs.
fn for_each_record(
    file: &File,
    table_offset: u64,
    len: u64,
    mut visit: impl FnMut(usize, &[u8; RECORD]) -> Result<bool>,
) -> Result<()> {
    let mut chunk = vec![0; 0x40_0000];
    let mut at = table_offset;
    let mut slot = 0;
    while at < len {
        let size = chunk.len().min((len - at) as usize);
        let chunk = &mut chunk[..size];
        read_exact_at(file, chunk, at)?;
        xor(chunk, 0);
        for raw in chunk.as_chunks::<RECORD>().0 {
            if !visit(slot, raw)? {
                return Ok(());
            }
            slot += 1;
        }
        at += size as u64;
    }
    Ok(())
}

#[cfg(windows)]
fn read_exact_at(file: &File, mut buf: &mut [u8], mut offset: u64) -> io::Result<()> {
    use std::os::windows::fs::FileExt;
    while !buf.is_empty() {
        match file.seek_read(buf, offset) {
            Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
            Ok(read) => {
                buf = &mut buf[read..];
                offset += read as u64;
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

#[cfg(unix)]
fn read_exact_at(file: &File, buf: &mut [u8], offset: u64) -> io::Result<()> {
    std::os::unix::fs::FileExt::read_exact_at(file, buf, offset)
}
