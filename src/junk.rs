//! Detection of "junk": caches, build outputs and other regenerable data,
//! found by walking the already-scanned tree (no extra disk access needed
//! except a few cheap marker-file checks done on the tree itself).

use crate::scanner::Node;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Category {
    AppCache,
    PackageCache,
    NodeModules,
    BuildOutput,
    PythonCache,
    Xcode,
    Logs,
    Trash,
}

impl Category {
    pub const ALL: [Category; 8] = [
        Category::AppCache,
        Category::PackageCache,
        Category::NodeModules,
        Category::BuildOutput,
        Category::PythonCache,
        Category::Xcode,
        Category::Logs,
        Category::Trash,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Category::AppCache => "App caches",
            Category::PackageCache => "Package manager caches",
            Category::NodeModules => "node_modules",
            Category::BuildOutput => "Build outputs",
            Category::PythonCache => "Python caches",
            Category::Xcode => "Xcode data",
            Category::Logs => "Logs",
            Category::Trash => "Trash",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Category::AppCache => "Apps rebuild these automatically. Close apps before cleaning.",
            Category::PackageCache => "Re-downloaded on demand by npm/cargo/gradle/maven/go/...",
            Category::NodeModules => "Restore with `npm install` / `pnpm i` / `yarn`.",
            Category::BuildOutput => {
                "Compiler output (cargo target, gradle build, .next, ...). Rebuilt on next build."
            }
            Category::PythonCache => {
                "__pycache__, .pytest_cache, .mypy_cache, ... recreated automatically."
            }
            Category::Xcode => {
                "DerivedData, simulator caches, old device support. Rebuilt by Xcode."
            }
            Category::Logs => "Application log files.",
            Category::Trash => "Files already in the trash. Deleting here frees space permanently.",
        }
    }
}

#[derive(Debug, Clone)]
pub struct JunkItem {
    /// Path relative to the scan root.
    pub path: PathBuf,
    pub size: u64,
    pub category: Category,
}

fn has_child(node: &Node, name: &str) -> bool {
    node.children.iter().any(|c| c.name == name)
}

/// `ancestors` holds the names from the scan root down to (and including) `parent`.
fn classify(node: &Node, parent: &Node, ancestors: &[&OsStr]) -> Option<Category> {
    if !node.is_dir {
        return None;
    }
    let name = node.name.to_str()?;
    let parent_name = ancestors.last().and_then(|n| n.to_str()).unwrap_or("");
    let grand = ancestors
        .len()
        .checked_sub(2)
        .and_then(|i| ancestors[i].to_str())
        .unwrap_or("");
    let under = |seq: &[&str]| {
        ancestors.len() >= seq.len()
            && ancestors[ancestors.len() - seq.len()..]
                .iter()
                .zip(seq)
                .all(|(a, b)| a.to_str() == Some(*b))
    };

    // --- Xcode (checked before generic caches) ---
    if under(&["Library", "Developer", "Xcode"])
        && matches!(
            name,
            "DerivedData" | "iOS DeviceSupport" | "watchOS DeviceSupport" | "Archives"
        )
    {
        return Some(Category::Xcode);
    }
    if under(&["Library", "Developer", "CoreSimulator"]) && name == "Caches" {
        return Some(Category::Xcode);
    }

    // --- Trash ---
    if name == ".Trash"
        || name == ".Trashes"
        || (name == "Trash" && parent_name == "share" && grand == ".local")
    {
        return Some(Category::Trash);
    }

    // --- Package manager caches ---
    let pkg = match (parent_name, name) {
        (".npm", "_cacache") => true,
        (".cargo", "registry") => true,
        (".cargo", "git") => true,
        (".gradle", "caches") => true,
        (".gradle", "wrapper") => true,
        (".m2", "repository") => true,
        ("pkg", "mod") if grand == "go" => true,
        (_, ".pnpm-store") => true,
        (".yarn", "cache") => true,
        (".bun", "install") => true,
        (".cocoapods", "repos") => true,
        _ => false,
    };
    if pkg {
        return Some(Category::PackageCache);
    }
    if under(&["Library", "Caches"])
        && matches!(name, "Homebrew" | "Yarn" | "pip" | "pnpm" | "CocoaPods")
    {
        return Some(Category::PackageCache);
    }

    // --- Generic app caches ---
    if name == ".cache" || (name == "Caches" && parent_name == "Library") {
        return Some(Category::AppCache);
    }

    // --- Logs ---
    if name == "Logs" && parent_name == "Library" {
        return Some(Category::Logs);
    }

    // --- Dev artifacts ---
    if name == "node_modules" {
        return Some(Category::NodeModules);
    }
    if matches!(
        name,
        "__pycache__" | ".pytest_cache" | ".mypy_cache" | ".ruff_cache" | ".tox" | ".nox"
    ) {
        return Some(Category::PythonCache);
    }
    let build = match name {
        "target" => has_child(parent, "Cargo.toml"),
        "build" => {
            has_child(parent, "build.gradle")
                || has_child(parent, "build.gradle.kts")
                || has_child(parent, "CMakeLists.txt")
                || has_child(parent, "pubspec.yaml")
        }
        ".gradle" => has_child(parent, "build.gradle") || has_child(parent, "build.gradle.kts"),
        ".next" | ".nuxt" | ".svelte-kit" | ".turbo" | ".parcel-cache" | ".angular" => true,
        ".dart_tool" => has_child(parent, "pubspec.yaml"),
        "DerivedData" => true,
        _ => false,
    };
    if build {
        return Some(Category::BuildOutput);
    }
    None
}

