use serde::Serialize;
use tauri::State;
use tauri::ipc::Channel;

use crate::error::Result;
use crate::state::App;

#[derive(Serialize)]
pub struct DiffResult {
    changes: Vec<Change>,
    same: u32,
    /// Files only the old package has, listed or not.
    removed: usize,
    cancelled: bool,
}

#[derive(Serialize)]
struct Change {
    kind: &'static str,
    path: String,
    old: Option<u32>,
    new: Option<u32>,
    old_size: Option<u64>,
    new_size: Option<u64>,
}

/// `skip_removed` leaves out files only the old package has: a mod never has most of them.
#[tauri::command(async)]
pub fn diff(
    app: State<App>,
    job: u32,
    progress: Channel<u64>,
    old: u32,
    new: u32,
    skip_removed: bool,
) -> Result<DiffResult> {
    let (old, new) = (app.package(old)?, app.package(new)?);
    let job = app.jobs.start(job, progress);
    let compare = || kspkg::diff(&old.package, &new.package, |bytes| job.advance(bytes));
    let result = app.jobs.run(compare)?;
    let is_removed = |change: &kspkg::Change| matches!(change, kspkg::Change::Removed(_));
    let removed = result.changes.iter().filter(|change| is_removed(change)).count();

    let mut changes: Vec<Change> = result
        .changes
        .into_iter()
        .filter(|change| !(skip_removed && is_removed(change)))
        .map(|change| {
            let (kind, old_file, new_file) = match change {
                kspkg::Change::Added(new) => ("added", None, Some(new)),
                kspkg::Change::Removed(old) => ("removed", Some(old), None),
                kspkg::Change::Changed { old, new } => ("changed", Some(old), Some(new)),
            };
            let path = match (old_file, new_file) {
                (_, Some(file)) => new.package.name(file),
                (Some(file), None) => old.package.name(file),
                (None, None) => unreachable!("a change concerns at least one file"),
            };
            Change {
                kind,
                path: path.to_owned(),
                old: old_file,
                new: new_file,
                old_size: old_file.map(|file| old.package.entry(file).size),
                new_size: new_file.map(|file| new.package.entry(file).size),
            }
        })
        .collect();
    changes.sort_unstable_by(|a, b| a.path.cmp(&b.path));
    Ok(DiffResult { changes, same: result.same, removed, cancelled: result.cancelled })
}
