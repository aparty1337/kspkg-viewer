//! Reader and writer for Assetto Corsa EVO `.kspkg` packages.
//!
//! A package is a data region followed by a fixed-size file table at the very end of the file.
//! The game resolves a file by the hash of its path, across all mounted packages at once; see
//! [`mount`] for what that means for mods.

mod builder;
mod diff;
mod extract;
mod hash;
pub mod mount;
mod output;
mod package;
mod record;
mod search;
mod tree;

pub use builder::{Built, PackageBuilder, Source, rearrange};
pub use diff::{Change, Diff, diff};
pub use extract::{ExtractError, Extracted, extract, safe_join};
pub use hash::path_hash;
pub use output::replace_file;
pub use package::{Entry, Package};
pub use record::{MAX_PATH, TABLE_BYTES, TABLE_SLOTS};
pub use tree::{Dir, Tree};

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("not a kspkg package: no file table at the end of the file")]
    NoTable,
    #[error("damaged file table: record {slot} ({path}) points outside the data region")]
    OutOfBounds { slot: usize, path: String },
    #[error("damaged file table: record {slot} has an invalid path")]
    BadPath { slot: usize },
    #[error("a file has no path")]
    EmptyPath,
    #[error("two files have the same path: {0}")]
    DuplicatePath(String),
    #[error("too many folders")]
    TooManyDirs,
    #[error("path is longer than {MAX_PATH} bytes: {0}")]
    PathTooLong(String),
    #[error("too many files for one package: {0} (the limit is {TABLE_SLOTS})")]
    TooManyFiles(usize),
}
