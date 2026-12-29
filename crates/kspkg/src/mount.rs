//! What the game does with several packages at once.
//!
//! The game appends the table of every mounted package to one list (`content.kspkg` first, then
//! `mods\*.kspkg` by name) and re-sorts the whole list after each package, comparing nothing but the
//! path hash. A lookup takes the first record with the wanted hash. The sort is MSVC's `std::sort`,
//! which is not stable, so whether a mod's file or the stock file with the same path comes first is
//! decided by where the records happen to stand in the tables.
//!
//! The outcome is still fully determined by the input. [`Mounted`] reproduces it, and [`arrange`]
//! searches for a table layout with which the game uses the files of every mod.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use rayon::prelude::*;

use crate::TABLE_SLOTS;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Slot {
    hash: u64,
    owner: u32,
}

/// The game's combined file list.
#[derive(Debug, Clone, Default)]
pub struct Mounted {
    slots: Vec<Slot>,
    packages: u32,
}

impl Mounted {
    /// Mounts one more package given its record hashes in table order; returns its number.
    pub fn mount(&mut self, hashes: impl IntoIterator<Item = u64>) -> u32 {
        let owner = self.packages;
        self.packages += 1;
        self.slots.extend(hashes.into_iter().map(|hash| Slot { hash, owner }));
        msvc_sort(&mut self.slots);
        owner
    }

    /// Number of the package the game reads the file from.
    pub fn owner(&self, hash: u64) -> Option<u32> {
        let at = self.slots.partition_point(|slot| slot.hash < hash);
        self.slots.get(at).filter(|slot| slot.hash == hash).map(|slot| slot.owner)
    }

    pub fn contains(&self, hash: u64) -> bool {
        self.owner(hash).is_some()
    }
}

/// One record of an arranged table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// Index into the hashes given to [`arrange`].
    File(u32),
    /// A record that belongs to no file and only shifts the others.
    Filler(u64),
}

#[derive(Debug, Clone)]
pub struct Arrangement {
    pub table: Vec<Place>,
    /// Files the game will still read from an earlier package.
    pub lost: Vec<u32>,
    /// Files that replace one from an earlier package.
    pub contested: usize,
    /// Files of other mods the game will read from its own package.
    pub others_lost: usize,
}

/// Record hashes of one package.
#[derive(Debug, Clone, Default)]
pub struct Table {
    /// Every record in table order, directories included: what the game mounts.
    pub all: Vec<u64>,
    /// Files only.
    pub files: Vec<u64>,
}

/// The installed packages around the one being arranged.
#[derive(Debug, Clone, Default)]
pub struct Stack {
    /// Mounted earlier, in mount order; the first is the game's own package.
    pub before: Vec<Table>,
    /// Mounted later, in mount order.
    pub after: Vec<Table>,
}

