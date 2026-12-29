use std::io;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use rayon::prelude::*;

use crate::Package;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// Only in the new package.
    Added(u32),
    /// Only in the old package.
    Removed(u32),
    Changed {
        old: u32,
        new: u32,
    },
}

#[derive(Debug, Default)]
pub struct Diff {
    pub changes: Vec<Change>,
    pub same: u32,
    pub cancelled: bool,
}

/// Compares two packages file by file. Files of equal size are compared by content; `progress`
/// receives the bytes compared and returns `false` to cancel.
pub fn diff(old: &Package, new: &Package, progress: impl Fn(u64) -> bool + Sync) -> io::Result<Diff> {
    let mut changes = Vec::new();
    let mut unsure = Vec::new();
    let (a, b) = (old.entries(), new.entries());
    let (mut i, mut j) = (0, 0);
    while i < a.len() || j < b.len() {
        let (old_id, new_id) = (i as u32, j as u32);
        match (a.get(i), b.get(j)) {
            (Some(x), Some(y)) if x.hash == y.hash => {
                match x.size == y.size {
                    true => unsure.push((old_id, new_id)),
                    false => changes.push(Change::Changed { old: old_id, new: new_id }),
                }
                i += 1;
                j += 1;
            }
            (Some(x), y) if y.is_none_or(|y| x.hash < y.hash) => {
                changes.push(Change::Removed(old_id));
                i += 1;
            }
            _ => {
                changes.push(Change::Added(new_id));
                j += 1;
            }
        }
    }

    unsure.sort_unstable_by_key(|&(_, new_id)| new.entry(new_id).offset);
    let compared = unsure.len() as u32;
    let cancelled = AtomicBool::new(false);
    let changed: Vec<Change> = unsure
        .into_par_iter()
        .map_init(Default::default, |bufs, (old_id, new_id)| {
            let same = cancelled.load(Relaxed)
                || same_content(old, old_id, new, new_id, bufs, |count| {
                    let go_on = progress(count);
                    if !go_on {
                        cancelled.store(true, Relaxed);
                    }
                    go_on
                })?;
            Ok((!same).then_some(Change::Changed { old: old_id, new: new_id }))
        })
        .filter_map(io::Result::transpose)
        .collect::<io::Result<_>>()?;
    let same = compared - changed.len() as u32;
    changes.extend(changed);
    Ok(Diff { changes, same, cancelled: cancelled.into_inner() })
}

fn same_content(
    a: &Package,
    a_id: u32,
    b: &Package,
    b_id: u32,
    (a_buf, b_buf): &mut (Vec<u8>, Vec<u8>),
    progress: impl Fn(u64) -> bool,
) -> io::Result<bool> {
    const CHUNK: u64 = 0x10_0000;
    // Both sides use the same key, so equal ciphertext is equal content.
    let raw = a.entry(a_id).encrypted == b.entry(b_id).encrypted;
    let size = a.entry(a_id).size;
    let mut at = 0;
    while at < size {
        let count = (size - at).min(CHUNK);
        a_buf.resize(count as usize, 0);
        b_buf.resize(count as usize, 0);
        if raw {
            a.read_raw_at(a_id, at, a_buf)?;
            b.read_raw_at(b_id, at, b_buf)?;
        } else {
            a.read_at(a_id, at, a_buf)?;
            b.read_at(b_id, at, b_buf)?;
        }
        if a_buf != b_buf {
            return Ok(false);
        }
        at += count;
        if !progress(count) {
            break;
        }
    }
    Ok(true)
}
