use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};

use rayon::prelude::*;

use crate::{Package, replace_file};

const CHUNK: usize = 0x10_0000;

#[derive(Debug, thiserror::Error)]
pub enum ExtractError {
    #[error("the path leads outside the target folder")]
    UnsafePath,
    #[error("{0}")]
    Io(#[from] io::Error),
}

#[derive(Debug, Default)]
pub struct Extracted {
    pub files: u32,
    pub bytes: u64,
    pub failed: Vec<(u32, ExtractError)>,
    pub cancelled: bool,
}

/// Writes `files` below `target`, keeping their package paths.
///
/// `progress` receives the number of bytes just written and returns `false` to cancel. A file that
/// fails is reported and does not stop the others.
pub fn extract(
    package: &Package,
    files: &[u32],
    target: &Path,
    progress: impl Fn(u64) -> bool + Sync,
) -> Extracted {
    let mut files = files.to_vec();
    files.sort_unstable_by_key(|&file| package.entry(file).offset);

    let (done, bytes, cancelled) = (AtomicU32::new(0), AtomicU64::new(0), AtomicBool::new(false));
    let failed = Mutex::new(Vec::new());
    files.par_iter().for_each_init(
        || vec![0; CHUNK],
        |buf, &file| {
            if cancelled.load(Relaxed) {
                return;
            }
            let written = extract_one(package, file, target, buf, |count| {
                let go_on = progress(count) && !cancelled.load(Relaxed);
                if !go_on {
                    cancelled.store(true, Relaxed);
                }
                go_on
            });
            match written {
                Ok(true) => {
                    done.fetch_add(1, Relaxed);
                    bytes.fetch_add(package.entry(file).size, Relaxed);
                }
                Ok(false) => {}
                Err(error) => failed.lock().unwrap().push((file, error)),
            }
        },
    );
    Extracted {
        files: done.into_inner(),
        bytes: bytes.into_inner(),
        failed: failed.into_inner().unwrap(),
        cancelled: cancelled.into_inner(),
    }
}

/// Returns `false` when cancelled.
fn extract_one(
    package: &Package,
    file: u32,
    target: &Path,
    buf: &mut [u8],
    progress: impl Fn(u64) -> bool,
) -> Result<bool, ExtractError> {
    let path = safe_join(target, package.name(file)).ok_or(ExtractError::UnsafePath)?;
    fs::create_dir_all(path.parent().unwrap_or(target))?;
    let written = replace_file(&path, |out| {
        let size = package.entry(file).size;
        let mut at = 0;
        while at < size {
            let count = (size - at).min(buf.len() as u64);
            let chunk = &mut buf[..count as usize];
            package.read_at(file, at, chunk)?;
            out.write_all(chunk)?;
            at += count;
            if !progress(count) {
                return Ok(None);
            }
        }
        Ok::<_, io::Error>(Some(()))
    })?;
    Ok(written.is_some())
}

/// Joins a package path to a folder; `None` when it would leave the folder or is not a plain path.
pub fn safe_join(folder: &Path, path: &str) -> Option<PathBuf> {
    let mut joined = folder.to_owned();
    for part in path.split(['\\', '/']).filter(|part| !part.is_empty()) {
        if part == "." || part == ".." || part.contains(':') || is_device(part) {
            return None;
        }
        joined.push(part);
    }
    (joined != folder).then_some(joined)
}

/// Names Windows gives to devices, with any extension.
fn is_device(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name).trim_end().to_ascii_uppercase();
    match stem.as_bytes() {
        b"CON" | b"PRN" | b"AUX" | b"NUL" => true,
        [b'C', b'O', b'M', digit] | [b'L', b'P', b'T', digit] => digit.is_ascii_digit(),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_paths_outside_the_target() {
        let target = Path::new("out");
        for path in
            [r"..\evil", r"a\..\..\evil", r"C:\evil", "a:stream", "", r"\", "./x", "nul", r"a\Com1.txt"]
        {
            assert_eq!(safe_join(target, path), None, "{path}");
        }
        assert_eq!(
            safe_join(target, r"\content/cars\a.car"),
            Some(target.join("content").join("cars").join("a.car"))
        );
    }
}
