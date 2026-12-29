use std::fs::{self, OpenOptions};
use std::io::{Seek, SeekFrom, Write};
use std::path::Path;
use std::time::Duration;

use kspkg::mount::{Mounted, Stack};
use kspkg::{Change, Error, Package, PackageBuilder, Source, TABLE_BYTES, Tree, diff, extract, rearrange};

/// No limit: the search takes the same steps everywhere, how long they take differs.
const BUDGET: Duration = Duration::MAX;

fn build(path: &Path, stack: &Stack, files: &[(&str, &[u8])]) -> kspkg::Built {
    let mut builder = PackageBuilder::default();
    for (name, data) in files {
        builder.add(name, Source::Bytes(data.to_vec())).unwrap();
    }
    builder.write(path, stack, BUDGET, |_| true).unwrap().unwrap()
}

fn mounted(packages: &[&Package]) -> Mounted {
    let mut mounted = Mounted::default();
    for package in packages {
        mounted.mount(package.table().unwrap().all);
    }
    mounted
}

#[test]
fn files_survive_a_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.kspkg");
    let big: Vec<u8> = (0..3_000_001_u32).map(|n| (n * 7) as u8).collect();
    let files: [(&str, &[u8]); 5] = [
        ("content/Cars/x/x.car", b"0123456789"),
        (r"content\cars\x\skin.texturemips", &big),
        (r"content\big.bin", &big),
        (r"content\empty.bin", b""),
        ("root.txt", b"root"),
    ];
    build(&path, &Stack::default(), &files);

    let package = Package::open(&path).unwrap();
    assert_eq!(package.entries().len(), files.len());
    for (name, data) in files {
        let file = package.find(name).unwrap();
        assert_eq!(package.read(file).unwrap(), data, "{name}");
        assert_eq!(package.entry(file).encrypted, !name.ends_with(".texturemips"));
    }

    let file = package.find(r"content\big.bin").unwrap();
    let mut middle = [0; 13];
    package.read_at(file, 1_048_573, &mut middle).unwrap();
    assert_eq!(middle, big[1_048_573..][..13]);
    assert!(package.read_at(file, 3_000_000, &mut [0; 2]).is_err());

    let tree = Tree::new(&package).unwrap();
    let root = tree.dir(Tree::ROOT);
    assert_eq!((root.total_files, root.own_files, root.dirs.len()), (5, 1, 1));
    let cars = tree.find_dir(&package, "content/cars").unwrap();
    assert_eq!(tree.dir_path(&package, cars), r"content\cars");
    assert_eq!((tree.dir(cars).total_files, tree.dir(cars).own_files), (2, 0));
    let content = tree.find_dir(&package, "content").unwrap();
    let names: Vec<_> = tree.own_files(content).iter().map(|&file| package.name(file)).collect();
    assert_eq!(names, [r"content\big.bin", r"content\empty.bin"]);

    let found: Vec<_> = package.search(&tree, "X car").iter().map(|&file| package.name(file)).collect();
    assert_eq!(found, [r"content\cars\x\x.car", r"content\cars\x\skin.texturemips"]);
    assert!(package.search(&tree, "  ").is_empty());

    let out = dir.path().join("out");
    let result = extract(&package, tree.files(), &out, |_| true);
    assert_eq!((result.files, result.failed.len(), result.cancelled), (5, 0, false));
    assert_eq!(fs::read(out.join("content/big.bin")).unwrap(), big);
    assert_eq!(fs::read(out.join("content/empty.bin")).unwrap(), b"");

    // Cancelling keeps what was there before and leaves nothing half-written.
    let result = extract(&package, &[file], &out, |_| false);
    assert!(result.cancelled && result.files == 0);
    assert_eq!(fs::read(out.join("content/big.bin")).unwrap(), big);
    assert_eq!(fs::read_dir(out.join("content")).unwrap().count(), 3);
}