/// Orders a package's records so that the game uses its files instead of its own, without taking
/// that away from the other mods: every package mounted shuffles the entries of all others.
///
/// The first `files` hashes belong to files, the rest to directories, which exist in every package
/// and need not win. A file that a later package has too is left to that package. When the plain
/// table does not do, layouts are tried until one does, `budget` runs out or `go_on` says no; the
/// best one found is returned.
pub fn arrange(
    stack: &Stack,
    hashes: &[u64],
    files: usize,
    budget: Duration,
    mut go_on: impl FnMut() -> bool,
) -> Arrangement {
    let mut base = Mounted::default();
    for table in &stack.before {
        base.mount(table.all.iter().copied());
    }
    let later: HashSet<u64> = stack.after.iter().flat_map(|table| &table.files).copied().collect();
    let contested: Vec<u32> = (0..files as u32)
        .filter(|&file| {
            let hash = hashes[file as usize];
            base.contains(hash) && !later.contains(&hash)
        })
        .collect();
    let stock: HashSet<u64> = stack.before.iter().take(1).flat_map(|table| &table.files).copied().collect();
    let other_mods = stack.before.iter().skip(1).chain(&stack.after);
    let others: Vec<u64> =
        other_mods.flat_map(|table| &table.files).copied().filter(|hash| stock.contains(hash)).collect();

    let plain: Vec<Place> = (0..hashes.len() as u32).map(Place::File).collect();
    let rate = |table: Vec<Place>| {
        let mut mounted = base.clone();
        let mine = mounted.mount(table.iter().map(|place| match *place {
            Place::File(file) => hashes[file as usize],
            Place::Filler(hash) => hash,
        }));
        for table in &stack.after {
            mounted.mount(table.all.iter().copied());
        }
        let lost = |&file: &u32| mounted.owner(hashes[file as usize]) != Some(mine);
        Arrangement {
            lost: contested.iter().copied().filter(lost).collect(),
            others_lost: others.iter().filter(|&&hash| mounted.owner(hash) == Some(0)).count(),
            contested: contested.len(),
            table,
        }
    };
    let losses = |arrangement: &Arrangement| (arrangement.lost.len(), arrangement.others_lost);

    let mut best = rate(plain.clone());
    let started = Instant::now();
    let mut round = 0;
    // Another mod may be beyond repair from here, so its files get only part of the time.
    let time_for = |losses| match losses {
        (0, 0) => Duration::ZERO,
        (0, _) => budget / 4,
        _ => budget,
    };
    while started.elapsed() < time_for(losses(&best)) && go_on() {
        let attempts = (round * ROUND..(round + 1) * ROUND).into_par_iter();
        let found = attempts.map(|attempt| rate(candidate(&plain, &contested, attempt))).min_by_key(losses);
        best = [Some(best), found].into_iter().flatten().min_by_key(losses).unwrap();
        round += 1;
    }
    best
}

const ROUND: u64 = 64;
/// Rounds that use fillers only before contested records are repeated as well.
const FILLER_ROUNDS: u64 = 8;

/// A pseudo-random layout: the plain table, copies of contested records in random order, fillers.
fn candidate(plain: &[Place], contested: &[u32], attempt: u64) -> Vec<Place> {
    let mut random = Random(attempt);
    let room = TABLE_SLOTS - plain.len();
    let extra = room.min([2_000, 20_000, 60_000, 100_000, 150_000, room][(attempt % 6) as usize]);
    let copies = match attempt < ROUND * FILLER_ROUNDS {
        true => 0,
        false => extra / 2 / contested.len().max(1),
    };

    let mut table = plain.to_vec();
    shuffle(&mut table, &mut random);
    for _ in 0..copies {
        table.extend(contested.iter().map(|&file| Place::File(file)));
    }
    shuffle(&mut table[plain.len()..], &mut random);
    let fillers = extra - copies * contested.len();
    table.extend((0..fillers).map(|_| Place::Filler(random.next().max(1))));
    table
}

fn shuffle<T>(items: &mut [T], random: &mut Random) {
    for at in (1..items.len()).rev() {
        items.swap(at, (random.next() % (at as u64 + 1)) as usize);
    }
}

/// SplitMix64.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
}

/// `std::sort` of the MSVC standard library, step for step: equal elements must end up exactly
/// where the game puts them.
fn msvc_sort(slots: &mut [Slot]) {
    sort_range(slots, slots.len());
}

fn less(a: Slot, b: Slot) -> bool {
    a.hash < b.hash
}

fn sort_range(mut s: &mut [Slot], mut ideal: usize) {
    const INSERTION_MAX: usize = 32;
    loop {
        if s.len() <= INSERTION_MAX {
            return insertion_sort(s);
        }
        if ideal == 0 {
            return heap_sort(s);
        }
        let (low, high) = partition(s);
        ideal = (ideal >> 1) + (ideal >> 2);
        let (left, rest) = std::mem::take(&mut s).split_at_mut(low);
        let right = &mut rest[high - low..];
        if left.len() < right.len() {
            sort_range(left, ideal);
            s = right;
        } else {
            sort_range(right, ideal);
            s = left;
        }
    }
}

