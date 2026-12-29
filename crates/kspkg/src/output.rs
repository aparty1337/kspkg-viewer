use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};

/// Writes a file next to `target` and moves it into place only when `write` returned a result, so
/// that an existing file is either replaced as a whole or left alone.
pub fn replace_file<T, E: From<io::Error>>(
    target: &Path,
    write: impl FnOnce(&mut File) -> Result<Option<T>, E>,
) -> Result<Option<T>, E> {
    let mut temporary: OsString = target.into();
    temporary.push(".kspkg-part");
    let temporary = PathBuf::from(temporary);
    let result = (|| {
        let mut file = File::create(&temporary)?;
        let result = write(&mut file)?;
        drop(file);
        if result.is_some() {
            fs::rename(&temporary, target)?;
        }
        Ok(result)
    })();
    if !matches!(result, Ok(Some(_))) {
        // The original error matters more than a leftover temporary file.
        let _ = fs::remove_file(&temporary);
    }
    result
}

/// Buffered writer that knows its position.
pub(crate) struct Output<'a> {
    file: BufWriter<&'a mut File>,
    at: u64,
}

impl<'a> Output<'a> {
    pub fn new(file: &'a mut File) -> Self {
        Self { file: BufWriter::with_capacity(0x10_0000, file), at: 0 }
    }

    pub fn position(&self) -> u64 {
        self.at
    }

    pub fn pad(&mut self, align: u64) -> io::Result<()> {
        let count = self.at.next_multiple_of(align) - self.at;
        io::copy(&mut io::Read::take(io::repeat(0), count), self)?;
        Ok(())
    }

    /// Makes sure everything is on disk.
    pub fn finish(self) -> io::Result<()> {
        self.file.into_inner().map_err(io::IntoInnerError::into_error)?.sync_all()
    }
}

impl Write for Output<'_> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        let count = self.file.write(data)?;
        self.at += count as u64;
        Ok(count)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}
