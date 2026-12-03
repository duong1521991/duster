//! Parallel filesystem scanner that builds an in-memory size tree.

use rayon::prelude::*;
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

#[derive(Debug, Clone)]
pub struct Node {
    pub name: OsString,
    /// Bytes actually used on disk (allocated blocks), summed over the subtree.
    pub size: u64,
    pub is_dir: bool,
    /// Number of files in this subtree (1 for a file).
    pub files: u64,
    pub children: Vec<Node>,
    /// Set when the directory could not be read (permission denied, ...).
    pub error: bool,
}

impl Node {
    pub fn name_str(&self) -> String {
        self.name.to_string_lossy().into_owned()
    }

    pub fn sort_by_size(&mut self) {
        self.children
            .sort_unstable_by(|a, b| b.size.cmp(&a.size).then_with(|| a.name.cmp(&b.name)));
    }

    /// Find a descendant by a path relative to this node.
    pub fn find(&self, rel: &Path) -> Option<&Node> {
        let mut cur = self;
        for comp in rel.components() {
            let Component::Normal(name) = comp else {
                continue;
            };
            cur = cur.children.iter().find(|c| c.name == name)?;
        }
        Some(cur)
    }
}

/// Every proper ancestor (prefix) of the given relative paths, excluding "".
fn ancestor_set<'a>(paths: impl Iterator<Item = &'a PathBuf>) -> HashSet<PathBuf> {
    let mut set = HashSet::new();
    for p in paths {
        let mut a = p.parent();
        while let Some(x) = a {
            if x.as_os_str().is_empty() || !set.insert(x.to_path_buf()) {
                break; // reached the root, or the rest of the chain is already in
            }
            a = x.parent();
        }
    }
    set
}

impl Node {
    /// Sizes of many descendants in a single pass over the tree. Only the
    /// branches leading to `targets` are visited, so this is O(visited nodes)
    /// instead of one linear child search per target. Missing paths are omitted.
    pub fn sizes_of(&self, targets: &HashSet<PathBuf>) -> HashMap<PathBuf, u64> {
        fn walk(
            node: &Node,
            cur: &mut PathBuf,
            targets: &HashSet<PathBuf>,
            prefixes: &HashSet<PathBuf>,
            out: &mut HashMap<PathBuf, u64>,
        ) {
            for child in &node.children {
                cur.push(&child.name);
                if targets.contains(cur.as_path()) {
                    out.insert(cur.clone(), child.size);
                }
                if child.is_dir && prefixes.contains(cur.as_path()) {
                    walk(child, cur, targets, prefixes, out);
                }
                cur.pop();
            }
        }
        let prefixes = ancestor_set(targets.iter());
        let mut out = HashMap::with_capacity(targets.len());
        walk(self, &mut PathBuf::new(), targets, &prefixes, &mut out);
        out
    }

    /// Remove many descendants in a single pass and fix up the sizes of every
    /// ancestor. Returns the removed paths with their sizes.
    pub fn remove_many(&mut self, targets: &HashSet<PathBuf>) -> HashMap<PathBuf, u64> {
        /// Returns the (bytes, files) removed below `node`.
        fn walk(
            node: &mut Node,
            cur: &mut PathBuf,
            targets: &HashSet<PathBuf>,
            prefixes: &HashSet<PathBuf>,
            out: &mut HashMap<PathBuf, u64>,
        ) -> (u64, u64) {
            let (mut size, mut files) = (0, 0);
            node.children.retain(|c| {
                cur.push(&c.name);
                let hit = targets.contains(cur.as_path());
                if hit {
                    out.insert(cur.clone(), c.size);
                    size += c.size;
                    files += c.files;
                }
                cur.pop();
                !hit
            });
            for child in node.children.iter_mut().filter(|c| c.is_dir) {
                cur.push(&child.name);
                if prefixes.contains(cur.as_path()) {
                    let (s, f) = walk(child, cur, targets, prefixes, out);
                    size += s;
                    files += f;
                }
                cur.pop();
            }
            // Subtract instead of re-summing: a folder's own blocks stay counted.
            node.size = node.size.saturating_sub(size);
            node.files = node.files.saturating_sub(files);
            (size, files)
        }
        let prefixes = ancestor_set(targets.iter());
        let mut out = HashMap::with_capacity(targets.len());
        walk(self, &mut PathBuf::new(), targets, &prefixes, &mut out);
        out
    }
}

/// Live counters shared with the UI while a scan runs.
#[derive(Default)]
pub struct Progress {
    pub files: AtomicU64,
    pub dirs: AtomicU64,
    pub bytes: AtomicU64,
    pub errors: AtomicU64,
    pub cancel: AtomicBool,
    pub current: Mutex<PathBuf>,
}

pub struct ScanOptions {
    /// Do not cross filesystem boundaries (like `du -x`).
    pub one_filesystem: bool,
}

