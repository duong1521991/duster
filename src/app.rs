//! Application state and input handling.

use crate::junk::{self, Category, JunkItem};
use crate::scanner::{self, Node, Progress, ScanOptions};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};
use sysinfo::{Disks, System};

pub const LARGE_FILES: usize = 300;
/// Files larger than this need `e` twice before they are opened in an editor.
pub const EDIT_CONFIRM_BYTES: u64 = 50 * 1024 * 1024;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Browse,
    Junk,
    Large,
}

impl Tab {
    pub const ALL: [Tab; 3] = [Tab::Browse, Tab::Junk, Tab::Large];
    pub fn title(self) -> &'static str {
        match self {
            Tab::Browse => "1 Browse",
            Tab::Junk => "2 Junk",
            Tab::Large => "3 Large files",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SortMode {
    Size,
    Name,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum JunkFocus {
    Categories,
    Items,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Mode {
    Normal,
    /// Line-wise visual selection; the anchor is an index in the current list.
    Visual {
        anchor: usize,
    },
    /// Typing a `/` or `?` search pattern.
    Search {
        backward: bool,
        input: String,
    },
    /// Typing an ex command after `:`.
    Command(String),
}

pub enum Dialog {
    Help,
    Confirm {
        items: Vec<(PathBuf, u64)>,
        total: u64,
    },
    Deleting {
        done: usize,
        total: usize,
    },
}

pub struct ScanJob {
    pub progress: Arc<Progress>,
    pub rx: Receiver<Node>,
    pub started: Instant,
}

pub enum DeleteMsg {
    Progress(usize),
    Done(Vec<(PathBuf, Result<(), String>)>, bool),
}

pub struct SysInfo {
    sys: System,
    disks: Disks,
    last: Instant,
    pub mem_used: u64,
    pub mem_total: u64,
    pub disk: Option<(String, u64, u64)>, // mount, total, available
}

impl SysInfo {
    fn new(root: &Path) -> Self {
        let mut s = SysInfo {
            sys: System::new(),
            disks: Disks::new_with_refreshed_list(),
            last: Instant::now() - Duration::from_secs(60),
            mem_used: 0,
            mem_total: 0,
            disk: None,
        };
        s.refresh(root);
        s
    }

    pub fn refresh(&mut self, root: &Path) {
        if self.last.elapsed() < Duration::from_secs(2) {
            return;
        }
        self.last = Instant::now();
        self.sys.refresh_memory();
        self.mem_total = self.sys.total_memory();
        self.mem_used = self.sys.used_memory();
        self.disks.refresh(true);
        // The disk holding `root` is the one with the longest matching mount point.
        self.disk = self
            .disks
            .list()
            .iter()
            .filter(|d| root.starts_with(d.mount_point()))
            .max_by_key(|d| d.mount_point().as_os_str().len())
            .map(|d| {
                (
                    d.mount_point().display().to_string(),
                    d.total_space(),
                    d.available_space(),
                )
            });
    }
}

pub struct App {
    pub root_path: PathBuf,
    pub opts_one_fs: bool,
    pub dry_run: bool,
    pub tree: Option<Node>,
    pub scan: Option<ScanJob>,
    pub tab: Tab,
    pub sort: SortMode,

    // Browse
    pub cwd: PathBuf,
    pub selected: usize,
    remembered: HashMap<PathBuf, usize>,

    // Junk
    pub junk: Vec<JunkItem>,
    pub junk_focus: JunkFocus,
    pub junk_cat: usize, // 0 = All, i = Category::ALL[i-1]
    pub junk_sel: usize,

    // Large files
    pub large: Vec<(PathBuf, u64)>,
    pub large_sel: usize,

    pub marked: BTreeSet<PathBuf>,
    pub dialog: Option<Dialog>,
    delete_rx: Option<Receiver<DeleteMsg>>,
    pub status: String,
    pub sys: SysInfo,
    /// Bytes deleted permanently (really freed).
    pub freed: u64,
    /// Bytes moved to the Trash (not freed until the Trash is emptied).
    pub trashed: u64,
    pub should_quit: bool,

    // Vim-style input state
    pub mode: Mode,
    /// Pending count prefix, e.g. the `5` in `5j`.
    pub count: Option<usize>,
    /// Pending first key of a two-key command (`g`, `d`, `y`, `z`, `Z`).
    pub pending: Option<char>,
    /// Last search pattern and its direction.
    pub search: Option<(String, bool)>,
    /// Whether matches of the last search are highlighted (`:noh` clears it).
    pub search_hl: bool,
    /// Rows visible in the active list (set by the UI every frame).
    pub page: Cell<usize>,
    /// Scroll offsets: browse, junk items, large files, junk categories.
    pub offsets: [Cell<usize>; 4],

    // Editor integration
    /// `--choose-file`: write the chosen file path here and quit (used by the Neovim plugin).
    pub choose_file: Option<PathBuf>,
    /// File to open in `$EDITOR`; handled by the main loop.
    pub pending_edit: Option<PathBuf>,
    /// Text to copy to the system clipboard via OSC 52; handled by the main loop.
    pub clipboard: Option<String>,
    /// Large file waiting for a confirming second `e`.
    edit_confirm: Option<PathBuf>,

    // Caches (huge folders: 100k+ entries must stay responsive)
    /// Bumped whenever the tree changes (scan finished, items deleted).
    tree_gen: Cell<u64>,
    /// Size of the marked items; invalidated on every change to `marked`.
    marked_total_cache: Cell<Option<u64>>,
    /// Name-sorted child order of a folder, keyed by (folder, tree_gen).
    name_order: RefCell<Option<(PathBuf, u64, Vec<usize>)>>,
}

impl App {
    pub fn new(root_path: PathBuf, one_fs: bool, dry_run: bool) -> Self {
        let sys = SysInfo::new(&root_path);
        let mut app = App {
            root_path,
            opts_one_fs: one_fs,
            dry_run,
            tree: None,
            scan: None,
            tab: Tab::Browse,
            sort: SortMode::Size,
            cwd: PathBuf::new(),
            selected: 0,
            remembered: HashMap::new(),
            junk: vec![],
            junk_focus: JunkFocus::Categories,
            junk_cat: 0,
            junk_sel: 0,
            large: vec![],
            large_sel: 0,
            marked: BTreeSet::new(),
            dialog: None,
            delete_rx: None,
            status: String::new(),
            sys,
            freed: 0,
            trashed: 0,
            should_quit: false,
            mode: Mode::Normal,
            count: None,
            pending: None,
            search: None,
            search_hl: false,
            page: Cell::new(20),
            offsets: Default::default(),
            choose_file: None,
            pending_edit: None,
            clipboard: None,
            edit_confirm: None,
            tree_gen: Cell::new(0),
            marked_total_cache: Cell::new(None),
            name_order: RefCell::new(None),
        };
        app.start_scan();
        app
    }

    pub fn start_scan(&mut self) {
        if self.scan.is_some() {
            return;
        }
        let progress = Arc::new(Progress::default());
        let (tx, rx) = mpsc::channel();
        let root = self.root_path.clone();
        let p = progress.clone();
        let one_fs = self.opts_one_fs;
        thread::spawn(move || {
            let tree = scanner::scan(
                &root,
                &ScanOptions {
                    one_filesystem: one_fs,
                },
                &p,
            );
            let _ = tx.send(tree);
        });
        self.scan = Some(ScanJob {
            progress,
            rx,
            started: Instant::now(),
        });
        self.status = "Scanning…".into();
    }

    /// Called every frame: picks up results from background jobs.
    pub fn tick(&mut self) {
        self.sys.refresh(&self.root_path);

        if let Some(job) = &self.scan
            && let Ok(tree) = job.rx.try_recv()
        {
            let elapsed = job.started.elapsed();
            let cancelled = job
                .progress
                .cancel
                .load(std::sync::atomic::Ordering::Relaxed);
            self.scan = None;
            self.status = format!(
                "{} {} in {} files, {:.1}s{}",
                if cancelled {
                    "Partial scan:"
                } else {
                    "Scanned"
                },
                scanner::human(tree.size),
                tree.files,
                elapsed.as_secs_f64(),
                if cancelled { " (cancelled)" } else { "" }
            );
            self.tree = Some(tree);
            self.tree_changed();
            if self.current_node().is_none() {
                self.cwd = PathBuf::new();
            }
            if !self.marked.is_empty() {
                let set: HashSet<PathBuf> = self.marked.iter().cloned().collect();
                let present = self.tree.as_ref().unwrap().sizes_of(&set);
                self.marked.retain(|p| present.contains_key(p));
                self.marks_changed();
            }
            self.refresh_derived();
        }

        let mut finished = None;
        if let Some(rx) = &self.delete_rx {
            while let Ok(msg) = rx.try_recv() {
                match msg {
                    DeleteMsg::Progress(done) => {
                        if let Some(Dialog::Deleting { done: d, .. }) = &mut self.dialog {
                            *d = done;
                        }
                    }
                    DeleteMsg::Done(results, permanent) => finished = Some((results, permanent)),
                }
            }
        }
        if let Some((results, permanent)) = finished {
            self.delete_rx = None;
            self.dialog = None;
            self.apply_delete_results(results, permanent);
        }
    }

    fn refresh_derived(&mut self) {
        if let Some(tree) = &self.tree {
            self.junk = junk::find_junk(tree);
            self.large = junk::largest_files(tree, LARGE_FILES);
        }
        self.clamp_selections();
    }

    fn clamp_selections(&mut self) {
        let n = self.current_children().len();
        self.selected = self.selected.min(n.saturating_sub(1));
        let n = self.junk_items().len();
        self.junk_sel = self.junk_sel.min(n.saturating_sub(1));
        self.large_sel = self.large_sel.min(self.large.len().saturating_sub(1));
    }

    // ---------- Browse helpers ----------

    pub fn current_node(&self) -> Option<&Node> {
        self.tree.as_ref()?.find(&self.cwd)
    }

    /// Children of the current directory in display order.
    pub fn current_children(&self) -> Vec<&Node> {
        let Some(node) = self.current_node() else {
            return vec![];
        };
        if self.sort != SortMode::Name {
            return node.children.iter().collect();
        }
        let generation = self.tree_gen.get();
        let mut cache = self.name_order.borrow_mut();
        let fresh = matches!(&*cache, Some((dir, g, order))
            if *g == generation && *dir == self.cwd && order.len() == node.children.len());
        if !fresh {
            let mut order: Vec<usize> = (0..node.children.len()).collect();
            order.sort_by_cached_key(|&i| node.children[i].name.to_string_lossy().to_lowercase());
            *cache = Some((self.cwd.clone(), generation, order));
        }
        let (_, _, order) = cache.as_ref().unwrap();
        order.iter().map(|&i| &node.children[i]).collect()
    }

    fn tree_changed(&mut self) {
        self.tree_gen.set(self.tree_gen.get() + 1);
        self.marks_changed();
    }

    fn marks_changed(&self) {
        self.marked_total_cache.set(None);
    }

    /// Whether `path` or one of its parents is marked. O(depth).
    pub fn is_marked(&self, path: &Path) -> bool {
        !self.marked.is_empty() && path.ancestors().any(|a| self.marked.contains(a))
    }

    fn selected_browse_path(&self) -> Option<(PathBuf, u64)> {
        let children = self.current_children();
        let n = children.get(self.selected)?;
        Some((self.cwd.join(&n.name), n.size))
    }

    fn enter(&mut self) {
        let children = self.current_children();
        let Some(n) = children.get(self.selected) else {
            return;
        };
        if !n.is_dir {
            return;
        }
        let next = self.cwd.join(&n.name);
        self.remembered.insert(self.cwd.clone(), self.selected);
        self.cwd = next;
        self.selected = self.remembered.get(&self.cwd).copied().unwrap_or(0);
        self.clamp_selections();
    }

    fn go_up(&mut self) {
        let Some(name) = self.cwd.file_name().map(|n| n.to_owned()) else {
            return;
        };
        self.remembered.insert(self.cwd.clone(), self.selected);
        self.cwd.pop();
        // Select the directory we came out of.
        self.selected = self
            .current_children()
            .iter()
            .position(|c| c.name == name)
            .unwrap_or(0);
    }

    /// Jump to a path (relative to root) in the browser, selecting it.
    fn reveal(&mut self, rel: &Path) {
        let parent = rel.parent().unwrap_or(Path::new("")).to_path_buf();
        let name = rel.file_name().map(|n| n.to_owned());
        self.cwd = parent;
        self.selected = self
            .current_children()
            .iter()
            .position(|c| Some(&c.name) == name.as_ref())
            .unwrap_or(0);
        self.tab = Tab::Browse;
    }

    // ---------- Junk helpers ----------

    pub fn junk_category(&self) -> Option<Category> {
        if self.junk_cat == 0 {
            None
        } else {
            Some(Category::ALL[self.junk_cat - 1])
        }
    }

    pub fn junk_items(&self) -> Vec<&JunkItem> {
        let cat = self.junk_category();
        self.junk
            .iter()
            .filter(|j| cat.is_none_or(|c| j.category == c))
            .collect()
    }

    pub fn junk_total(&self, cat: Option<Category>) -> (u64, usize) {
        self.junk
            .iter()
            .filter(|j| cat.is_none_or(|c| j.category == c))
            .fold((0, 0), |(s, n), j| (s + j.size, n + 1))
    }

    // ---------- Selection / marking ----------

    fn selected_item(&self) -> Option<(PathBuf, u64)> {
        match self.tab {
            Tab::Browse => self.selected_browse_path(),
            Tab::Junk => self
                .junk_items()
                .get(self.junk_sel)
                .map(|j| (j.path.clone(), j.size)),
            Tab::Large => self.large.get(self.large_sel).cloned(),
        }
    }

    fn visible_items(&self) -> Vec<PathBuf> {
        match self.tab {
            Tab::Browse => self
                .current_children()
                .iter()
                .map(|n| self.cwd.join(&n.name))
                .collect(),
            Tab::Junk => self.junk_items().iter().map(|j| j.path.clone()).collect(),
            Tab::Large => self.large.iter().map(|(p, _)| p.clone()).collect(),
        }
    }

    fn toggle_mark_all(&mut self) {
        let items = self.visible_items();
        if items.iter().all(|p| self.marked.contains(p)) {
            for p in &items {
                self.marked.remove(p);
            }
        } else {
            self.marked.extend(items);
        }
        self.marks_changed();
    }

    pub fn marked_total(&self) -> u64 {
        let Some(tree) = &self.tree else { return 0 };
        if let Some(t) = self.marked_total_cache.get() {
            return t;
        }
        // Count only marks that are not inside another marked folder.
        let top: HashSet<PathBuf> = self
            .marked
            .iter()
            .filter(|m| !m.ancestors().skip(1).any(|a| self.marked.contains(a)))
            .cloned()
            .collect();
        let total = tree.sizes_of(&top).values().sum();
        self.marked_total_cache.set(Some(total));
        total
    }

    // ---------- Generic access to the active list ----------

    /// Index into `offsets` for the list that currently has focus.
    pub fn list_id(&self) -> usize {
        match (self.tab, self.junk_focus) {
            (Tab::Browse, _) => 0,
            (Tab::Junk, JunkFocus::Items) => 1,
            (Tab::Junk, JunkFocus::Categories) => 3,
            (Tab::Large, _) => 2,
        }
    }

    fn on_categories(&self) -> bool {
        self.tab == Tab::Junk && self.junk_focus == JunkFocus::Categories
    }

    pub fn cur_len(&self) -> usize {
        match self.tab {
            Tab::Browse => self.current_node().map_or(0, |n| n.children.len()),
            Tab::Junk if self.on_categories() => Category::ALL.len() + 1,
            Tab::Junk => self.junk_items().len(),
            Tab::Large => self.large.len(),
        }
    }

    pub fn cur_sel(&self) -> usize {
        match self.tab {
            Tab::Browse => self.selected,
            Tab::Junk if self.on_categories() => self.junk_cat,
            Tab::Junk => self.junk_sel,
            Tab::Large => self.large_sel,
        }
    }

    fn set_sel(&mut self, i: usize) {
        let i = i.min(self.cur_len().saturating_sub(1));
        match self.tab {
            Tab::Browse => self.selected = i,
            Tab::Junk if self.on_categories() => {
                if self.junk_cat != i {
                    self.junk_sel = 0;
                }
                self.junk_cat = i;
            }
            Tab::Junk => self.junk_sel = i,
            Tab::Large => self.large_sel = i,
        }
    }

    /// Display labels of the active list (what `/` searches in).
    fn cur_labels(&self) -> Vec<String> {
        match self.tab {
            Tab::Browse => self
                .current_children()
                .iter()
                .map(|n| n.name_str())
                .collect(),
            Tab::Junk if self.on_categories() => std::iter::once("All junk".to_string())
                .chain(Category::ALL.iter().map(|c| c.label().to_string()))
                .collect(),
            Tab::Junk => self
                .junk_items()
                .iter()
                .map(|j| j.path.display().to_string())
                .collect(),
            Tab::Large => self
                .large
                .iter()
                .map(|(p, _)| p.display().to_string())
                .collect(),
        }
    }

    /// Paths of the active list, in display order (empty on the category list).
    fn cur_paths(&self) -> Vec<PathBuf> {
        if self.on_categories() {
            return vec![];
        }
        self.visible_items()
    }

    fn move_sel(&mut self, delta: isize) {
        let len = self.cur_len();
        if len == 0 {
            return;
        }
        let new = (self.cur_sel() as isize + delta).clamp(0, len as isize - 1);
        self.set_sel(new as usize);
    }

    /// Visual-mode range (inclusive) in the active list.
    pub fn visual_range(&self) -> Option<(usize, usize)> {
        match self.mode {
            Mode::Visual { anchor } => {
                let s = self.cur_sel();
                Some((anchor.min(s), anchor.max(s)))
            }
            _ => None,
        }
    }

    /// Scroll the view by `delta` rows (Ctrl-e / Ctrl-y), keeping the cursor on screen.
    fn scroll(&mut self, delta: isize) {
        let id = self.list_id();
        let len = self.cur_len();
        let page = self.page.get().max(1);
        let max_off = len.saturating_sub(page);
        let off = (self.offsets[id].get() as isize + delta).clamp(0, max_off as isize) as usize;
        self.offsets[id].set(off);
        let sel = self
            .cur_sel()
            .clamp(off, (off + page - 1).min(len.saturating_sub(1)));
        self.set_sel(sel);
    }

    /// Place the cursor line at the top / middle / bottom of the view (zt / zz / zb).
    fn scroll_cursor(&mut self, where_: char) {
        let page = self.page.get().max(1);
        let sel = self.cur_sel();
        let off = match where_ {
            't' => sel,
            'b' => sel.saturating_sub(page - 1),
            _ => sel.saturating_sub(page / 2),
        };
        self.offsets[self.list_id()].set(off);
    }

    /// Jump to the top / middle / bottom row of the view (H / M / L).
    fn jump_screen(&mut self, where_: char, count: usize) {
        let page = self.page.get().max(1);
        let off = self.offsets[self.list_id()].get();
        let len = self.cur_len();
        let last_visible = (off + page).min(len).saturating_sub(1);
        let target = match where_ {
            'H' => off + count.saturating_sub(1),
            'L' => last_visible.saturating_sub(count.saturating_sub(1)),
            _ => off + (last_visible - off.min(last_visible)) / 2,
        };
        self.set_sel(target.clamp(off.min(last_visible), last_visible));
    }

    fn switch_tab(&mut self, tab: Tab) {
        self.tab = tab;
        if matches!(self.mode, Mode::Visual { .. }) {
            self.mode = Mode::Normal;
        }
    }

    fn next_tab(&mut self, step: isize) {
        let i = Tab::ALL.iter().position(|t| *t == self.tab).unwrap_or(0) as isize;
        let n = Tab::ALL.len() as isize;
        self.switch_tab(Tab::ALL[(i + step).rem_euclid(n) as usize]);
    }

    // ---------- Search ----------

    fn search_next(&mut self, reverse: bool) {
        let Some((pat, backward)) = self.search.clone() else {
            self.status = "E35: No previous regular expression".into();
            return;
        };
        self.search_hl = true;
        let backward = backward ^ reverse;
        let labels = self.cur_labels();
        let n = labels.len();
        if n == 0 {
            return;
        }
        let sel = self.cur_sel();
        for step in 1..=n {
            let i = if backward {
                (sel + n - step % n) % n
            } else {
                (sel + step) % n
            };
            if matches_pattern(&labels[i], &pat) {
                let wrapped = if backward { i > sel } else { i < sel };
                self.set_sel(i);
                self.status = match (wrapped, backward) {
                    (true, false) => "search hit BOTTOM, continuing at TOP".into(),
                    (true, true) => "search hit TOP, continuing at BOTTOM".into(),
                    _ => format!("{}{pat}", if backward { '?' } else { '/' }),
                };
                return;
            }
        }
        self.status = format!("E486: Pattern not found: {pat}");
    }

    // ---------- Deletion ----------

    /// What an operator (delete / yank / mark) acts on: the visual range, else the
    /// marked items (only when `use_marks`), else `count` rows from the cursor.
    fn targets(&self, count: usize, use_marks: bool) -> Vec<PathBuf> {
        let paths = self.cur_paths();
        if let Some((a, b)) = self.visual_range() {
            return paths
                .get(a..=b.min(paths.len().saturating_sub(1)))
                .map_or(vec![], |s| s.to_vec());
        }
        if use_marks && !self.marked.is_empty() {
            return self.marked.iter().cloned().collect();
        }
        let sel = self.cur_sel();
        paths.into_iter().skip(sel).take(count.max(1)).collect()
    }

    fn ask_delete(&mut self, count: usize) {
        let paths = self.targets(count, true);
        self.mode = Mode::Normal;
        let Some(tree) = &self.tree else { return };
        let paths: Vec<PathBuf> = dedup_nested(paths)
            .into_iter()
            .filter(|p| !p.as_os_str().is_empty()) // never the scan root itself
            .collect();
        let sizes = tree.sizes_of(&paths.iter().cloned().collect());
        let items: Vec<(PathBuf, u64)> = paths
            .into_iter()
            .filter_map(|p| sizes.get(&p).map(|&s| (p, s)))
            .collect();
        if items.is_empty() {
            return;
        }
        let total = items.iter().map(|(_, s)| s).sum();
        self.dialog = Some(Dialog::Confirm { items, total });
    }

    fn yank(&mut self, count: usize) {
        let paths = self.targets(count, false);
        self.mode = Mode::Normal;
        if paths.is_empty() {
            return;
        }
        let text = paths
            .iter()
            .map(|p| self.root_path.join(p).display().to_string())
            .collect::<Vec<_>>()
            .join("\n");
        self.status = if paths.len() == 1 {
            format!("Yanked {text}")
        } else {
            format!("Yanked {} paths", paths.len())
        };
        self.clipboard = Some(text);
    }

    fn mark_range(&mut self, count: usize) {
        let paths = self.targets(count, false);
        let visual = self.visual_range().is_some();
        self.mode = Mode::Normal;
        if paths.is_empty() {
            return;
        }
        if paths.iter().all(|p| self.marked.contains(p)) {
            for p in &paths {
                self.marked.remove(p);
            }
        } else {
            self.marked.extend(paths.iter().cloned());
        }
        self.marks_changed();
        if !visual {
            self.move_sel(paths.len() as isize);
        }
    }

    /// `e`: open the selected file in the editor (or hand it to Neovim).
    fn edit_selected(&mut self) {
        let Some((rel, _)) = self.selected_item() else {
            return;
        };
        let abs = self.root_path.join(&rel);
        if abs.is_dir() {
            self.status = "Not a file — use Enter/l to open folders".into();
            return;
        }
        // Opening a multi-GB file in an editor can freeze it: ask for a second `e`.
        let size = self
            .tree
            .as_ref()
            .and_then(|t| t.find(&rel))
            .map_or(0, |n| n.size);
        if size > EDIT_CONFIRM_BYTES && self.edit_confirm.as_ref() != Some(&rel) {
            self.status = format!(
                "{} is {} — press e again to open it in the editor",
                rel.display(),
                scanner::human(size)
            );
            self.edit_confirm = Some(rel);
            return;
        }
        self.edit_confirm = None;
        if let Some(out) = &self.choose_file {
            match std::fs::write(out, abs.display().to_string()) {
                Ok(()) => self.should_quit = true,
                Err(e) => self.status = format!("Cannot write {}: {e}", out.display()),
            }
        } else {
            self.pending_edit = Some(abs);
        }
    }

    fn run_delete(&mut self, permanent: bool) {
        let Some(Dialog::Confirm { items, .. }) = self.dialog.take() else {
            return;
        };
        let total = items.len();
        let (tx, rx) = mpsc::channel();
        let root = self.root_path.clone();
        let dry_run = self.dry_run;
        thread::spawn(move || {
            let mut results = Vec::with_capacity(items.len());
            for (i, (rel, _)) in items.into_iter().enumerate() {
                let abs = root.join(&rel);
                let res = if dry_run {
                    Ok(())
                } else {
                    delete_path(&abs, permanent)
                };
                results.push((rel, res));
                let _ = tx.send(DeleteMsg::Progress(i + 1));
            }
            let _ = tx.send(DeleteMsg::Done(results, permanent));
        });
        self.delete_rx = Some(rx);
        self.dialog = Some(Dialog::Deleting { done: 0, total });
    }

    fn apply_delete_results(
        &mut self,
        results: Vec<(PathBuf, Result<(), String>)>,
        permanent: bool,
    ) {
        let mut freed = 0;
        let mut ok = 0;
        let mut errors = Vec::new();
        let mut done: HashSet<PathBuf> = HashSet::new();
        for (rel, res) in results {
            match res {
                Ok(()) => {
                    ok += 1;
                    done.insert(rel);
                }
                Err(e) => errors.push(format!("{}: {e}", rel.display())),
            }
        }
        if let Some(tree) = &mut self.tree
            && !done.is_empty()
        {
            let sizes = if self.dry_run {
                tree.sizes_of(&done)
            } else {
                tree.remove_many(&done)
            };
            freed = sizes.values().sum();
            self.marked
                .retain(|m| !m.ancestors().any(|a| done.contains(a)));
            self.tree_changed();
        }
        if !self.dry_run {
            if permanent {
                self.freed += freed;
            } else {
                self.trashed += freed;
            }
        }
        let verb = match (self.dry_run, permanent) {
            (true, _) => "[dry-run] would remove",
            (false, true) => "Deleted",
            (false, false) => "Moved to Trash",
        };
        self.status = format!("{verb} {ok} item(s), {}", scanner::human(freed));
        if !permanent && !self.dry_run {
            self.status
                .push_str(" — empty the Trash to actually free the space");
        }
        if !errors.is_empty() {
            self.status = format!("{} | {} error(s): {}", self.status, errors.len(), errors[0]);
        }
        if self.current_node().is_none() {
            self.cwd = PathBuf::new();
        }
        self.refresh_derived();
    }

    fn open_in_file_manager(&mut self) {
        let Some((rel, _)) = self.selected_item() else {
            return;
        };
        let abs = self.root_path.join(rel);
        let res = if cfg!(target_os = "macos") {
            std::process::Command::new("open")
                .arg("-R")
                .arg(&abs)
                .spawn()
        } else {
            let target = if abs.is_dir() {
                abs.clone()
            } else {
                abs.parent().unwrap_or(&abs).to_path_buf()
            };
            std::process::Command::new("xdg-open").arg(target).spawn()
        };
        self.status = match res {
            Ok(_) => format!("Opened {}", abs.display()),
            Err(e) => format!("Could not open file manager: {e}"),
        };
    }

    // ---------- Input ----------

    pub fn on_key(&mut self, key: KeyEvent) {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        if ctrl && key.code == KeyCode::Char('c') {
            self.should_quit = true;
            return;
        }

        match &self.dialog {
            Some(Dialog::Help) => {
                self.dialog = None;
                return;
            }
            Some(Dialog::Confirm { .. }) => {
                match key.code {
                    KeyCode::Char('y') | KeyCode::Char('t') | KeyCode::Enter => {
                        self.run_delete(false)
                    }
                    KeyCode::Char('D') => self.run_delete(true),
                    KeyCode::Char('n') | KeyCode::Esc | KeyCode::Char('q') => self.dialog = None,
                    _ => {}
                }
                return;
            }
            Some(Dialog::Deleting { .. }) => return,
            None => {}
        }

        if matches!(self.mode, Mode::Search { .. } | Mode::Command(_)) {
            self.on_key_prompt(key);
            return;
        }

        if self.scan.is_some() {
            match key.code {
                KeyCode::Char('q') | KeyCode::Esc => {
                    if let Some(job) = &self.scan {
                        job.progress
                            .cancel
                            .store(true, std::sync::atomic::Ordering::Relaxed);
                    }
                    self.status = "Cancelling scan…".into();
                }
                KeyCode::F(1) => self.dialog = Some(Dialog::Help),
                _ => {}
            }
            return;
        }

        // Count prefix: 1-9 start a count, 0 continues one.
        if let KeyCode::Char(c @ '0'..='9') = key.code
            && !ctrl
            && (c != '0' || self.count.is_some())
        {
            let d = c as usize - '0' as usize;
            self.count = Some((self.count.unwrap_or(0) * 10 + d).min(99_999));
            return;
        }

        let count_given = self.count.is_some();
        let n = self.count.take().unwrap_or(1);

        if let Some(p) = self.pending.take() {
            self.on_key_pending(p, key, n, count_given);
            return;
        }

        let visual = matches!(self.mode, Mode::Visual { .. });
        let page = self.page.get().max(1) as isize;
        let ni = n as isize;

        match (key.code, ctrl) {
            // ---- motions ----
            (KeyCode::Char('j') | KeyCode::Down, false) | (KeyCode::Char('n'), true) => {
                self.move_sel(ni)
            }
            (KeyCode::Char('k') | KeyCode::Up, false) | (KeyCode::Char('p'), true) => {
                self.move_sel(-ni)
            }
            (KeyCode::Char('d'), true) => self.move_sel(ni * (page / 2).max(1)),
            (KeyCode::Char('u'), true) => self.move_sel(-ni * (page / 2).max(1)),
            (KeyCode::Char('f'), true) | (KeyCode::PageDown, _) => self.move_sel(ni * page),
            (KeyCode::Char('b'), true) | (KeyCode::PageUp, _) => self.move_sel(-ni * page),
            (KeyCode::Char('e'), true) => self.scroll(ni),
            (KeyCode::Char('y'), true) => self.scroll(-ni),
            (KeyCode::Char('G'), false) | (KeyCode::End, _) => {
                if count_given {
                    self.set_sel(n - 1)
                } else {
                    self.set_sel(usize::MAX)
                }
            }
            (KeyCode::Home, _) => self.set_sel(0),
            (KeyCode::Char(c @ ('H' | 'M' | 'L')), false) => self.jump_screen(c, n),
            (KeyCode::Char('l') | KeyCode::Right | KeyCode::Enter, false) => self.open(),
            (
                KeyCode::Char('h') | KeyCode::Left | KeyCode::Backspace | KeyCode::Char('-'),
                false,
            ) => {
                self.mode = Mode::Normal;
                match self.tab {
                    Tab::Browse => self.go_up(),
                    Tab::Junk => self.junk_focus = JunkFocus::Categories,
                    Tab::Large => {}
                }
            }

            // ---- two-key commands ----
            (KeyCode::Char(c @ ('g' | 'z' | 'Z')), false) => {
                self.pending = Some(c);
                self.count = count_given.then_some(n);
            }
            (KeyCode::Char(c @ ('d' | 'y')), false) => {
                if visual {
                    if c == 'd' {
                        self.ask_delete(1)
                    } else {
                        self.yank(1)
                    }
                } else {
                    self.pending = Some(c);
                    self.count = count_given.then_some(n);
                }
            }

            // ---- operators ----
            (KeyCode::Char('x' | 'D') | KeyCode::Delete, false) => self.ask_delete(n),
            (KeyCode::Char('Y'), false) => self.yank(n),
            (KeyCode::Char(' '), false) => self.mark_range(n),
            (KeyCode::Char('a'), false) => self.toggle_mark_all(),
            (KeyCode::Char('u'), false) => {
                self.marked.clear();
                self.marks_changed();
            }
            (KeyCode::Char('v' | 'V'), false) => {
                self.mode = if visual || self.on_categories() {
                    Mode::Normal
                } else {
                    Mode::Visual {
                        anchor: self.cur_sel(),
                    }
                };
            }

            // ---- search & command line ----
            (KeyCode::Char(c @ ('/' | '?')), false) => {
                if self.on_categories() {
                    self.junk_focus = JunkFocus::Items;
                }
                self.mode = Mode::Search {
                    backward: c == '?',
                    input: String::new(),
                };
            }
            (KeyCode::Char('n'), false) => self.search_next(false),
            (KeyCode::Char('N'), false) => self.search_next(true),
            (KeyCode::Char(':'), false) => self.mode = Mode::Command(String::new()),

            // ---- tabs ----
            (KeyCode::Tab, _) => self.next_tab(1),
            (KeyCode::BackTab, _) => self.next_tab(-1),

            // ---- misc ----
            (KeyCode::Char('q'), false) => self.should_quit = true,
            (KeyCode::F(1), _) => self.dialog = Some(Dialog::Help),
            (KeyCode::Char('r' | 'R'), false) | (KeyCode::Char('l'), true) => self.start_scan(),
            (KeyCode::Char('s'), false) => {
                self.sort = if self.sort == SortMode::Size {
                    SortMode::Name
                } else {
                    SortMode::Size
                };
                self.selected = 0;
            }
            (KeyCode::Char('o'), false) => self.open_in_file_manager(),
            (KeyCode::Char('e'), false) => self.edit_selected(),
            (KeyCode::Char('f'), false) if self.tab != Tab::Browse => {
                if let Some((p, _)) = self.selected_item() {
                    self.reveal(&p);
                }
            }
            (KeyCode::Esc, _) => {
                if visual {
                    self.mode = Mode::Normal;
                } else if self.search_hl {
                    self.search_hl = false;
                } else {
                    self.marked.clear();
                    self.marks_changed();
                }
            }
            _ => {}
        }
    }

    /// Second key of `g…`, `d…`, `y…`, `z…`, `Z…`.
    fn on_key_pending(&mut self, p: char, key: KeyEvent, n: usize, count_given: bool) {
        let KeyCode::Char(c) = key.code else {
            return; // Esc or anything else cancels
        };
        match (p, c) {
            ('g', 'g') => self.set_sel(if count_given { n - 1 } else { 0 }),
            ('g', 't') => {
                if count_given {
                    if let Some(t) = Tab::ALL.get(n - 1) {
                        self.switch_tab(*t);
                    }
                } else {
                    self.next_tab(1)
                }
            }
            ('g', 'T') => self.next_tab(-(n as isize)),
            ('g', 'x') => self.open_in_file_manager(),
            ('g', '?') => self.dialog = Some(Dialog::Help),
            ('d', 'd') => self.ask_delete(n),
            ('y', 'y') => self.yank(n),
            ('z', 'z' | '.') => self.scroll_cursor('z'),
            ('z', 't' | '\r') => self.scroll_cursor('t'),
            ('z', 'b' | '-') => self.scroll_cursor('b'),
            ('Z', 'Z' | 'Q') => self.should_quit = true,
            _ => {}
        }
    }

    /// Typing in the `/`, `?` or `:` prompt.
    fn on_key_prompt(&mut self, key: KeyEvent) {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let input = match &mut self.mode {
            Mode::Search { input, .. } | Mode::Command(input) => input,
            _ => return,
        };
        match key.code {
            KeyCode::Esc => self.mode = Mode::Normal,
            KeyCode::Char('u') if ctrl => input.clear(),
            KeyCode::Char('w') if ctrl => {
                let trimmed = input.trim_end().len();
                let cut = input[..trimmed].rfind(' ').map_or(0, |i| i + 1);
                input.truncate(cut);
            }
            KeyCode::Backspace => {
                if input.pop().is_none() {
                    self.mode = Mode::Normal;
                }
            }
            KeyCode::Char(c) => input.push(c),
            KeyCode::Enter => match std::mem::replace(&mut self.mode, Mode::Normal) {
                Mode::Search { backward, input } => {
                    if !input.is_empty() {
                        self.search = Some((input, backward));
                    }
                    self.search_next(false);
                }
                Mode::Command(cmd) => self.run_command(cmd.trim()),
                _ => {}
            },
            _ => {}
        }
    }

    /// Ex commands typed after `:`.
    fn run_command(&mut self, cmd: &str) {
        let (name, arg) = cmd
            .split_once(' ')
            .map_or((cmd, ""), |(a, b)| (a, b.trim()));
        match name {
            "" => {}
            "q" | "q!" | "qa" | "qa!" | "quit" | "wq" | "wqa" | "x" | "xa" | "exit" => {
                self.should_quit = true
            }
            "h" | "help" => self.dialog = Some(Dialog::Help),
            "noh" | "nohlsearch" => self.search_hl = false,
            "e" | "e!" | "edit" | "rescan" => self.start_scan(),
            "sort" => {
                self.sort = match arg {
                    "name" => SortMode::Name,
                    "size" | "" => SortMode::Size,
                    _ => {
                        self.status = format!("E474: Invalid argument: {arg} (use size|name)");
                        return;
                    }
                };
                self.selected = 0;
            }
            "tabn" | "tabnext" => match arg.parse::<usize>() {
                Ok(i) if (1..=Tab::ALL.len()).contains(&i) => self.switch_tab(Tab::ALL[i - 1]),
                _ => self.next_tab(1),
            },
            "tabp" | "tabprevious" | "tabN" | "tabNext" => self.next_tab(-1),
            "tabfirst" | "tabr" | "tabrewind" => self.switch_tab(Tab::Browse),
            "tablast" => self.switch_tab(Tab::Large),
            "d" | "delete" => self.ask_delete(1),
            "marks" => {
                self.status = format!(
                    "{} marked, {}",
                    self.marked.len(),
                    scanner::human(self.marked_total())
                )
            }
            _ => {
                if let Ok(line) = name.parse::<usize>() {
                    self.set_sel(line.saturating_sub(1));
                } else {
                    self.status = format!("E492: Not an editor command: {cmd}");
                }
            }
        }
    }

    /// Enter / l / →
    fn open(&mut self) {
        self.mode = Mode::Normal;
        match self.tab {
            Tab::Browse => {
                let is_file = self
                    .current_children()
                    .get(self.selected)
                    .is_some_and(|n| !n.is_dir);
                if is_file {
                    if self.choose_file.is_some() {
                        self.edit_selected();
                    }
                } else {
                    self.enter();
                }
            }
            Tab::Junk => {
                if self.junk_focus == JunkFocus::Categories {
                    self.junk_focus = JunkFocus::Items;
                } else if let Some((p, _)) = self.selected_item() {
                    self.reveal(&p);
                }
            }
            Tab::Large => {
                if let Some((p, _)) = self.selected_item() {
                    self.reveal(&p);
                }
            }
        }
    }
}

/// Vim-like "smartcase" substring match: case-insensitive unless the
/// pattern contains an uppercase letter.
fn matches_pattern(text: &str, pat: &str) -> bool {
    if pat.chars().any(|c| c.is_uppercase()) {
        text.contains(pat)
    } else {
        text.to_lowercase().contains(&pat.to_lowercase())
    }
}

/// Used by the UI to highlight search matches.
pub fn is_match(text: &str, pat: &str) -> bool {
    !pat.is_empty() && matches_pattern(text, pat)
}

/// Drop paths that are inside another path in the list.
fn dedup_nested(mut paths: Vec<PathBuf>) -> Vec<PathBuf> {
    paths.sort();
    let mut out: Vec<PathBuf> = Vec::new();
    for p in paths {
        if out.last().is_some_and(|last| p.starts_with(last)) {
            continue;
        }
        out.push(p);
    }
    out
}

fn delete_path(abs: &Path, permanent: bool) -> Result<(), String> {
    if permanent {
        let md = std::fs::symlink_metadata(abs).map_err(|e| e.to_string())?;
        if md.is_dir() {
            std::fs::remove_dir_all(abs).map_err(|e| e.to_string())
        } else {
            std::fs::remove_file(abs).map_err(|e| e.to_string())
        }
    } else {
        trash::delete(abs).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dedup_drops_children() {
        let v = dedup_nested(vec![
            "a/b".into(),
            "a".into(),
            "c".into(),
            "a/b/c".into(),
            "ab".into(),
        ]);
        assert_eq!(v, vec![PathBuf::from("a"), "ab".into(), "c".into()]);
    }

    // ---------- End-to-end tests: real App, real files, simulated keys ----------

    use crossterm::event::KeyEventKind;
    use std::fs;

    fn key(code: KeyCode) -> KeyEvent {
        let mut k = KeyEvent::new(code, KeyModifiers::NONE);
        k.kind = KeyEventKind::Press;
        k
    }

    /// Type a Vim-style key sequence, e.g. `"3j<CR>dd<C-d><Esc>"`.
    fn keys(app: &mut App, seq: &str) {
        let mut rest = seq;
        while !rest.is_empty() {
            let (ev, len) = if rest.starts_with('<') && rest.contains('>') {
                let end = rest.find('>').unwrap();
                let name = &rest[1..end];
                let ev = match name {
                    "CR" => key(KeyCode::Enter),
                    "Esc" => key(KeyCode::Esc),
                    "BS" => key(KeyCode::Backspace),
                    "Space" => key(KeyCode::Char(' ')),
                    "Tab" => key(KeyCode::Tab),
                    "S-Tab" => key(KeyCode::BackTab),
                    "Del" => key(KeyCode::Delete),
                    "F1" => key(KeyCode::F(1)),
                    n if n.starts_with("C-") => {
                        let c = n.chars().nth(2).unwrap();
                        KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL)
                    }
                    other => panic!("unknown key <{other}>"),
                };
                (ev, end + 1)
            } else {
                let c = rest.chars().next().unwrap();
                (key(KeyCode::Char(c)), c.len_utf8())
            };
            app.on_key(ev);
            app.tick();
            rest = &rest[len..];
        }
    }

    fn write(path: &Path, bytes: usize) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, vec![1u8; bytes]).unwrap();
    }

    /// Wait until the background scan / delete job has finished.
    fn settle(app: &mut App) {
        let start = Instant::now();
        loop {
            app.tick();
            if app.scan.is_none() && app.delete_rx.is_none() {
                return;
            }
            assert!(start.elapsed() < Duration::from_secs(20), "job timed out");
            thread::sleep(Duration::from_millis(10));
        }
    }

    /// A small project tree: Rust target dir, node_modules, a big video, a source file.
    fn fixture() -> tempfile::TempDir {
        let tmp = tempfile::tempdir().unwrap();
        let r = tmp.path();
        write(&r.join("proj/Cargo.toml"), 0);
        write(&r.join("proj/target/debug/app"), 300_000);
        write(&r.join("proj/src/main.rs"), 100);
        write(&r.join("web/node_modules/lib/index.js"), 200_000);
        write(&r.join("videos/movie.mp4"), 900_000);
        tmp
    }

    fn new_app(root: &Path, dry_run: bool) -> App {
        let mut app = App::new(fs::canonicalize(root).unwrap(), false, dry_run);
        settle(&mut app);
        app
    }

    #[test]
    fn browse_sorted_by_size_and_navigation() {
        let tmp = fixture();
        let mut app = new_app(tmp.path(), true);
        let names: Vec<String> = app
            .current_children()
            .iter()
            .map(|n| n.name_str())
            .collect();
        assert_eq!(names, ["videos", "proj", "web"]);

        // Down -> proj, Enter -> inside proj, target is the biggest child.
        keys(&mut app, "j<CR>");
        assert_eq!(app.cwd, PathBuf::from("proj"));
        assert_eq!(app.current_children()[0].name_str(), "target");

        // Back up: selection returns to "proj".
        keys(&mut app, "h");
        assert_eq!(app.cwd, PathBuf::new());
        assert_eq!(app.selected, 1);

        // Sort by name.
        keys(&mut app, "s");
        let names: Vec<String> = app
            .current_children()
            .iter()
            .map(|n| n.name_str())
            .collect();
        assert_eq!(names, ["proj", "videos", "web"]);
    }

    #[test]
    fn junk_tab_finds_target_and_node_modules() {
        let tmp = fixture();
        let app = new_app(tmp.path(), true);
        let mut found: Vec<_> = app
            .junk
            .iter()
            .map(|j| (j.path.clone(), j.category))
            .collect();
        found.sort();
        assert_eq!(
            found,
            vec![
                (PathBuf::from("proj/target"), Category::BuildOutput),
                (PathBuf::from("web/node_modules"), Category::NodeModules),
            ]
        );
        assert_eq!(app.large[0].0, PathBuf::from("videos/movie.mp4"));
    }

    #[test]
    fn mark_all_junk_and_delete_permanently() {
        let tmp = fixture();
        let mut app = new_app(tmp.path(), false);
        let before = app.tree.as_ref().unwrap().size;

        // Junk tab -> items -> mark all -> delete -> D (permanent)
        keys(&mut app, "2gt<CR>a");
        assert_eq!(app.marked.len(), 2);
        keys(&mut app, "dd");
        assert!(matches!(app.dialog, Some(Dialog::Confirm { .. })));
        keys(&mut app, "D");
        settle(&mut app);

        let r = tmp.path();
        assert!(!r.join("proj/target").exists());
        assert!(!r.join("web/node_modules").exists());
        assert!(r.join("proj/src/main.rs").exists(), "source must survive");
        assert!(r.join("proj/Cargo.toml").exists());
        assert!(r.join("videos/movie.mp4").exists());

        // In-memory tree, junk list and marks are updated without a rescan.
        assert!(app.junk.is_empty());
        assert!(app.marked.is_empty());
        assert!(app.freed > 0);
        assert_eq!(app.tree.as_ref().unwrap().size, before - app.freed);
        assert!(
            app.status.starts_with("Deleted 2 item(s)"),
            "{}",
            app.status
        );
    }

    #[test]
    fn cancel_keeps_files() {
        let tmp = fixture();
        let mut app = new_app(tmp.path(), false);
        keys(&mut app, "ddn");
        settle(&mut app);
        assert!(app.dialog.is_none());
        assert!(tmp.path().join("videos/movie.mp4").exists());
        assert_eq!(app.freed, 0);
    }

    #[test]
    fn dry_run_never_deletes() {
        let tmp = fixture();
        let mut app = new_app(tmp.path(), true);
        // Delete the selected item (videos/) permanently — in dry-run mode.
        keys(&mut app, "ddD");
        settle(&mut app);
        assert!(tmp.path().join("videos/movie.mp4").exists());
        assert!(app.status.contains("dry-run"), "{}", app.status);
        assert_eq!(app.freed, 0);
    }

    #[test]
    fn delete_single_file_from_large_tab() {
        let tmp = fixture();
        let mut app = new_app(tmp.path(), false);
        keys(&mut app, "3gtxD");
        settle(&mut app);
        assert!(!tmp.path().join("videos/movie.mp4").exists());
        assert!(
            tmp.path().join("videos").is_dir(),
            "only the file is removed"
        );
        assert_eq!(app.large[0].0, PathBuf::from("proj/target/debug/app"));
    }

    #[test]
    fn marking_parent_and_child_deletes_once() {
        let tmp = fixture();
        let mut app = new_app(tmp.path(), false);
        // Mark "proj" (2nd row), then go inside and mark "target" too.
        keys(&mut app, "j<Space>");
        keys(&mut app, "k<CR><Space>");
        assert_eq!(app.marked.len(), 2);
        keys(&mut app, "dd");
        let Some(Dialog::Confirm { items, .. }) = &app.dialog else {
            panic!("no dialog")
        };
        assert_eq!(items.len(), 1, "child is covered by parent");
        keys(&mut app, "D");
        settle(&mut app);
        assert!(!tmp.path().join("proj").exists());
        assert_eq!(app.cwd, PathBuf::new(), "browser leaves the deleted folder");
    }

    #[test]
    fn find_in_tree_from_junk() {
        let tmp = fixture();
        let mut app = new_app(tmp.path(), true);
        keys(&mut app, "2gt<CR>f");
        assert!(app.tab == Tab::Browse);
        assert_eq!(app.cwd, PathBuf::from("proj"));
        assert_eq!(app.current_children()[app.selected].name_str(), "target");
    }

    #[test]
    fn rescan_picks_up_new_files() {
        let tmp = fixture();
        let mut app = new_app(tmp.path(), true);
        write(&tmp.path().join("new/huge.bin"), 2_000_000);
        keys(&mut app, "r");
        settle(&mut app);
        assert_eq!(app.current_children()[0].name_str(), "new");
    }

    #[test]
    fn quit_key() {
        let tmp = fixture();
        let mut app = new_app(tmp.path(), true);
        keys(&mut app, "q");
        assert!(app.should_quit);
    }

    // ---------- Vim motions ----------

    /// 30 files f00..f29 with decreasing sizes, so size order == name order.
    fn many_files() -> (tempfile::TempDir, App) {
        let tmp = tempfile::tempdir().unwrap();
        for i in 0..30 {
            write(&tmp.path().join(format!("f{i:02}.bin")), (40 - i) * 8192);
        }
        let app = new_app(tmp.path(), true);
        (tmp, app)
    }

    fn sel_name(app: &App) -> String {
        app.current_children()[app.selected].name_str()
    }

    #[test]
    fn vim_counts_and_jumps() {
        let (_t, mut app) = many_files();
        keys(&mut app, "j");
        assert_eq!(app.selected, 1);
        keys(&mut app, "5j");
        assert_eq!(app.selected, 6);
        keys(&mut app, "2k");
        assert_eq!(app.selected, 4);
        keys(&mut app, "G");
        assert_eq!(app.selected, 29);
        keys(&mut app, "gg");
        assert_eq!(app.selected, 0);
        keys(&mut app, "12G");
        assert_eq!(app.selected, 11);
        keys(&mut app, "3gg");
        assert_eq!(app.selected, 2);
        keys(&mut app, ":20<CR>");
        assert_eq!(app.selected, 19);
        keys(&mut app, "100j");
        assert_eq!(app.selected, 29, "counts clamp at the end");
        assert_eq!(app.count, None);
    }

    #[test]
    fn vim_paging_and_screen_jumps() {
        let (_t, mut app) = many_files();
        app.page.set(10);
        keys(&mut app, "<C-d>");
        assert_eq!(app.selected, 5);
        keys(&mut app, "<C-f>");
        assert_eq!(app.selected, 15);
        keys(&mut app, "<C-u>");
        assert_eq!(app.selected, 10);
        keys(&mut app, "<C-b>");
        assert_eq!(app.selected, 0);

        app.offsets[0].set(10); // pretend rows 10..19 are on screen
        keys(&mut app, "H");
        assert_eq!(app.selected, 10);
        keys(&mut app, "L");
        assert_eq!(app.selected, 19);
        keys(&mut app, "M");
        assert_eq!(app.selected, 14);
        keys(&mut app, "zt");
        assert_eq!(app.offsets[0].get(), 14);
        keys(&mut app, "zb");
        assert_eq!(app.offsets[0].get(), 5);
        keys(&mut app, "zz");
        assert_eq!(app.offsets[0].get(), 9);
        keys(&mut app, "<C-e>");
        assert_eq!(app.offsets[0].get(), 10);
    }

    #[test]
    fn vim_search_with_n_and_wrap() {
        let (_t, mut app) = many_files();
        keys(&mut app, "/f1<CR>");
        assert_eq!(sel_name(&app), "f10.bin");
        keys(&mut app, "n");
        assert_eq!(sel_name(&app), "f11.bin");
        keys(&mut app, "N");
        assert_eq!(sel_name(&app), "f10.bin");
        keys(&mut app, "?f2<CR>");
        assert_eq!(
            sel_name(&app),
            "f29.bin",
            "backward search wraps to the bottom"
        );
        assert!(app.status.contains("TOP"), "{}", app.status);
        keys(&mut app, "/nothing<CR>");
        assert!(app.status.starts_with("E486"), "{}", app.status);
        assert!(app.search_hl);
        keys(&mut app, ":noh<CR>");
        assert!(!app.search_hl);
        // Smartcase: uppercase pattern is case-sensitive.
        keys(&mut app, "/F1<CR>");
        assert!(app.status.starts_with("E486"));
        // Backspace on an empty prompt cancels it.
        keys(&mut app, "/<BS>");
        assert_eq!(app.mode, Mode::Normal);
    }

    #[test]
    fn vim_visual_mark_and_delete() {
        let tmp = fixture();
        let mut app = new_app(tmp.path(), false);
        // Root: videos, proj, web. Visual-select the first two and mark them.
        keys(&mut app, "Vj");
        assert_eq!(app.visual_range(), Some((0, 1)));
        keys(&mut app, "<Space>");
        assert_eq!(app.mode, Mode::Normal);
        assert_eq!(app.marked.len(), 2);
        keys(&mut app, "u");
        assert!(app.marked.is_empty());

        // Visual select web + proj from the bottom and delete them.
        keys(&mut app, "GVkd");
        let Some(Dialog::Confirm { items, .. }) = &app.dialog else {
            panic!("no dialog")
        };
        assert_eq!(items.len(), 2);
        keys(&mut app, "D");
        settle(&mut app);
        assert!(!tmp.path().join("proj").exists());
        assert!(!tmp.path().join("web").exists());
        assert!(tmp.path().join("videos").exists());
    }

    #[test]
    fn vim_count_operators() {
        let (_t, mut app) = many_files();
        keys(&mut app, "3dd");
        let Some(Dialog::Confirm { items, .. }) = &app.dialog else {
            panic!("no dialog")
        };
        let names: Vec<_> = items.iter().map(|(p, _)| p.display().to_string()).collect();
        assert_eq!(names, ["f00.bin", "f01.bin", "f02.bin"]);
        keys(&mut app, "<Esc>");
        assert!(app.dialog.is_none());

        keys(&mut app, "4<Space>");
        assert_eq!(app.marked.len(), 4);
        assert_eq!(app.selected, 4, "cursor moves past the marked rows");

        // An operator with an unknown motion is cancelled.
        keys(&mut app, "dj");
        assert!(app.dialog.is_none());
        assert_eq!(app.pending, None);
    }

    #[test]
    fn vim_yank_paths() {
        let (t, mut app) = many_files();
        keys(&mut app, "yy");
        let root = fs::canonicalize(t.path()).unwrap();
        assert_eq!(
            app.clipboard.take().unwrap(),
            root.join("f00.bin").display().to_string()
        );
        keys(&mut app, "2Y");
        assert_eq!(app.clipboard.take().unwrap().lines().count(), 2);
        keys(&mut app, "Vjjy");
        assert_eq!(app.clipboard.take().unwrap().lines().count(), 3);
        assert_eq!(app.mode, Mode::Normal);
    }

    #[test]
    fn vim_tabs_and_ex_commands() {
        let tmp = fixture();
        let mut app = new_app(tmp.path(), true);
        keys(&mut app, "gt");
        assert!(app.tab == Tab::Junk);
        keys(&mut app, "gt");
        assert!(app.tab == Tab::Large);
        keys(&mut app, "gt");
        assert!(app.tab == Tab::Browse, "gt wraps");
        keys(&mut app, "gT");
        assert!(app.tab == Tab::Large);
        keys(&mut app, "1gt");
        assert!(app.tab == Tab::Browse);
        keys(&mut app, ":tabn 2<CR>");
        assert!(app.tab == Tab::Junk);
        keys(&mut app, "<S-Tab>");
        assert!(app.tab == Tab::Browse);

        keys(&mut app, ":sort name<CR>");
        assert!(app.sort == SortMode::Name);
        keys(&mut app, ":sort bogus<CR>");
        assert!(app.status.starts_with("E474"));
        keys(&mut app, ":frobnicate<CR>");
        assert!(app.status.starts_with("E492"), "{}", app.status);
        keys(&mut app, "g?");
        assert!(matches!(app.dialog, Some(Dialog::Help)));
        keys(&mut app, "x"); // any key closes help
        assert!(app.dialog.is_none());
        keys(&mut app, ":wq<CR>");
        assert!(app.should_quit);
    }

    #[test]
    fn vim_quit_variants() {
        for seq in ["ZZ", "ZQ", ":q<CR>", ":qa!<CR>", "q", "<C-c>"] {
            let tmp = fixture();
            let mut app = new_app(tmp.path(), true);
            keys(&mut app, seq);
            assert!(app.should_quit, "{seq}");
        }
    }

    #[test]
    fn vim_minus_goes_to_parent_and_l_opens() {
        let tmp = fixture();
        let mut app = new_app(tmp.path(), true);
        keys(&mut app, "jl");
        assert_eq!(app.cwd, PathBuf::from("proj"));
        keys(&mut app, "-");
        assert_eq!(app.cwd, PathBuf::new());
    }

    #[test]
    fn huge_files_need_e_twice() {
        let tmp = tempfile::tempdir().unwrap();
        let f = fs::File::create(tmp.path().join("huge.bin")).unwrap();
        // 60 MB of real blocks (fast: written once, sparse files would count 0).
        let chunk = vec![1u8; 1 << 20];
        let mut w = std::io::BufWriter::new(f);
        for _ in 0..60 {
            std::io::Write::write_all(&mut w, &chunk).unwrap();
        }
        drop(w);
        let mut app = new_app(tmp.path(), true);
        keys(&mut app, "e");
        assert!(app.pending_edit.is_none());
        assert!(app.status.contains("press e again"), "{}", app.status);
        keys(&mut app, "e");
        assert!(app.pending_edit.is_some());
    }

    #[test]
    fn edit_file_and_choose_file_for_neovim() {
        let tmp = fixture();
        let mut app = new_app(tmp.path(), true);
        // e on a folder does nothing
        keys(&mut app, "e");
        assert!(app.pending_edit.is_none());
        // Large tab: e on a file asks the main loop to launch $EDITOR.
        keys(&mut app, "3gte");
        assert!(
            app.pending_edit
                .as_ref()
                .unwrap()
                .ends_with("videos/movie.mp4")
        );

        // With --choose-file the path is written and the app quits.
        let out = tmp.path().join("chosen.txt");
        let mut app = new_app(tmp.path(), true);
        app.choose_file = Some(out.clone());
        // Open proj/, search for src/ and open it, then Enter on main.rs chooses it.
        keys(&mut app, "j<CR>/src<CR><CR><CR>");
        assert!(app.should_quit);
        let chosen = fs::read_to_string(&out).unwrap();
        assert!(chosen.ends_with("proj/src/main.rs"), "{chosen}");
    }
}

#[cfg(test)]
mod bench {
    //! `DUSTER_BENCH_DIR=/big/tree cargo test --release bench_ -- --ignored --nocapture`
    use super::*;
    use crossterm::event::KeyEventKind;
    use ratatui::{Terminal, backend::TestBackend};

    fn key(c: char) -> KeyEvent {
        let mut k = KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE);
        k.kind = KeyEventKind::Press;
        k
    }

    #[test]
    #[ignore]
    fn bench_frames_on_big_tree() {
        let Some(dir) = std::env::var_os("DUSTER_BENCH_DIR") else {
            return;
        };
        let mut app = App::new(std::fs::canonicalize(dir).unwrap(), false, true);
        let t = Instant::now();
        while app.scan.is_some() {
            app.tick();
            thread::sleep(Duration::from_millis(5));
        }
        println!(
            "scan: {:?}, {} files",
            t.elapsed(),
            app.tree.as_ref().unwrap().files
        );
        let mut term = Terminal::new(TestBackend::new(120, 34)).unwrap();
        let mut frame = |app: &App, label: &str| {
            let t = Instant::now();
            for _ in 0..20 {
                term.draw(|f| crate::ui::draw(f, app)).unwrap();
            }
            println!(
                "{label:<40} {:>8.2} ms/frame",
                t.elapsed().as_secs_f64() * 1000.0 / 20.0
            );
        };
        frame(&app, "root (Browse)");
        // Find the biggest folder by entry count and open it.
        app.cwd = PathBuf::from("Library/Caches/flat");
        app.selected = 0;
        frame(&app, "200k-entry folder, sort by size");
        let t = Instant::now();
        for _ in 0..20 {
            app.on_key(key('j'));
        }
        println!(
            "{:<40} {:>8.2} ms/key",
            "j in 200k folder",
            t.elapsed().as_secs_f64() * 1000.0 / 20.0
        );
        app.on_key(key('s'));
        frame(&app, "200k-entry folder, sort by name");
        let t = Instant::now();
        app.on_key(key('a'));
        println!(
            "{:<40} {:>8.2} ms",
            "a (mark all 200k)",
            t.elapsed().as_secs_f64() * 1000.0
        );
        let t = Instant::now();
        let total = app.marked_total();
        println!(
            "{:<40} {:>8.2} ms ({})",
            "marked_total (cold)",
            t.elapsed().as_secs_f64() * 1000.0,
            scanner::human(total)
        );
        frame(&app, "200k folder, all marked");
        let t = Instant::now();
        app.on_key(key('d'));
        app.on_key(key('d'));
        println!(
            "{:<40} {:>8.2} ms",
            "dd -> confirm dialog",
            t.elapsed().as_secs_f64() * 1000.0
        );
        let t = Instant::now();
        app.on_key(key('D'));
        while app.dialog.is_some() {
            app.tick();
        }
        println!(
            "{:<40} {:>8.2} ms ({})",
            "delete 200k (dry run) + apply",
            t.elapsed().as_secs_f64() * 1000.0,
            app.status
        );
        app.on_key(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::NONE));
        app.tab = Tab::Junk;
        app.junk_focus = JunkFocus::Items;
        frame(&app, &format!("Junk tab ({} items)", app.junk.len()));
    }
}
