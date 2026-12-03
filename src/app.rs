//! Application state and input handling.

use crate::junk::{self, Category, JunkItem};
use crate::scanner::{self, Node, Progress, ScanOptions};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};
use sysinfo::{Disks, System};

pub const LARGE_FILES: usize = 300;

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
            if self.current_node().is_none() {
                self.cwd = PathBuf::new();
            }
            self.marked
                .retain(|p| self.tree.as_ref().unwrap().find(p).is_some());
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
        let mut v: Vec<&Node> = node.children.iter().collect();
        if self.sort == SortMode::Name {
            v.sort_by_key(|n| n.name.to_string_lossy().to_lowercase());
        }
        v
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

    fn toggle_mark(&mut self) {
        if let Some((p, _)) = self.selected_item() {
            if !self.marked.remove(&p) {
                self.marked.insert(p);
            }
            self.move_sel(1);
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
    }

    pub fn marked_total(&self) -> u64 {
        let Some(tree) = &self.tree else { return 0 };
        dedup_nested(self.marked.iter().cloned().collect())
            .iter()
            .filter_map(|p| tree.find(p).map(|n| n.size))
            .sum()
    }

    fn move_sel(&mut self, delta: isize) {
        let (sel, len) = match self.tab {
            Tab::Browse => (
                &mut self.selected,
                self.tree
                    .as_ref()
                    .and_then(|t| t.find(&self.cwd))
                    .map_or(0, |n| n.children.len()),
            ),
            Tab::Junk => match self.junk_focus {
                JunkFocus::Categories => (&mut self.junk_cat, Category::ALL.len() + 1),
                JunkFocus::Items => {
                    let cat = if self.junk_cat == 0 {
                        None
                    } else {
                        Some(Category::ALL[self.junk_cat - 1])
                    };
                    let len = self
                        .junk
                        .iter()
                        .filter(|j| cat.is_none_or(|c| j.category == c))
                        .count();
                    (&mut self.junk_sel, len)
                }
            },
            Tab::Large => (&mut self.large_sel, self.large.len()),
        };
        if len == 0 {
            *sel = 0;
            return;
        }
        let new = (*sel as isize + delta).clamp(0, len as isize - 1);
        *sel = new as usize;
        if self.tab == Tab::Junk && self.junk_focus == JunkFocus::Categories {
            self.junk_sel = 0;
        }
    }

    // ---------- Deletion ----------

    fn ask_delete(&mut self) {
        let paths: Vec<PathBuf> = if self.marked.is_empty() {
            self.selected_item().map(|(p, _)| p).into_iter().collect()
        } else {
            self.marked.iter().cloned().collect()
        };
        let Some(tree) = &self.tree else { return };
        let items: Vec<(PathBuf, u64)> = dedup_nested(paths)
            .into_iter()
            .filter(|p| !p.as_os_str().is_empty()) // never the scan root itself
            .filter_map(|p| tree.find(&p).map(|n| (p, n.size)))
            .collect();
        if items.is_empty() {
            return;
        }
        let total = items.iter().map(|(_, s)| s).sum();
        self.dialog = Some(Dialog::Confirm { items, total });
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
        if let Some(tree) = &mut self.tree {
            for (rel, res) in results {
                match res {
                    Ok(()) => {
                        ok += 1;
                        if !self.dry_run {
                            if let Some(n) = tree.remove(&rel) {
                                freed += n.size;
                            }
                        } else if let Some(n) = tree.find(&rel) {
                            freed += n.size;
                        }
                        self.marked.retain(|m| !m.starts_with(&rel));
                    }
                    Err(e) => errors.push(format!("{}: {e}", rel.display())),
                }
            }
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
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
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
                KeyCode::Char('?') => self.dialog = Some(Dialog::Help),
                _ => {}
            }
            return;
        }

        match key.code {
            KeyCode::Char('q') => self.should_quit = true,
            KeyCode::Char('?') => self.dialog = Some(Dialog::Help),
            KeyCode::Char('1') => self.tab = Tab::Browse,
            KeyCode::Char('2') => self.tab = Tab::Junk,
            KeyCode::Char('3') => self.tab = Tab::Large,
            KeyCode::Tab => {
                let i = Tab::ALL.iter().position(|t| *t == self.tab).unwrap_or(0);
                self.tab = Tab::ALL[(i + 1) % Tab::ALL.len()];
            }
            KeyCode::Up | KeyCode::Char('k') => self.move_sel(-1),
            KeyCode::Down | KeyCode::Char('j') => self.move_sel(1),
            KeyCode::PageUp => self.move_sel(-15),
            KeyCode::PageDown => self.move_sel(15),
            KeyCode::Home | KeyCode::Char('g') => self.move_sel(-1_000_000),
            KeyCode::End | KeyCode::Char('G') => self.move_sel(1_000_000),
            KeyCode::Char(' ') => {
                if !(self.tab == Tab::Junk && self.junk_focus == JunkFocus::Categories) {
                    self.toggle_mark();
                }
            }
            KeyCode::Char('a') => self.toggle_mark_all(),
            KeyCode::Char('u') => self.marked.clear(),
            KeyCode::Char('d') | KeyCode::Delete => self.ask_delete(),
            KeyCode::Char('r') => self.start_scan(),
            KeyCode::Char('s') => {
                self.sort = if self.sort == SortMode::Size {
                    SortMode::Name
                } else {
                    SortMode::Size
                };
                self.selected = 0;
            }
            KeyCode::Char('o') => self.open_in_file_manager(),
            KeyCode::Char('f') if self.tab != Tab::Browse => {
                if let Some((p, _)) = self.selected_item() {
                    self.reveal(&p);
                }
            }
            KeyCode::Enter | KeyCode::Right | KeyCode::Char('l') => match self.tab {
                Tab::Browse => self.enter(),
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
            },
            KeyCode::Left | KeyCode::Backspace | KeyCode::Char('h') => match self.tab {
                Tab::Browse => self.go_up(),
                Tab::Junk => self.junk_focus = JunkFocus::Categories,
                Tab::Large => {}
            },
            KeyCode::Esc => {
                if !self.marked.is_empty() {
                    self.marked.clear();
                } else if self.tab == Tab::Browse {
                    self.go_up();
                }
            }
            _ => {}
        }
    }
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

    fn press(app: &mut App, keys: &[KeyCode]) {
        for k in keys {
            app.on_key(key(*k));
            app.tick();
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
        press(&mut app, &[KeyCode::Down, KeyCode::Enter]);
        assert_eq!(app.cwd, PathBuf::from("proj"));
        assert_eq!(app.current_children()[0].name_str(), "target");

        // Back up: selection returns to "proj".
        press(&mut app, &[KeyCode::Left]);
        assert_eq!(app.cwd, PathBuf::new());
        assert_eq!(app.selected, 1);

        // Sort by name.
        press(&mut app, &[KeyCode::Char('s')]);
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
        press(
            &mut app,
            &[KeyCode::Char('2'), KeyCode::Enter, KeyCode::Char('a')],
        );
        assert_eq!(app.marked.len(), 2);
        press(&mut app, &[KeyCode::Char('d')]);
        assert!(matches!(app.dialog, Some(Dialog::Confirm { .. })));
        press(&mut app, &[KeyCode::Char('D')]);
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
        press(&mut app, &[KeyCode::Char('d'), KeyCode::Char('n')]);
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
        press(&mut app, &[KeyCode::Char('d'), KeyCode::Char('D')]);
        settle(&mut app);
        assert!(tmp.path().join("videos/movie.mp4").exists());
        assert!(app.status.contains("dry-run"), "{}", app.status);
        assert_eq!(app.freed, 0);
    }

    #[test]
    fn delete_single_file_from_large_tab() {
        let tmp = fixture();
        let mut app = new_app(tmp.path(), false);
        press(
            &mut app,
            &[KeyCode::Char('3'), KeyCode::Char('d'), KeyCode::Char('D')],
        );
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
        press(&mut app, &[KeyCode::Down, KeyCode::Char(' ')]);
        press(&mut app, &[KeyCode::Up, KeyCode::Enter, KeyCode::Char(' ')]);
        assert_eq!(app.marked.len(), 2);
        press(&mut app, &[KeyCode::Char('d')]);
        let Some(Dialog::Confirm { items, .. }) = &app.dialog else {
            panic!("no dialog")
        };
        assert_eq!(items.len(), 1, "child is covered by parent");
        press(&mut app, &[KeyCode::Char('D')]);
        settle(&mut app);
        assert!(!tmp.path().join("proj").exists());
        assert_eq!(app.cwd, PathBuf::new(), "browser leaves the deleted folder");
    }

    #[test]
    fn find_in_tree_from_junk() {
        let tmp = fixture();
        let mut app = new_app(tmp.path(), true);
        press(
            &mut app,
            &[KeyCode::Char('2'), KeyCode::Enter, KeyCode::Char('f')],
        );
        assert!(app.tab == Tab::Browse);
        assert_eq!(app.cwd, PathBuf::from("proj"));
        assert_eq!(app.current_children()[app.selected].name_str(), "target");
    }

    #[test]
    fn rescan_picks_up_new_files() {
        let tmp = fixture();
        let mut app = new_app(tmp.path(), true);
        write(&tmp.path().join("new/huge.bin"), 2_000_000);
        press(&mut app, &[KeyCode::Char('r')]);
        settle(&mut app);
        assert_eq!(app.current_children()[0].name_str(), "new");
    }

    #[test]
    fn quit_key() {
        let tmp = fixture();
        let mut app = new_app(tmp.path(), true);
        press(&mut app, &[KeyCode::Char('q')]);
        assert!(app.should_quit);
    }
}
