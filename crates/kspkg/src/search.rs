use memchr::memmem::Finder;
use rayon::prelude::*;

use crate::{Package, Tree};

impl Package {
    /// Files whose path contains every word of `query`, in display order; files that match by name
    /// alone come first.
    pub fn search(&self, tree: &Tree, query: &str) -> Vec<u32> {
        let query = query.to_ascii_lowercase().replace('/', "\\");
        let words: Vec<Finder> = query.split_whitespace().map(Finder::new).collect();
        if words.is_empty() {
            return Vec::new();
        }
        let contains = |text: &str| words.iter().all(|word| word.find(text.as_bytes()).is_some());
        let (mut by_name, by_path): (Vec<u32>, Vec<u32>) =
            tree.files().par_iter().copied().filter(|&file| contains(self.folded_name(file))).partition(
                |&file| {
                    let path = self.folded_name(file);
                    contains(&path[path.rfind('\\').map_or(0, |at| at + 1)..])
                },
            );
        by_name.extend(by_path);
        by_name
    }
}