struct Ctx<'a> {
    progress: &'a Progress,
    opts: &'a ScanOptions,
    root_dev: u64,
    /// (dev, inode) of hard-linked files already counted.
    seen_inodes: Mutex<HashSet<(u64, u64)>>,
}

#[cfg(unix)]
fn disk_usage(md: &fs::Metadata) -> u64 {
    use std::os::unix::fs::MetadataExt;
    md.blocks() * 512
}

#[cfg(not(unix))]
fn disk_usage(md: &fs::Metadata) -> u64 {
    md.len()
}

#[cfg(unix)]
fn dev_of(md: &fs::Metadata) -> u64 {
    use std::os::unix::fs::MetadataExt;
    md.dev()
}

#[cfg(not(unix))]
fn dev_of(_md: &fs::Metadata) -> u64 {
    0
}

/// Returns true if this file is a hard link we have already counted.
#[cfg(unix)]
fn is_dup_hardlink(ctx: &Ctx, md: &fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    if md.nlink() <= 1 {
        return false;
    }
    !ctx.seen_inodes.lock().unwrap().insert((md.dev(), md.ino()))
}

#[cfg(not(unix))]
fn is_dup_hardlink(_ctx: &Ctx, _md: &fs::Metadata) -> bool {
    false
}

pub fn scan(root: &Path, opts: &ScanOptions, progress: &Progress) -> Node {
    let md = fs::symlink_metadata(root);
    let root_dev = md.as_ref().map(dev_of).unwrap_or(0);
    let ctx = Ctx {
        progress,
        opts,
        root_dev,
        seen_inodes: Mutex::new(HashSet::new()),
    };
    let name = root.as_os_str().to_owned();
    match md {
        Ok(md) if md.is_dir() => scan_dir(&ctx, root, name),
        Ok(md) => Node {
            name,
            size: disk_usage(&md),
            is_dir: false,
            files: 1,
            children: vec![],
            error: false,
        },
        Err(_) => Node {
            name,
            size: 0,
            is_dir: true,
            files: 0,
            children: vec![],
            error: true,
        },
    }
}

fn scan_dir(ctx: &Ctx, path: &Path, name: OsString) -> Node {
    let p = ctx.progress;
    p.dirs.fetch_add(1, Ordering::Relaxed);
    if let Ok(mut cur) = p.current.try_lock() {
        *cur = path.to_path_buf();
    }

    let mut node = Node {
        name,
        size: 0,
        is_dir: true,
        files: 0,
        children: vec![],
        error: false,
    };
    if p.cancel.load(Ordering::Relaxed) {
        return node;
    }

    let entries = match fs::read_dir(path) {
        Ok(rd) => rd.filter_map(Result::ok).collect::<Vec<_>>(),
        Err(_) => {
            p.errors.fetch_add(1, Ordering::Relaxed);
            node.error = true;
            return node;
        }
    };

    let children: Vec<Node> = entries
        .into_par_iter()
        .filter_map(|entry| {
            let child_path = entry.path();
            let md = fs::symlink_metadata(&child_path).ok()?;
            if md.is_dir() {
                if ctx.opts.one_filesystem && dev_of(&md) != ctx.root_dev {
                    return None;
                }
                Some(scan_dir(ctx, &child_path, entry.file_name()))
            } else {
                // Regular files, symlinks (not followed), sockets, ...
                let size = if is_dup_hardlink(ctx, &md) {
                    0
                } else {
                    disk_usage(&md)
                };
                p.files.fetch_add(1, Ordering::Relaxed);
                p.bytes.fetch_add(size, Ordering::Relaxed);
                Some(Node {
                    name: entry.file_name(),
                    size,
                    is_dir: false,
                    files: 1,
                    children: vec![],
                    error: false,
                })
            }
        })
        .collect();

    node.size = children.iter().map(|c| c.size).sum();
    node.files = children.iter().map(|c| c.files).sum();
    node.children = children;
    node.sort_by_size();
    node
}