fn insertion_sort(s: &mut [Slot]) {
    for at in 1..s.len() {
        let slot = s[at];
        let mut hole = at;
        while hole > 0 && less(slot, s[hole - 1]) {
            s[hole] = s[hole - 1];
            hole -= 1;
        }
        s[hole] = slot;
    }
}

fn median_of_three(s: &mut [Slot], a: usize, b: usize, c: usize) {
    if less(s[b], s[a]) {
        s.swap(b, a);
    }
    if less(s[c], s[b]) {
        s.swap(c, b);
        if less(s[b], s[a]) {
            s.swap(b, a);
        }
    }
}

/// Splits around a guessed median; returns the range of elements equal to it.
fn partition(s: &mut [Slot]) -> (usize, usize) {
    let end = s.len();
    let (mid, last) = (end >> 1, end - 1);
    if last > 40 {
        let step = (last + 1) >> 3;
        median_of_three(s, 0, step, step * 2);
        median_of_three(s, mid - step, mid, mid + step);
        median_of_three(s, last - step * 2, last - step, last);
        median_of_three(s, step, mid, last - step);
    } else {
        median_of_three(s, 0, mid, last);
    }

    let (mut low, mut high) = (mid, mid + 1);
    while low > 0 && s[low - 1].hash == s[low].hash {
        low -= 1;
    }
    while high < end && s[high].hash == s[low].hash {
        high += 1;
    }

    let (mut up, mut down) = (high, low);
    loop {
        while up < end {
            if less(s[up], s[low]) {
                break;
            }
            if s[up].hash == s[low].hash {
                s.swap(high, up);
                high += 1;
            }
            up += 1;
        }
        while down > 0 {
            if less(s[low], s[down - 1]) {
                break;
            }
            if s[down - 1].hash == s[low].hash {
                low -= 1;
                s.swap(low, down - 1);
            }
            down -= 1;
        }
        match (down == 0, up == end) {
            (true, true) => return (low, high),
            (true, false) => {
                if high != up {
                    s.swap(low, high);
                }
                high += 1;
                s.swap(low, up);
                low += 1;
                up += 1;
            }
            (false, true) => {
                down -= 1;
                low -= 1;
                s.swap(down, low);
                high -= 1;
                s.swap(low, high);
            }
            (false, false) => {
                down -= 1;
                s.swap(up, down);
                up += 1;
            }
        }
    }
}

fn heap_sort(s: &mut [Slot]) {
    let end = s.len();
    for hole in (0..end >> 1).rev() {
        sift(s, hole, end, s[hole]);
    }
    for bottom in (1..end).rev() {
        let slot = s[bottom];
        s[bottom] = s[0];
        sift(s, 0, bottom, slot);
    }
}

