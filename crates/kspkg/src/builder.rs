use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::mount::{Place, Stack, arrange};
use crate::output::{Output, replace_file};
use crate::record::{MAX_PATH, RECORD, Record, TABLE_BYTES, TABLE_SLOTS, xor};
use crate::{Error, Package, Result, path_hash};

const CHUNK: usize = 0x10_0000;
/// Directory named by filler records; it holds no files.
const FILLER_PATH: &str = "kspkg-viewer";

pub enum Source<'a> {
    Bytes(Vec<u8>),
    File(PathBuf),
    Packed(&'a Package, u32),
}

/// Collects files for a new package.
#[derive(Default)]
pub struct PackageBuilder<'a> {
    files: BTreeMap<String, Source<'a>>,
}

#[derive(Debug)]
pub struct Built {
    pub files: usize,
    /// Files that replace one from an earlier package.
    pub replaced: usize,
    /// Of those, files the game will still take from the earlier package.
    pub lost: Vec<String>,
    /// Files of other mods that the game will take from its own package.
    pub others_lost: usize,
}

impl<'a> PackageBuilder<'a> {
    /// `path` is the full path inside the package, such as `uiresources\css\ui.css`.
    pub fn add(&mut self, path: &str, source: Source<'a>) -> Result<()> {
        let path = path.to_lowercase().replace('/', "\\");
        let path = path.trim_matches('\\');
        if path.is_empty() {
            return Err(Error::EmptyPath);
        }
        if path.len() > MAX_PATH {
            return Err(Error::PathTooLong(path.to_owned()));
        }
        match self.files.insert(path.to_owned(), source) {
            Some(_) => Err(Error::DuplicatePath(path.to_owned())),
            None => Ok(()),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    /// Writes the package to `target`, laid out for its place in `stack`.
    ///
    /// `progress` receives the bytes written and returns `false` to cancel, which removes the
    /// unfinished file and returns `None`.
    pub fn write(
        self,
        target: &Path,
        stack: &Stack,
        budget: Duration,
        mut progress: impl FnMut(u64) -> bool,
    ) -> Result<Option<Built>> {
        let dirs: BTreeSet<&str> = self.files.keys().flat_map(|path| parents(path)).collect();
        let count = self.files.len() + dirs.len();
        if count > TABLE_SLOTS {
            return Err(Error::TooManyFiles(count));
        }

        replace_file(target, |file| {
            let mut out = Output::new(file);
            let mut buf = vec![0; CHUNK];
            let mut records = Vec::with_capacity(count);
            for (path, source) in &self.files {
                let Some(record) = write_file(&mut out, path, source, &mut buf, &mut progress)? else {
                    return Ok(None);
                };
                records.push(record);
            }
            records.extend(dirs.iter().map(|path| directory(path, path_hash(path))));
            let table = write_table(&mut out, &records, stack, budget, || progress(0))?;
            out.finish()?;
            Ok(table.map(|table| table.built(self.files.len())))
        })
    }
}

/// Lays out an existing package again for its place in `stack`.
pub fn rearrange(package: Package, stack: &Stack, budget: Duration) -> Result<Built> {
    let mut owned: Vec<(Vec<u8>, bool, bool, u64, u64, u64)> = Vec::new();
    let mut seen = BTreeSet::new();
    package.for_each_record(|record| {
        if record.path != FILLER_PATH.as_bytes() && seen.insert(record.hash) {
            let Record { path, directory, encrypted, hash, size, offset } = record;
            owned.push((path.to_vec(), directory, encrypted, hash, size, offset));
        }
    })?;
    if owned.len() > TABLE_SLOTS {
        return Err(Error::TooManyFiles(owned.len()));
    }
    owned.sort_by_key(|&(_, directory, ..)| directory);
    let records: Vec<Record> = owned
        .iter()
        .map(|(path, directory, encrypted, hash, size, offset)| Record {
            path,
            directory: *directory,
            encrypted: *encrypted,
            hash: *hash,
            size: *size,
            offset: *offset,
        })
        .collect();

    let source = package.path().to_owned();
    let data_len = package.data_len();
    let files = package.entries().len();
    // Windows refuses to replace a file that is still open.
    drop(package);
    let built = replace_file(&source, |file| {
        let mut out = Output::new(file);
        io::copy(&mut File::open(&source)?.take(data_len), &mut out)?;
        let table = write_table(&mut out, &records, stack, budget, || true)?;
        out.finish()?;
        Ok::<_, Error>(table.map(|table| table.built(files)))
    })?;
    Ok(built.expect("nothing cancels this"))
}

struct Written {
    contested: usize,
    lost: Vec<String>,
    others_lost: usize,
}

impl Written {
    fn built(self, files: usize) -> Built {
        Built { files, replaced: self.contested, lost: self.lost, others_lost: self.others_lost }
    }
}

/// `records` holds the files first, then the directories. Returns `None` when `go_on` says no.
fn write_table(
    out: &mut Output,
    records: &[Record],
    stack: &Stack,
    budget: Duration,
    mut go_on: impl FnMut() -> bool,
) -> Result<Option<Written>> {
    out.pad(RECORD as u64)?;
    let hashes: Vec<u64> = records.iter().map(|record| record.hash).collect();
    let files = records.partition_point(|record| !record.directory);
    let arrangement = arrange(stack, &hashes, files, budget, &mut go_on);
    if !go_on() {
        return Ok(None);
    }

    let mut raw = [0; RECORD];
    let mut write = |record: &Record| {
        record.write(&mut raw);
        xor(&mut raw, 0);
        out.write_all(&raw)
    };
    for place in &arrangement.table {
        match *place {
            Place::File(file) => write(&records[file as usize])?,
            Place::Filler(hash) => write(&directory(FILLER_PATH, hash))?,
        }
    }

    let mut empty = vec![0; CHUNK];
    xor(&mut empty, 0);
    let mut left = TABLE_BYTES as usize - arrangement.table.len() * RECORD;
    while left > 0 {
        let count = left.min(CHUNK);
        out.write_all(&empty[..count])?;
        left -= count;
    }
    let name = |&file: &u32| String::from_utf8_lossy(records[file as usize].path).into_owned();
    Ok(Some(Written {
        contested: arrangement.contested,
        lost: arrangement.lost.iter().map(name).collect(),
        others_lost: arrangement.others_lost,
    }))
}

fn write_file<'p>(
    out: &mut Output,
    path: &'p str,
    source: &Source,
    buf: &mut [u8],
    progress: &mut impl FnMut(u64) -> bool,
) -> Result<Option<Record<'p>>> {
    // The game streams these straight from disk to the GPU, unencrypted and aligned.
    let streamed = path.ends_with(".texturemips");
    let mut reader: Box<dyn Read> = match source {
        Source::Bytes(data) => Box::new(data.as_slice()),
        Source::File(path) => Box::new(File::open(path)?),
        Source::Packed(package, file) => Box::new(PackedReader { package, file: *file, at: 0 }),
    };
    out.pad(if streamed { 0x1_0000 } else { 16 })?;
    let offset = out.position();
    let mut size = 0;
    loop {
        let count = reader.read(buf)?;
        if count == 0 {
            break;
        }
        let chunk = &mut buf[..count];
        if !streamed {
            xor(chunk, size);
        }
        out.write_all(chunk)?;
        size += count as u64;
        if !progress(count as u64) {
            return Ok(None);
        }
    }
    Ok(Some(Record {
        path: path.as_bytes(),
        directory: false,
        encrypted: !streamed,
        hash: path_hash(path),
        size,
        offset,
    }))
}

struct PackedReader<'a> {
    package: &'a Package,
    file: u32,
    at: u64,
}

impl Read for PackedReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let left = self.package.entry(self.file).size - self.at;
        let count = left.min(buf.len() as u64) as usize;
        self.package.read_at(self.file, self.at, &mut buf[..count])?;
        self.at += count as u64;
        Ok(count)
    }
}

fn directory(path: &str, hash: u64) -> Record<'_> {
    Record { path: path.as_bytes(), directory: true, encrypted: false, hash, size: 0, offset: 0 }
}

fn parents(path: &str) -> impl Iterator<Item = &str> {
    path.match_indices('\\').map(|(at, _)| &path[..at])
}