pub fn human(bytes: u64) -> String {
    const UNITS: [&str; 6] = ["B", "KB", "MB", "GB", "TB", "PB"];
    let mut v = bytes as f64;
    let mut i = 0;
    while v >= 1024.0 && i < UNITS.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{bytes} B")
    } else {
        format!("{v:.1} {}", UNITS[i])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn write(path: &Path, bytes: usize) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut f = fs::File::create(path).unwrap();
        f.write_all(&vec![7u8; bytes]).unwrap();
    }

    #[test]
    fn scans_and_sorts_by_size() {
        let tmp = tempfile::tempdir().unwrap();
        write(&tmp.path().join("small/a.txt"), 10);
        write(&tmp.path().join("big/b.bin"), 200_000);
        write(&tmp.path().join("big/sub/c.bin"), 100_000);

        let progress = Progress::default();
        let root = scan(
            tmp.path(),
            &ScanOptions {
                one_filesystem: false,
            },
            &progress,
        );

        assert_eq!(root.files, 3);
        assert_eq!(root.children[0].name, "big");
        assert!(root.children[0].size >= 300_000);
        assert_eq!(root.size, root.children.iter().map(|c| c.size).sum::<u64>());
    }

    #[test]
    fn remove_updates_ancestor_sizes() {
        let tmp = tempfile::tempdir().unwrap();
        write(&tmp.path().join("big/sub/c.bin"), 100_000);
        write(&tmp.path().join("big/d.bin"), 50_000);

        let progress = Progress::default();
        let mut root = scan(
            tmp.path(),
            &ScanOptions {
                one_filesystem: false,
            },
            &progress,
        );
        let before = root.size;
        let removed = root.remove_many(&[PathBuf::from("big/sub")].into_iter().collect());
        let removed_size = removed[Path::new("big/sub")];

        assert_eq!(root.size, before - removed_size);
        assert_eq!(root.find(Path::new("big")).unwrap().size, root.size);
        assert!(root.find(Path::new("big/sub")).is_none());
        assert_eq!(root.files, 1);
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_not_followed_and_hardlinks_counted_once() {
        let tmp = tempfile::tempdir().unwrap();
        let r = tmp.path();
        write(&r.join("data/big.bin"), 500_000);
        // A symlink to the big folder must not add its size again.
        std::os::unix::fs::symlink(r.join("data"), r.join("link")).unwrap();
        // A hard link to the same file must not be counted twice.
        fs::hard_link(r.join("data/big.bin"), r.join("data/big-hardlink.bin")).unwrap();

        let root = scan(
            r,
            &ScanOptions {
                one_filesystem: false,
            },
            &Progress::default(),
        );
        let data = root.find(Path::new("data")).unwrap();
        // Whichever link is seen first carries the size, the other counts 0.
        let a = root.find(Path::new("data/big.bin")).unwrap().size;
        let b = root.find(Path::new("data/big-hardlink.bin")).unwrap().size;
        assert!(a.min(b) == 0 && a.max(b) >= 500_000, "{a} {b}");
        assert_eq!(data.size, a + b, "hard link counted once");
        assert!(
            root.find(Path::new("link")).unwrap().size < 4096,
            "symlink not followed"
        );
        assert!(root.find(Path::new("link/big.bin")).is_none());
    }

    #[test]
    fn cancelled_scan_returns_partial_tree() {
        let tmp = tempfile::tempdir().unwrap();
        write(&tmp.path().join("a/b/c.bin"), 1000);
        let progress = Progress::default();
        progress.cancel.store(true, Ordering::Relaxed);
        let root = scan(
            tmp.path(),
            &ScanOptions {
                one_filesystem: false,
            },
            &progress,
        );
        assert!(root.children.is_empty());
        assert_eq!(root.size, 0);
    }

    #[test]
    fn missing_root_is_reported_not_panicking() {
        let root = scan(
            Path::new("/definitely/not/here"),
            &ScanOptions {
                one_filesystem: false,
            },
            &Progress::default(),
        );
        assert!(root.error);
        assert_eq!(root.size, 0);
    }

    #[test]
    fn batch_sizes_and_removal() {
        let tmp = tempfile::tempdir().unwrap();
        write(&tmp.path().join("a/x.bin"), 100_000);
        write(&tmp.path().join("a/y.bin"), 50_000);
        write(&tmp.path().join("b/c/z.bin"), 30_000);
        write(&tmp.path().join("d.bin"), 10_000);
        let mut root = scan(
            tmp.path(),
            &ScanOptions {
                one_filesystem: false,
            },
            &Progress::default(),
        );
        let total = root.size;
        let set: HashSet<PathBuf> = ["a/x.bin", "b/c", "nope/q", "d.bin"]
            .iter()
            .map(PathBuf::from)
            .collect();

        let sizes = root.sizes_of(&set);
        assert_eq!(sizes.len(), 3, "missing path omitted");
        assert_eq!(
            sizes[Path::new("b/c")],
            root.find(Path::new("b/c")).unwrap().size
        );

        let removed = root.remove_many(&set);
        assert_eq!(removed, sizes);
        let freed: u64 = removed.values().sum();
        assert_eq!(root.size, total - freed);
        assert_eq!(
            root.find(Path::new("a")).unwrap().size,
            root.find(Path::new("a/y.bin")).unwrap().size
        );
        assert_eq!(root.find(Path::new("b")).unwrap().size, 0);
        assert!(root.find(Path::new("b/c")).is_none());
        assert_eq!(root.files, 1);
    }

    #[test]
    fn human_sizes() {
        assert_eq!(human(512), "512 B");
        assert_eq!(human(1536), "1.5 KB");
        assert_eq!(human(3 * 1024 * 1024 * 1024), "3.0 GB");
    }
}