#[test]
fn mod_files_replace_stock_files() {
    let dir = tempfile::tempdir().unwrap();
    let names: Vec<String> = (0..4000).map(|n| format!(r"content\{}\{n}.bin", n % 50)).collect();
    let stock: Vec<(&str, &[u8])> = names.iter().map(|name| (name.as_str(), &b"stock"[..])).collect();
    build(&dir.path().join("content.kspkg"), &Stack::default(), &stock);
    let stock = Package::open(dir.path().join("content.kspkg")).unwrap();
    let base = Stack { before: vec![stock.table().unwrap()], after: Vec::new() };

    let modded: Vec<(&str, &[u8])> = names
        .iter()
        .step_by(500)
        .map(|name| (name.as_str(), &b"mod"[..]))
        .chain([("new.txt", &b"n"[..])])
        .collect();
    let path = dir.path().join("mod.kspkg");
    let built = build(&path, &base, &modded);
    assert_eq!((built.files, built.replaced, built.lost.len()), (9, 8, 0));

    let package = Package::open(&path).unwrap();
    assert_eq!(package.entries().len(), 9);
    let all = mounted(&[&stock, &package]);
    for entry in package.entries() {
        assert_eq!(all.owner(entry.hash), Some(1));
    }

    let changes = diff(&stock, &package, |_| true).unwrap();
    let count = |kind: fn(&Change) -> bool| changes.changes.iter().filter(|change| kind(change)).count();
    assert_eq!(count(|change| matches!(change, Change::Changed { .. })), 8);
    assert_eq!(count(|change| matches!(change, Change::Added(_))), 1);
    assert_eq!(count(|change| matches!(change, Change::Removed(_))), 3992);

    // A package laid out without regard for the game keeps its content when it is laid out again.
    let path = dir.path().join("plain.kspkg");
    build(&path, &Stack::default(), &modded);
    let built = rearrange(Package::open(&path).unwrap(), &base, BUDGET).unwrap();
    assert_eq!((built.replaced, built.lost.len()), (8, 0));
    let package = Package::open(&path).unwrap();
    let all = mounted(&[&stock, &package]);
    for (name, data) in modded {
        let file = package.find(name).unwrap();
        assert_eq!(package.read(file).unwrap(), data);
        assert_eq!(all.owner(package.entry(file).hash), Some(1));
    }
}

#[test]
fn damaged_packages_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.kspkg");
    fs::write(&path, b"short").unwrap();
    assert!(matches!(Package::open(&path), Err(Error::NoTable)));
    fs::File::create(&path).unwrap().set_len(TABLE_BYTES + 4096).unwrap();
    assert!(matches!(Package::open(&path), Err(Error::NoTable)));

    build(&path, &Stack::default(), &[("a.txt", b"aaaa"), ("b.txt", b"bbbb")]);
    let len = fs::metadata(&path).unwrap().len();
    let mut file = OpenOptions::new().write(true).open(&path).unwrap();
    file.seek(SeekFrom::Start(len - TABLE_BYTES + 0xF0)).unwrap();
    file.write_all(&[0xFF; 8]).unwrap();
    drop(file);
    assert!(matches!(Package::open(&path), Err(Error::OutOfBounds { slot: 0, .. })));
}

#[test]
fn unusable_paths_are_refused() {
    let mut builder = PackageBuilder::default();
    let mut add = |path: &str| builder.add(path, Source::Bytes(Vec::new()));
    assert!(matches!(add(r"\"), Err(Error::EmptyPath)));
    assert!(matches!(add(&"a".repeat(300)), Err(Error::PathTooLong(_))));
    add("a/b.txt").unwrap();
    assert!(matches!(add(r"A\B.txt"), Err(Error::DuplicatePath(_))));
}

#[test]
fn cancelled_builds_leave_nothing_behind() {
    let dir = tempfile::tempdir().unwrap();
    let mut builder = PackageBuilder::default();
    builder.add("a.txt", Source::Bytes(vec![1; 10])).unwrap();
    let path = dir.path().join("a.kspkg");
    assert!(builder.write(&path, &Stack::default(), BUDGET, |_| false).unwrap().is_none());
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn a_package_without_files_opens() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.kspkg");
    build(&path, &Stack::default(), &[]);
    let package = Package::open(&path).unwrap();
    let tree = Tree::new(&package).unwrap();
    assert_eq!((package.entries().len(), tree.dir(Tree::ROOT).total_files), (0, 0));
    assert_eq!(tree.dir_path(&package, Tree::ROOT), "");
}