/// Moves the hole at `top` to the bottom of the heap, then lifts `slot` into place.
fn sift(s: &mut [Slot], top: usize, bottom: usize, slot: Slot) {
    let mut hole = top;
    let mut at = hole;
    let last_parent = (bottom - 1) >> 1;
    while at < last_parent {
        at = 2 * at + 2;
        if less(s[at], s[at - 1]) {
            at -= 1;
        }
        s[hole] = s[at];
        hole = at;
    }
    if at == last_parent && bottom.is_multiple_of(2) {
        s[hole] = s[bottom - 1];
        hole = bottom - 1;
    }
    while hole > top {
        let parent = (hole - 1) >> 1;
        if !less(s[parent], slot) {
            break;
        }
        s[hole] = s[parent];
        hole = parent;
    }
    s[hole] = slot;
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOLDEN: [(usize, u64, usize, usize, u64); 5] = [
        (5_000, 50, 2_500, 5_000, 0x3448_cbe9_eae0_5725),
        (5_000, 50, 2_500, 3, 0xa9a0_cbee_ecc6_a883),
        (33, 4, 0, 1, 0xe43e_265b_a7d5_f231),
        (700, 90, 0, 0, 0x3fac_5557_7a3f_049b),
        (60_000, 20_000, 55_000, 60_000, 0x3f80_1e1a_86dc_cf08),
    ];

    fn slots(count: usize, distinct: u64, sorted: usize) -> Vec<Slot> {
        let mut random = Random(count as u64);
        let mut slots: Vec<Slot> =
            (0..count).map(|_| Slot { hash: random.next() % distinct, owner: 0 }).collect();
        slots[..sorted].sort_by_key(|slot| slot.hash);
        for (at, slot) in slots.iter_mut().enumerate() {
            slot.owner = at as u32;
        }
        slots
    }

    fn digest(slots: &[Slot]) -> u64 {
        slots
            .iter()
            .fold(0, |hash, slot| (hash ^ u64::from(slot.owner)).wrapping_mul(0x100_0000_01b3).rotate_left(5))
    }

    /// Expected values were produced by calling the sort inside AssettoCorsaEVO.exe (build
    /// 27449094) on the same input. A small `ideal` forces the heap sort fallback.
    #[test]
    fn orders_equal_hashes_like_the_game() {
        for (count, distinct, sorted, ideal, expected) in GOLDEN {
            let mut s = slots(count, distinct, sorted);
            sort_range(&mut s, ideal);
            assert!(s.is_sorted_by_key(|slot| slot.hash));
            assert_eq!(digest(&s), expected, "{count} elements, ideal {ideal}");
        }
    }

    fn table(hashes: &[u64]) -> Table {
        Table { all: hashes.to_vec(), files: hashes.to_vec() }
    }

    fn mount_all(tables: &[Table]) -> Mounted {
        let mut mounted = Mounted::default();
        for table in tables {
            mounted.mount(table.all.iter().copied());
        }
        mounted
    }

    #[test]
    fn mods_win_together() {
        let mut random = Random(7);
        let stock: Vec<u64> = (0..150_000).map(|_| random.next()).collect();
        let mut stack = Stack { before: vec![table(&stock)], after: Vec::new() };
        let mut wanted = Vec::new();
        for owner in 1..=3 {
            let files: Vec<u64> =
                stock.iter().skip(owner * 100).step_by(40_000).copied().chain([owner as u64]).collect();
            // No time limit: the steps are the same everywhere, how long they take is not.
            let arranged = arrange(&stack, &files, files.len(), Duration::MAX, || true);
            assert_eq!((arranged.contested, arranged.lost.len(), arranged.others_lost), (4, 0, 0));
            let all = arranged.table.iter().map(|place| match *place {
                Place::File(file) => files[file as usize],
                Place::Filler(hash) => hash,
            });
            stack.before.push(Table { all: all.collect(), files: files.clone() });
            wanted.extend(files.into_iter().map(|hash| (hash, owner as u32)));
        }
        let mounted = mount_all(&stack.before);
        for (hash, owner) in wanted {
            assert_eq!(mounted.owner(hash), Some(owner));
        }
    }

    #[test]
    fn later_packages_keep_shared_files() {
        let stock: Vec<u64> = (0..5000).map(|n| n * 7).collect();
        let stack = Stack { before: vec![table(&stock)], after: vec![table(&[70, 700])] };
        let mine = [70, 1400];
        // The other mod cannot be helped from here, so only the limit ends the search. The first
        // round, which always runs to its end, is enough for the package's own file.
        let arranged = arrange(&stack, &mine, 2, Duration::from_secs(1), || true);
        assert_eq!((arranged.contested, arranged.lost.len()), (1, 0));
    }

    #[test]
    fn uncontested_packages_get_no_fillers() {
        let stack = Stack { before: vec![table(&[1, 2, 3])], after: Vec::new() };
        let arranged = arrange(&stack, &[10, 11, 1], 2, Duration::ZERO, || true);
        assert_eq!(arranged.table, [Place::File(0), Place::File(1), Place::File(2)]);
        assert!(arranged.lost.is_empty());
    }
}