/// Walk the tree and collect junk directories, sorted by size (largest first).
pub fn find_junk(root: &Node) -> Vec<JunkItem> {
    let mut out = Vec::new();
    let mut ancestors: Vec<&OsStr> = Vec::new();
    let mut path = PathBuf::new();
    walk(root, &mut ancestors, &mut path, &mut out, true);
    out.sort_unstable_by_key(|j| std::cmp::Reverse(j.size));
    out
}

fn walk<'a>(
    node: &'a Node,
    ancestors: &mut Vec<&'a OsStr>,
    path: &mut PathBuf,
    out: &mut Vec<JunkItem>,
    is_root: bool,
) {
    if !is_root {
        ancestors.push(&node.name);
    } else {
        // Push the root's own name components so rules like
        // "Library/Caches" still match when scanning from inside ~/Library.
        for c in Path::new(&node.name).components() {
            if let std::path::Component::Normal(n) = c {
                ancestors.push(n);
            }
        }
    }
    for child in &node.children {
        if !child.is_dir || child.size == 0 {
            continue;
        }
        path.push(&child.name);
        if let Some(category) = classify(child, node, ancestors) {
            out.push(JunkItem {
                path: path.clone(),
                size: child.size,
                category,
            });
        } else {
            walk(child, ancestors, path, out, false);
        }
        path.pop();
    }
    if !is_root {
        ancestors.pop();
    } else {
        ancestors.clear();
    }
}

/// The `n` largest files in the tree, largest first.
pub fn largest_files(root: &Node, n: usize) -> Vec<(PathBuf, u64)> {
    use std::cmp::Reverse;
    use std::collections::BinaryHeap;

    fn walk(
        node: &Node,
        path: &mut PathBuf,
        heap: &mut BinaryHeap<Reverse<(u64, PathBuf)>>,
        n: usize,
    ) {
        for child in &node.children {
            path.push(&child.name);
            if child.is_dir {
                // Prune: a directory smaller than our current minimum can't help.
                let min = if heap.len() >= n {
                    heap.peek().map(|r| r.0.0).unwrap_or(0)
                } else {
                    0
                };
                if child.size > min {
                    walk(child, path, heap, n);
                }
            } else if heap.len() < n {
                heap.push(Reverse((child.size, path.clone())));
            } else if heap.peek().is_some_and(|r| child.size > r.0.0) {
                heap.pop();
                heap.push(Reverse((child.size, path.clone())));
            }
            path.pop();
        }
    }

    let mut heap = BinaryHeap::with_capacity(n + 1);
    walk(root, &mut PathBuf::new(), &mut heap, n);
    let mut v: Vec<_> = heap.into_iter().map(|Reverse((s, p))| (p, s)).collect();
    v.sort_unstable_by_key(|e| std::cmp::Reverse(e.1));
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, size: u64) -> Node {
        Node {
            name: name.into(),
            size,
            is_dir: false,
            files: 1,
            children: vec![],
            error: false,
        }
    }
    fn dir(name: &str, children: Vec<Node>) -> Node {
        let size = children.iter().map(|c| c.size).sum();
        let files = children.iter().map(|c| c.files).sum();
        Node {
            name: name.into(),
            size,
            is_dir: true,
            files,
            children,
            error: false,
        }
    }

    #[test]
    fn detects_common_junk() {
        let root = dir(
            "/home/u",
            vec![
                dir(".cache", vec![file("x", 100)]),
                dir(
                    "proj",
                    vec![
                        file("Cargo.toml", 1),
                        dir("target", vec![file("bin", 500)]),
                        dir(
                            "src",
                            vec![
                                file("main.rs", 2),
                                dir("__pycache__", vec![file("a.pyc", 3)]),
                            ],
                        ),
                    ],
                ),
                dir(
                    "web",
                    vec![dir(
                        "node_modules",
                        vec![dir("node_modules", vec![file("j", 50)])],
                    )],
                ),
                // "target" without Cargo.toml must NOT be flagged
                dir("other", vec![dir("target", vec![file("keep", 999)])]),
            ],
        );
        let junk = find_junk(&root);
        let found: Vec<_> = junk
            .iter()
            .map(|j| (j.path.to_str().unwrap(), j.category))
            .collect();
        assert_eq!(
            found,
            vec![
                ("proj/target", Category::BuildOutput),
                (".cache", Category::AppCache),
                ("web/node_modules", Category::NodeModules),
                ("proj/src/__pycache__", Category::PythonCache),
            ]
        );
    }

    #[test]
    fn largest_files_top_n() {
        let root = dir(
            "r",
            vec![
                dir("a", vec![file("1", 10), file("2", 30)]),
                file("3", 20),
                dir("b", vec![file("4", 5)]),
            ],
        );
        let top = largest_files(&root, 2);
        assert_eq!(
            top,
            vec![(PathBuf::from("a/2"), 30), (PathBuf::from("3"), 20)]
        );
    }
}
