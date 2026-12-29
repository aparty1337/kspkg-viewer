use std::cmp::Ordering;

use rayon::slice::ParallelSliceMut;

use crate::{Error, Package, Result};

/// Many times what the game has; a crafted table can name hundreds of folders per file.
const MAX_DIRS: usize = 1 << 20;

/// Directory view of a package.
///
/// Files are ordered so that every directory is one contiguous run: its own files first, then its
/// subdirectories. A directory therefore needs no list of its files, only a range.
#[derive(Debug)]
pub struct Tree {
    order: Vec<u32>,
    dirs: Vec<Dir>,
}

#[derive(Debug)]
pub struct Dir {
    first: u32,
    /// Files in the whole subtree.
    pub total_files: u32,
    /// Files directly in this directory.
    pub own_files: u32,
    pub total_bytes: u64,
    path_len: u16,
    name_at: u16,
    pub dirs: Vec<u32>,
}

impl Tree {
    pub const ROOT: u32 = 0;

    pub fn new(package: &Package) -> Result<Self> {
        let mut order: Vec<u32> = (0..package.entries().len() as u32).collect();
        order.par_sort_unstable_by(|&a, &b| compare(package.folded_name(a), package.folded_name(b)));

        let mut dirs = vec![Dir::new(0, 0, 0)];
        let mut open: Vec<u32> = vec![Self::ROOT];
        let mut previous = "";
        for (at, &file) in order.iter().enumerate() {
            let path = package.folded_name(file);
            let shared = shared_dirs(previous, path);
            open.truncate(shared + 1);
            let mut start = match shared {
                0 => 0,
                _ => usize::from(dirs[open[shared] as usize].path_len) + 1,
            };
            while let Some(len) = path[start..].find('\\') {
                if dirs.len() == MAX_DIRS {
                    return Err(Error::TooManyDirs);
                }
                let id = dirs.len() as u32;
                dirs.push(Dir::new(at as u32, start + len, start));
                dirs[open[open.len() - 1] as usize].dirs.push(id);
                open.push(id);
                start += len + 1;
            }
            for &dir in &open {
                let dir = &mut dirs[dir as usize];
                dir.total_files += 1;
                dir.total_bytes += package.entry(file).size;
            }
            dirs[open[open.len() - 1] as usize].own_files += 1;
            previous = path;
        }
        Ok(Self { order, dirs })
    }

    /// Every file, in display order.
    pub fn files(&self) -> &[u32] {
        &self.order
    }

    pub fn dirs(&self) -> &[Dir] {
        &self.dirs
    }

    pub fn dir(&self, id: u32) -> &Dir {
        &self.dirs[id as usize]
    }

    /// Files directly in a directory.
    pub fn own_files(&self, id: u32) -> &[u32] {
        let dir = self.dir(id);
        &self.order[dir.first as usize..][..dir.own_files as usize]
    }

    /// Files anywhere below a directory.
    pub fn all_files(&self, id: u32) -> &[u32] {
        let dir = self.dir(id);
        &self.order[dir.first as usize..][..dir.total_files as usize]
    }

    pub fn dir_path<'a>(&self, package: &'a Package, id: u32) -> &'a str {
        let dir = self.dir(id);
        match self.order.get(dir.first as usize) {
            Some(&file) => &package.name(file)[..usize::from(dir.path_len)],
            None => "",
        }
    }

    pub fn dir_name<'a>(&self, package: &'a Package, id: u32) -> &'a str {
        &self.dir_path(package, id)[usize::from(self.dir(id).name_at)..]
    }

    pub fn find_dir(&self, package: &Package, path: &str) -> Option<u32> {
        let path = path.to_ascii_lowercase().replace('/', "\\");
        path.split('\\').filter(|part| !part.is_empty()).try_fold(Self::ROOT, |dir, part| {
            let children = &self.dir(dir).dirs;
            children.iter().copied().find(|&id| self.dir_name(package, id).eq_ignore_ascii_case(part))
        })
    }
}

impl Dir {
    fn new(first: u32, path_len: usize, name_at: usize) -> Self {
        Self {
            first,
            total_files: 0,
            own_files: 0,
            total_bytes: 0,
            path_len: path_len as u16,
            name_at: name_at as u16,
            dirs: Vec::new(),
        }
    }
}

/// Orders paths component by component; within a directory its files come before its subdirectories.
fn compare(a: &str, b: &str) -> Ordering {
    let same = a.bytes().zip(b.bytes()).take_while(|(a, b)| a == b).count();
    let (a, b) = (&a.as_bytes()[same..], &b.as_bytes()[same..]);
    let nested = |rest: &[u8]| rest.contains(&b'\\');
    nested(a).cmp(&nested(b)).then_with(|| match (a.first(), b.first()) {
        (Some(b'\\'), Some(_)) => Ordering::Less,
        (Some(_), Some(b'\\')) => Ordering::Greater,
        (a, b) => a.cmp(&b),
    })
}

/// Number of leading directories two paths have in common.
fn shared_dirs(a: &str, b: &str) -> usize {
    a.bytes().zip(b.bytes()).take_while(|(a, b)| a == b).filter(|&(byte, _)| byte == b'\\').count()
}
