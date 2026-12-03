//! Detection of "junk": caches, build outputs and other regenerable data,
//! found by walking the already-scanned tree (no extra disk access needed
//! except a few cheap marker-file checks done on the tree itself).

use crate::scanner::Node;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Category {
    AiCache,
    AiVm,
    AiModels,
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
    pub const ALL: [Category; 11] = [
        Category::AiCache,
        Category::AiVm,
        Category::AiModels,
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
            Category::AiCache => "AI app caches",
            Category::AiVm => "AI VMs & old versions",
            Category::AiModels => "AI models",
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
            Category::AiCache => {
                "Caches, GPU shader caches, logs and update downloads of AI apps (Claude, ChatGPT, Cursor, Windsurf, Perplexity, LM Studio) and Claude Code debug logs. Conversations, projects and settings are never listed. Quit the app before cleaning."
            }
            Category::AiVm => {
                "Claude Desktop's Cowork virtual machine (vm_bundles, often 10+ GB; it grows and is never shrunk), the Claude Code builds Desktop downloads for itself, and old Claude Code versions left by updates. Re-downloaded when needed; files left inside past Cowork sessions are lost. Quit Claude first."
            }
            Category::AiModels => {
                "Downloaded model weights (Hugging Face, Ollama, LM Studio, PyTorch, Whisper), often many GB each. Safe to delete, but a model must be downloaded again before its next use."
            }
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

/// Folders that AI desktop apps keep under `Application Support/<app>` (macOS)
/// or `.config/<app>` (Linux).
const AI_APPS: &[&str] = &[
    "Claude",
    "ChatGPT",
    "Cursor",
    "Windsurf",
    "Perplexity",
    "LM Studio",
];

/// Chromium/Electron folders that only hold regenerable data.
const ELECTRON_CACHES: &[&str] = &[
    "Cache",
    "Code Cache",
    "GPUCache",
    "DawnCache",
    "DawnGraphiteCache",
    "DawnWebGPUCache",
    "GrShaderCache",
    "ShaderCache",
    "CachedData",
    "CachedExtensionVSIXs",
    "Crashpad",
    "logs",
];

/// Entries of `~/Library/Caches` or `~/.cache` that belong to AI tools
/// (bundle-id prefixes; `.ShipIt` update downloads included).
const AI_CACHE_PREFIXES: &[&str] = &[
    "com.anthropic.",
    "com.openai.",
    "ai.perplexity.",
    "com.todesktop.230313mzl4w4u92", // Cursor
    "com.exafunction.",              // Windsurf
    "ai.elementlabs.lmstudio",
    "claude-cli-nodejs", // Claude Code logs
];

/// Claude Code (`~/.claude`) folders that only hold logs and leftovers. Never
/// `projects` (transcripts, memory), `file-history` (rewind), settings or plugins.
const CLAUDE_CODE_JUNK: &[&str] = &[
    "debug",
    "shell-snapshots",
    "statsig",
    "todos",
    "logs",
    "image-cache",
];

/// Version-like folder names compare numerically: "2.1.10" > "2.1.9".
fn version_key(name: &str) -> Vec<u64> {
    name.split(|c: char| !c.is_ascii_digit())
        .filter(|p| !p.is_empty())
        .map(|p| p.parse().unwrap_or(0))
        .collect()
}

fn ends_with(ancestors: &[&OsStr], seq: &[&str]) -> bool {
    ancestors.len() >= seq.len()
        && ancestors[ancestors.len() - seq.len()..]
            .iter()
            .zip(seq)
            .all(|(a, b)| a.to_str() == Some(*b))
}

/// AI-specific rules. Only regenerable data: never conversations or settings.
fn classify_ai(name: &str, parent_node: &Node, ancestors: &[&OsStr]) -> Option<Category> {
    let at = |i: usize| {
        ancestors
            .len()
            .checked_sub(i)
            .and_then(|i| ancestors[i].to_str())
            .unwrap_or("")
    };
    let (parent, grand, great) = (at(1), at(2), at(3));

    // Model weights: one item per Hugging Face repo, so you can keep the ones you use.
    if ends_with(ancestors, &[".cache", "huggingface", "hub"])
        && ["models--", "datasets--", "spaces--"]
            .iter()
            .any(|p| name.starts_with(p))
    {
        return Some(Category::AiModels);
    }
    let model_dir = matches!(
        (grand, parent, name),
        (_, ".ollama", "models")
            | (_, ".lmstudio", "models")
            | (".cache", "lm-studio", "models")
            | (".cache", "torch", "hub")
            | (_, ".cache", "whisper")
    );
    if model_dir {
        return Some(Category::AiModels);
    }

    // macOS: Application Support/<app>; Linux: .config/<app>; Windows: AppData/Roaming/<app>.
    let support = |base: &str| matches!(base, "Application Support" | ".config" | "Roaming");

    // Claude Desktop: the Cowork VM and the Claude Code builds it downloads for itself.
    if matches!(parent, "Claude" | "Claude-3p")
        && support(grand)
        && matches!(name, "vm_bundles" | "claude-code" | "claude-code-vm")
    {
        return Some(Category::AiVm);
    }
    // Old Claude Code versions (the updater keeps them); the newest one is in use.
    if ends_with(ancestors, &[".local", "share", "claude", "versions"]) {
        let newest = parent_node
            .children
            .iter()
            .filter_map(|c| c.name.to_str())
            .max_by_key(|n| version_key(n));
        return (newest != Some(name)).then_some(Category::AiVm);
    }

    // App caches.
    if parent == ".claude" && CLAUDE_CODE_JUNK.contains(&name) {
        return Some(Category::AiCache);
    }
    if (ends_with(ancestors, &["Library", "Caches"]) || parent == ".cache")
        && AI_CACHE_PREFIXES.iter().any(|p| name.starts_with(p))
    {
        return Some(Category::AiCache);
    }
    if support(grand) && AI_APPS.contains(&parent) && ELECTRON_CACHES.contains(&name) {
        return Some(Category::AiCache);
    }
    // Cursor's snapshots/*.pack grow without limit; recreated as needed.
    if parent == "Cursor" && support(grand) && name == "snapshots" {
        return Some(Category::AiCache);
    }
    if name == "CacheStorage"
        && parent == "Service Worker"
        && AI_APPS.contains(&grand)
        && support(great)
    {
        return Some(Category::AiCache);
    }
    None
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
    let under = |seq: &[&str]| ends_with(ancestors, seq);

    if let Some(c) = classify_ai(name, parent, ancestors) {
        return Some(c);
    }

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
    walk(root, &mut ancestors, &mut path, &mut out, true, false);
    out.sort_unstable_by_key(|j| std::cmp::Reverse(j.size));
    out
}

fn walk<'a>(
    node: &'a Node,
    ancestors: &mut Vec<&'a OsStr>,
    path: &mut PathBuf,
    out: &mut Vec<JunkItem>,
    is_root: bool,
    ai_only: bool,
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
        let category = if ai_only {
            child
                .name
                .to_str()
                .and_then(|n| classify_ai(n, node, ancestors))
        } else {
            classify(child, node, ancestors)
        };
        match category {
            // A generic cache folder (~/.cache, ~/Library/Caches): pull the AI
            // items out of it so they show up in their own categories.
            Some(Category::AppCache) => {
                let start = out.len();
                walk(child, ancestors, path, out, false, true);
                if out.len() == start {
                    out.push(JunkItem {
                        path: path.clone(),
                        size: child.size,
                        category: Category::AppCache,
                    });
                } else {
                    // List the rest of the folder entry by entry, skipping
                    // anything that contains an AI item (no double counting).
                    let ai: Vec<PathBuf> = out[start..].iter().map(|j| j.path.clone()).collect();
                    for g in child.children.iter().filter(|g| g.is_dir && g.size > 0) {
                        let gp = path.join(&g.name);
                        if !ai.iter().any(|p| p.starts_with(&gp)) {
                            out.push(JunkItem {
                                path: gp,
                                size: g.size,
                                category: Category::AppCache,
                            });
                        }
                    }
                }
            }
            Some(category) => out.push(JunkItem {
                path: path.clone(),
                size: child.size,
                category,
            }),
            None => walk(child, ancestors, path, out, false, ai_only),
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
    fn detects_ai_junk_but_never_conversations() {
        let root = dir(
            "/Users/u",
            vec![
                dir(
                    "Library",
                    vec![
                        dir(
                            "Application Support",
                            vec![
                                dir(
                                    "Claude",
                                    vec![
                                        dir("Cache", vec![file("c", 70)]),
                                        dir("Code Cache", vec![file("c", 60)]),
                                        dir(
                                            "Service Worker",
                                            vec![
                                                dir("CacheStorage", vec![file("s", 40)]),
                                                dir("Database", vec![file("keep", 9)]),
                                            ],
                                        ),
                                        dir("IndexedDB", vec![file("chats", 900)]),
                                        dir("Local Storage", vec![file("keep", 9)]),
                                    ],
                                ),
                                // Not an AI app: its "Cache" is not ours to list here.
                                dir("Slack", vec![dir("Cache", vec![file("c", 80)])]),
                            ],
                        ),
                        dir(
                            "Caches",
                            vec![
                                dir("com.openai.chat", vec![file("x", 50)]),
                                dir(
                                    "com.anthropic.claudefordesktop.ShipIt",
                                    vec![file("u", 300)],
                                ),
                                dir("com.apple.Safari", vec![file("x", 20)]),
                                dir("Firefox", vec![file("x", 30)]),
                            ],
                        ),
                    ],
                ),
                dir(
                    ".cache",
                    vec![
                        dir(
                            "huggingface",
                            vec![
                                dir(
                                    "hub",
                                    vec![
                                        dir("models--meta--llama", vec![file("w", 5000)]),
                                        dir("models--openai--whisper", vec![file("w", 1000)]),
                                    ],
                                ),
                                file("token", 1),
                            ],
                        ),
                        dir("pip", vec![file("x", 10)]),
                    ],
                ),
                dir(
                    ".ollama",
                    vec![
                        dir("models", vec![file("blob", 8000)]),
                        file("id_ed25519", 1),
                    ],
                ),
            ],
        );
        let junk = find_junk(&root);
        let mut found: Vec<_> = junk
            .iter()
            .map(|j| (j.path.to_str().unwrap(), j.category, j.size))
            .collect();
        found.sort();
        assert_eq!(
            found,
            vec![
                (
                    ".cache/huggingface/hub/models--meta--llama",
                    Category::AiModels,
                    5000
                ),
                (
                    ".cache/huggingface/hub/models--openai--whisper",
                    Category::AiModels,
                    1000
                ),
                (".cache/pip", Category::AppCache, 10),
                (".ollama/models", Category::AiModels, 8000),
                (
                    "Library/Application Support/Claude/Cache",
                    Category::AiCache,
                    70
                ),
                (
                    "Library/Application Support/Claude/Code Cache",
                    Category::AiCache,
                    60
                ),
                (
                    "Library/Application Support/Claude/Service Worker/CacheStorage",
                    Category::AiCache,
                    40
                ),
                ("Library/Caches/Firefox", Category::AppCache, 30),
                (
                    "Library/Caches/com.anthropic.claudefordesktop.ShipIt",
                    Category::AiCache,
                    300
                ),
                ("Library/Caches/com.apple.Safari", Category::AppCache, 20),
                ("Library/Caches/com.openai.chat", Category::AiCache, 50),
            ]
        );
        // Without AI items a cache folder is still listed as one entry.
        let plain = dir(
            "/home/u",
            vec![dir(".cache", vec![dir("pip", vec![file("x", 10)])])],
        );
        let j = find_junk(&plain);
        assert_eq!((j.len(), j[0].path.to_str().unwrap()), (1, ".cache"));
    }

    fn chain(names: &[&str], leaf: Node) -> Node {
        names.iter().rev().fold(leaf, |acc, n| dir(n, vec![acc]))
    }

    #[test]
    fn claude_vm_old_versions_and_claude_code_logs() {
        let support = dir(
            "Claude",
            vec![
                dir(
                    "vm_bundles",
                    vec![dir("claudevm.bundle", vec![file("rootfs.img", 9000)])],
                ),
                dir("claude-code", vec![file("bin", 188)]),
                dir("IndexedDB", vec![file("chats", 50)]),
                file("claude_desktop_config.json", 1),
            ],
        );
        let versions = dir(
            "versions",
            vec![
                dir("2.1.9", vec![file("claude", 200)]),
                dir("2.1.10", vec![file("claude", 201)]),
                dir("2.0.77", vec![file("claude", 199)]),
            ],
        );
        let root = dir(
            "/Users/u",
            vec![
                chain(&["Library", "Application Support"], support),
                chain(&[".local", "share", "claude"], versions),
                dir(
                    ".claude",
                    vec![
                        dir("debug", vec![file("log", 7)]),
                        dir("shell-snapshots", vec![file("s", 3)]),
                        dir("projects", vec![file("chat.jsonl", 999)]),
                        dir("file-history", vec![file("snap", 99)]),
                        dir("plugins", vec![file("p", 5)]),
                    ],
                ),
                chain(
                    &["AppData", "Roaming", "Cursor"],
                    dir("snapshots", vec![file("x.pack", 400)]),
                ),
            ],
        );
        let mut found: Vec<_> = find_junk(&root)
            .into_iter()
            .map(|j| (j.path.to_string_lossy().into_owned(), j.category))
            .collect();
        found.sort();
        let want: Vec<(String, Category)> = vec![
            (".claude/debug", Category::AiCache),
            (".claude/shell-snapshots", Category::AiCache),
            (".local/share/claude/versions/2.0.77", Category::AiVm),
            (".local/share/claude/versions/2.1.9", Category::AiVm),
            ("AppData/Roaming/Cursor/snapshots", Category::AiCache),
            (
                "Library/Application Support/Claude/claude-code",
                Category::AiVm,
            ),
            (
                "Library/Application Support/Claude/vm_bundles",
                Category::AiVm,
            ),
        ]
        .into_iter()
        .map(|(p, c)| (p.to_string(), c))
        .collect();
        assert_eq!(
            found, want,
            "newest version, transcripts, rewind data and chats are kept"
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
