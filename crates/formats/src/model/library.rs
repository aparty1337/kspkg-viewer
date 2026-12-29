//! The small files a scene is made of, with a limit on what the scene may cost.

use std::cell::Cell;

use super::{Files, ModelError};

/// What an entry in one of the lists of a scene costs, along with the work to find out what goes
/// there.
pub const ENTRY: usize = 1 << 10;

/// Decoded, a file takes up to about this many times its size, besides what counts as an [`ENTRY`].
const DECODED: usize = 16;

/// Roughly bytes of memory. A few small files that name each other over and over can describe
/// billions of sections; this stops them. No stock car needs a tenth of it.
const BUDGET: usize = 1 << 30;

pub struct Library<'a> {
    pub files: &'a dyn Files,
    left: Cell<usize>,
}

impl<'a> Library<'a> {
    pub fn new(files: &'a dyn Files) -> Self {
        Self { files, left: Cell::new(BUDGET) }
    }

    /// Reads a file that is going to be decoded.
    pub fn read(&self, path: &str) -> Result<Vec<u8>, ModelError> {
        let data = super::read(self.files, path)?;
        self.spend(data.len() * DECODED)?;
        Ok(data)
    }

    /// Takes the cost of something from what is left. Once that is not enough, nothing else is
    /// possible either, so that callers that go on without a file still come to an end.
    pub fn spend(&self, cost: usize) -> Result<(), ModelError> {
        let left = self.left.get().checked_sub(cost);
        self.left.set(left.unwrap_or(0));
        left.map(|_| ()).ok_or(ModelError::Unsupported("the model is too complex to show"))
    }
}
