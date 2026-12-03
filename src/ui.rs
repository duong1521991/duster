//! Rendering with ratatui.

use crate::app::{self, App, Dialog, JunkFocus, Mode, SortMode, Tab};
use crate::junk::Category;
use crate::scanner::human;
use ratatui::{
    Frame,
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style, Stylize},
    text::{Line, Span},
    widgets::{
        Block, BorderType, Borders, Cell, Clear, Gauge, List, ListItem, ListState, Paragraph, Row,
        Table, TableState, Tabs, Wrap,
    },
};
use std::sync::atomic::Ordering;

const ACCENT: Color = Color::Cyan;
const MARK: Color = Color::Yellow;
const SPINNER: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

fn block(title: impl Into<Line<'static>>) -> Block<'static> {
    Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(Color::DarkGray))
        .title(title)
}

fn size_color(frac: f64) -> Color {
    if frac >= 0.5 {
        Color::Red
    } else if frac >= 0.2 {
        Color::LightRed
    } else if frac >= 0.05 {
        Color::Yellow
    } else {
        Color::Green
    }
}

fn bar(frac: f64, width: usize) -> String {
    let eighths = (frac.clamp(0.0, 1.0) * (width * 8) as f64).round() as usize;
    let full = eighths / 8;
    let rem = eighths % 8;
    let partial = [" ", "▏", "▎", "▍", "▌", "▋", "▊", "▉"][rem];
    let mut s = "█".repeat(full);
    if full < width {
        s.push_str(partial);
        s.push_str(&" ".repeat(width - full - 1));
    }
    s
}

pub fn draw(f: &mut Frame, app: &App) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(4), // header
            Constraint::Length(1), // tabs
            Constraint::Min(5),    // body
            Constraint::Length(2), // footer
        ])
        .split(f.area());

    draw_header(f, app, chunks[0]);
    draw_tabs(f, app, chunks[1]);
    if app.scan.is_some() {
        draw_scanning(f, app, chunks[2]);
    } else {
        match app.tab {
            Tab::Browse => draw_browse(f, app, chunks[2]),
            Tab::Junk => draw_junk(f, app, chunks[2]),
            Tab::Large => draw_large(f, app, chunks[2]),
        }
    }
    draw_footer(f, app, chunks[3]);

    match &app.dialog {
        Some(Dialog::Help) => draw_help(f),
        Some(Dialog::Confirm { items, total }) => draw_confirm(f, app, items, *total),
        Some(Dialog::Deleting { done, total }) => draw_deleting(f, *done, *total),
        None => {}
    }
}

fn draw_header(f: &mut Frame, app: &App, area: Rect) {
    let outer = block(Line::from(vec![
        Span::styled(" 🧹 duster ", Style::default().fg(ACCENT).bold()),
        Span::styled(
            format!("{} ", app.root_path.display()),
            Style::default().fg(Color::Gray),
        ),
        if app.dry_run {
            Span::styled("[DRY-RUN] ", Style::default().fg(Color::Magenta).bold())
        } else {
            Span::raw("")
        },
    ]));
    let inner = outer.inner(area);
    f.render_widget(outer, area);

    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(1), Constraint::Length(1)])
        .split(inner);

    let gauge_line = |label: &str, used: u64, total: u64| -> Gauge<'static> {
        let ratio = if total == 0 {
            0.0
        } else {
            used as f64 / total as f64
        };
        Gauge::default()
            .gauge_style(
                Style::default()
                    .fg(size_color(ratio * 0.7))
                    .bg(Color::Black),
            )
            .ratio(ratio.clamp(0.0, 1.0))
            .use_unicode(true)
            .label(format!(
                "{label}  {} / {}  ({:.0}%, {} free)",
                human(used),
                human(total),
                ratio * 100.0,
                human(total.saturating_sub(used))
            ))
    };

    if let Some((mount, total, avail)) = &app.sys.disk {
        f.render_widget(
            gauge_line(&format!("Disk {mount}"), total - avail, *total),
            rows[0],
        );
    } else {
        f.render_widget(Paragraph::new("Disk: unknown"), rows[0]);
    }
    f.render_widget(
        gauge_line("RAM", app.sys.mem_used, app.sys.mem_total),
        rows[1],
    );
}

fn draw_tabs(f: &mut Frame, app: &App, area: Rect) {
    let titles: Vec<Line> = Tab::ALL
        .iter()
        .map(|t| {
            let extra = match t {
                Tab::Junk if !app.junk.is_empty() => {
                    format!(" ({})", human(app.junk_total(None).0))
                }
                _ => String::new(),
            };
            Line::from(format!(" {}{extra} ", t.title()))
        })
        .collect();
    let idx = Tab::ALL.iter().position(|t| *t == app.tab).unwrap_or(0);
    let tabs = Tabs::new(titles)
        .select(idx)
        .style(Style::default().fg(Color::Gray))
        .highlight_style(Style::default().fg(Color::Black).bg(ACCENT).bold())
        .divider("│");
    f.render_widget(tabs, area);
}

fn draw_scanning(f: &mut Frame, app: &App, area: Rect) {
    let job = app.scan.as_ref().unwrap();
    let p = &job.progress;
    let elapsed = job.started.elapsed();
    let spin = SPINNER[(elapsed.as_millis() / 80) as usize % SPINNER.len()];
    let current = p
        .current
        .lock()
        .map(|c| c.display().to_string())
        .unwrap_or_default();
    let files = p.files.load(Ordering::Relaxed);
    let rate = files as f64 / elapsed.as_secs_f64().max(0.001);

    let text = vec![
        Line::from(""),
        Line::from(vec![
            Span::styled(
                format!("  {spin} Scanning "),
                Style::default().fg(ACCENT).bold(),
            ),
            Span::raw(app.root_path.display().to_string()),
        ]),
        Line::from(""),
        Line::from(format!("    Files:   {files}   ({rate:.0}/s)")),
        Line::from(format!("    Folders: {}", p.dirs.load(Ordering::Relaxed))),
        Line::from(format!(
            "    Size:    {}",
            human(p.bytes.load(Ordering::Relaxed))
        )),
        Line::from(format!(
            "    Errors:  {} (unreadable folders)",
            p.errors.load(Ordering::Relaxed)
        )),
        Line::from(format!("    Time:    {:.1}s", elapsed.as_secs_f64())),
        Line::from(""),
        Line::from(Span::styled(
            format!("    {current}"),
            Style::default().fg(Color::DarkGray),
        )),
        Line::from(""),
        Line::from(Span::styled(
            "    Press q / Esc to stop and browse the partial result",
            Style::default().fg(Color::DarkGray),
        )),
    ];
    f.render_widget(Paragraph::new(text).block(block(" Scanning ")), area);
}

fn mark_span(marked: bool) -> Span<'static> {
    if marked {
        Span::styled("● ", Style::default().fg(MARK).bold())
    } else {
        Span::raw("  ")
    }
}

const SEL_BG: Color = Color::Rgb(40, 50, 70);
const VISUAL_BG: Color = Color::Rgb(70, 55, 95);

/// Extra style for row `i` of the active list: visual selection and search matches.
fn row_style(app: &App, active: bool, i: usize, label: &str) -> Style {
    let mut st = Style::default();
    if active
        && let Some((a, b)) = app.visual_range()
        && (a..=b).contains(&i)
    {
        st = st.bg(VISUAL_BG);
    }
    if app.search_hl
        && let Some((pat, _)) = &app.search
        && app::is_match(label, pat)
    {
        st = st.add_modifier(Modifier::UNDERLINED);
    }
    st
}

/// Render a stateful list/table, keeping the scroll offset between frames and
/// telling the app how many rows are visible (for Ctrl-d, H/M/L, zz…).
fn list_state(app: &App, id: usize, area: Rect, selected: Option<usize>) -> ListState {
    if app.list_id() == id {
        app.page.set(area.height.saturating_sub(2).max(1) as usize);
    }
    ListState::default()
        .with_offset(app.offsets[id].get())
        .with_selected(selected)
}

fn table_state(app: &App, id: usize, area: Rect, selected: Option<usize>) -> TableState {
    if app.list_id() == id {
        app.page.set(area.height.saturating_sub(2).max(1) as usize);
    }
    TableState::default()
        .with_offset(app.offsets[id].get())
        .with_selected(selected)
}

/// Rows `start..end` of a list of `len` rows that fit in `area`, scrolled so
/// that `sel` is visible. Only these rows are built, so a folder with 200k
/// entries renders as fast as one with 20. The new offset is stored back.
fn window(app: &App, id: usize, area: Rect, sel: Option<usize>, len: usize) -> (usize, usize) {
    let page = area.height.saturating_sub(2).max(1) as usize;
    if app.list_id() == id {
        app.page.set(page);
    }
    let mut start = app.offsets[id].get().min(len.saturating_sub(1));
    if let Some(sel) = sel {
        if sel < start {
            start = sel;
        } else if sel >= start + page {
            start = sel + 1 - page;
        }
    }
    // Do not leave empty space below the last row when the list shrank.
    start = start.min(len.saturating_sub(page));
    app.offsets[id].set(start);
    (start, (start + page).min(len))
}

/// Shorten a path from the left so its end (the file or model name) stays visible.
fn fit_left(s: &str, width: usize) -> String {
    let n = s.chars().count();
    if n <= width || width < 2 {
        return s.to_string();
    }
    let tail: String = s.chars().skip(n - (width - 1)).collect();
    format!("…{tail}")
}

fn draw_browse(f: &mut Frame, app: &App, area: Rect) {
    let Some(node) = app.current_node() else {
        f.render_widget(
            Paragraph::new("Nothing scanned").block(block(" Browse ")),
            area,
        );
        return;
    };
    let children = app.current_children();
    let parent_size = node.size.max(1);
    let max = children.iter().map(|c| c.size).max().unwrap_or(1).max(1);
    let bar_w = 18usize;

    let (start, end) = window(app, 0, area, Some(app.selected), children.len());
    let items: Vec<ListItem> = children[start..end]
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let i = start + i;
            let marked = app.is_marked(&app.cwd.join(&c.name));
            let frac_parent = c.size as f64 / parent_size as f64;
            let frac_bar = c.size as f64 / max as f64;
            let color = size_color(frac_parent);
            let name_style = if c.is_dir {
                Style::default().fg(Color::LightBlue).bold()
            } else {
                Style::default()
            };
            let mut spans = vec![
                mark_span(marked),
                Span::styled(
                    format!("{:>10} ", human(c.size)),
                    Style::default().fg(color).bold(),
                ),
                Span::styled(
                    format!("{:>5.1}% ", frac_parent * 100.0),
                    Style::default().fg(Color::Gray),
                ),
                Span::styled(bar(frac_bar, bar_w), Style::default().fg(color)),
                Span::raw(" "),
                Span::styled(
                    format!("{}{}", c.name_str(), if c.is_dir { "/" } else { "" }),
                    name_style,
                ),
            ];
            if c.is_dir {
                spans.push(Span::styled(
                    format!("  {} file{}", c.files, if c.files == 1 { "" } else { "s" }),
                    Style::default().fg(Color::DarkGray),
                ));
            }
            if c.error {
                spans.push(Span::styled(
                    "  [no access]",
                    Style::default().fg(Color::Red),
                ));
            }
            ListItem::new(Line::from(spans)).style(row_style(app, true, i, &c.name_str()))
        })
        .collect();

    let crumb = if app.cwd.as_os_str().is_empty() {
        app.root_path.display().to_string()
    } else {
        app.root_path.join(&app.cwd).display().to_string()
    };
    let title = Line::from(vec![
        Span::styled(
            format!(" {crumb} "),
            Style::default().fg(Color::White).bold(),
        ),
        Span::styled(
            format!(
                "{} · {} items · {} files · sort: {} ",
                human(node.size),
                children.len(),
                node.files,
                if app.sort == SortMode::Size {
                    "size"
                } else {
                    "name"
                }
            ),
            Style::default().fg(Color::Gray),
        ),
    ]);

    let list = List::new(items)
        .block(block(title))
        .highlight_style(Style::default().bg(SEL_BG).add_modifier(Modifier::BOLD))
        .highlight_symbol("▶ ");
    let mut state = ListState::default().with_selected(Some(app.selected - start));
    f.render_stateful_widget(list, area, &mut state);
}

fn draw_junk(f: &mut Frame, app: &App, area: Rect) {
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Length(47), Constraint::Min(30)])
        .split(area);

    // Left: categories
    let mut cats: Vec<(Option<Category>, String)> = vec![(None, "All junk".to_string())];
    cats.extend(
        Category::ALL
            .iter()
            .map(|c| (Some(*c), c.label().to_string())),
    );
    let focused = app.junk_focus == JunkFocus::Categories;
    let rows: Vec<ListItem> = cats
        .iter()
        .enumerate()
        .map(|(i, (cat, label))| {
            let (size, n) = app.junk_total(*cat);
            let style = if n == 0 {
                Style::default().fg(Color::DarkGray)
            } else {
                Style::default()
            };
            ListItem::new(Line::from(vec![
                Span::styled(format!("{label:<24}"), style),
                Span::styled(
                    format!("{:>10}", human(size)),
                    style.fg(if n == 0 {
                        Color::DarkGray
                    } else {
                        Color::Yellow
                    }),
                ),
                Span::styled(format!(" {n:>4}"), Style::default().fg(Color::DarkGray)),
            ]))
            .style(row_style(app, focused, i, label))
        })
        .collect();
    let mut cat_block = block(" Categories ");
    if focused {
        cat_block = cat_block.border_style(Style::default().fg(ACCENT));
    }
    let list = List::new(rows)
        .block(cat_block)
        .highlight_style(Style::default().bg(SEL_BG).bold())
        .highlight_symbol("▶ ");

    let left = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(cats.len() as u16 + 2),
            Constraint::Min(3),
        ])
        .split(cols[0]);
    let mut state = list_state(app, 3, left[0], Some(app.junk_cat));
    f.render_stateful_widget(list, left[0], &mut state);
    app.offsets[3].set(state.offset());

    let hint = match app.junk_category() {
        Some(c) => c.hint(),
        None => {
            "Regenerable data found under the scanned folder. Mark with Space (or `a` for all, `V` for a range), then `dd` to clean."
        }
    };
    f.render_widget(
        Paragraph::new(hint)
            .wrap(Wrap { trim: true })
            .style(Style::default().fg(Color::Gray))
            .block(block(" Info ")),
        left[1],
    );

    // Right: items
    let items = app.junk_items();
    let sel = (!focused).then_some(app.junk_sel);
    let (start, end) = window(app, 1, cols[1], sel, items.len());
    // borders 2 + highlight symbol 2 + fixed columns 2+10+22 + column gaps 3
    let path_w = (cols[1].width as usize).saturating_sub(41);
    let rows: Vec<Row> = items[start..end]
        .iter()
        .enumerate()
        .map(|(i, j)| {
            let i = start + i;
            let marked = app.is_marked(&j.path);
            let label = j.path.display().to_string();
            Row::new(vec![
                Cell::from(mark_span(marked)),
                Cell::from(Span::styled(
                    human(j.size),
                    Style::default().fg(Color::Yellow).bold(),
                )),
                Cell::from(Span::styled(
                    j.category.label(),
                    Style::default().fg(Color::DarkGray),
                )),
                Cell::from(fit_left(&label, path_w)),
            ])
            .style(row_style(app, !focused, i, &label))
        })
        .collect();
    let mut item_block = block(format!(" {} items ", items.len()));
    if !focused {
        item_block = item_block.border_style(Style::default().fg(ACCENT));
    }
    let table = Table::new(
        rows,
        [
            Constraint::Length(2),
            Constraint::Length(10),
            Constraint::Length(22),
            Constraint::Min(10),
        ],
    )
    .block(item_block)
    .row_highlight_style(Style::default().bg(SEL_BG).bold())
    .highlight_symbol("▶ ");
    let mut tstate = TableState::default().with_selected(sel.map(|s| s - start));
    f.render_stateful_widget(table, cols[1], &mut tstate);
}

fn draw_large(f: &mut Frame, app: &App, area: Rect) {
    // borders 2 + highlight symbol 2 + fixed columns 2+10+13 + column gaps 3
    let path_w = (area.width as usize).saturating_sub(32);
    let max = app.large.first().map(|l| l.1).unwrap_or(1).max(1);
    let rows: Vec<Row> = app
        .large
        .iter()
        .enumerate()
        .map(|(i, (p, s))| {
            let frac = *s as f64 / max as f64;
            let label = p.display().to_string();
            Row::new(vec![
                Cell::from(mark_span(app.is_marked(p))),
                Cell::from(Span::styled(
                    human(*s),
                    Style::default().fg(size_color(frac * 0.6)).bold(),
                )),
                Cell::from(Span::styled(
                    bar(frac, 12),
                    Style::default().fg(size_color(frac * 0.6)),
                )),
                Cell::from(fit_left(&label, path_w)),
            ])
            .style(row_style(app, true, i, &label))
        })
        .collect();
    let total: u64 = app.large.iter().map(|l| l.1).sum();
    let table = Table::new(
        rows,
        [
            Constraint::Length(2),
            Constraint::Length(10),
            Constraint::Length(13),
            Constraint::Min(10),
        ],
    )
    .block(block(format!(
        " Top {} largest files · {} total ",
        app.large.len(),
        human(total)
    )))
    .row_highlight_style(Style::default().bg(SEL_BG).bold())
    .highlight_symbol("▶ ");
    let mut state = table_state(app, 2, area, Some(app.large_sel));
    f.render_stateful_widget(table, area, &mut state);
    app.offsets[2].set(state.offset());
}

fn draw_footer(f: &mut Frame, app: &App, area: Rect) {
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(1), Constraint::Length(1)])
        .split(area);

    let key = |k: &'static str| Span::styled(k, Style::default().fg(Color::Black).bg(Color::Gray));
    let desc = |d: &'static str| Span::styled(d, Style::default().fg(Color::Gray));
    let mut keys = vec![
        key(" j/k "),
        desc(" move  "),
        key(" l/h "),
        desc(" open/back  "),
        key(" Space "),
        desc(" mark  "),
        key(" V "),
        desc(" visual  "),
        key(" dd "),
        desc(" delete  "),
        key(" / "),
        desc(" search  "),
        key(" gt "),
        desc(" tab  "),
    ];
    if app.tab != Tab::Browse {
        keys.extend([key(" f "), desc(" find  ")]);
    }
    keys.extend([key(" g? "), desc(" help  "), key(" q "), desc(" quit")]);
    f.render_widget(Paragraph::new(Line::from(keys)), rows[0]);

    // Command / search prompt replaces the status line, like Vim's cmdline.
    match &app.mode {
        Mode::Search { backward, input } => {
            let p = if *backward { "?" } else { "/" };
            f.render_widget(Paragraph::new(format!("{p}{input}█")), rows[1]);
            return;
        }
        Mode::Command(input) => {
            f.render_widget(Paragraph::new(format!(":{input}█")), rows[1]);
            return;
        }
        _ => {}
    }

    let mut status = vec![];
    if matches!(app.mode, Mode::Visual { .. }) {
        status.push(Span::styled(
            "-- VISUAL LINE -- ",
            Style::default().fg(Color::Magenta).bold(),
        ));
    }
    if !app.marked.is_empty() {
        status.push(Span::styled(
            format!(
                " ● {} marked ({}) ",
                app.marked.len(),
                human(app.marked_total())
            ),
            Style::default().fg(Color::Black).bg(MARK).bold(),
        ));
        status.push(Span::raw(" "));
    }
    if app.freed > 0 {
        status.push(Span::styled(
            format!(" freed {} ", human(app.freed)),
            Style::default().fg(Color::Black).bg(Color::Green).bold(),
        ));
        status.push(Span::raw(" "));
    }
    if app.trashed > 0 {
        status.push(Span::styled(
            format!(" in Trash {} ", human(app.trashed)),
            Style::default()
                .fg(Color::Black)
                .bg(Color::LightBlue)
                .bold(),
        ));
        status.push(Span::raw(" "));
    }
    status.push(Span::styled(
        app.status.clone(),
        Style::default().fg(Color::Gray),
    ));

    // "showcmd": pending count / operator, plus position in the list.
    let mut showcmd = String::new();
    if let Some(c) = app.count {
        showcmd.push_str(&c.to_string());
    }
    if let Some(p) = app.pending {
        showcmd.push(p);
    }
    let len = app.cur_len();
    let pos = if len == 0 {
        "0/0".to_string()
    } else {
        format!("{}/{}", app.cur_sel() + 1, len)
    };
    let right = format!("{showcmd:>6}  {pos:>9} ");
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Min(10), Constraint::Length(right.len() as u16)])
        .split(rows[1]);
    f.render_widget(Paragraph::new(Line::from(status)), cols[0]);
    f.render_widget(
        Paragraph::new(right).style(Style::default().fg(Color::DarkGray)),
        cols[1],
    );
}

fn centered(area: Rect, w: u16, h: u16) -> Rect {
    let w = w.min(area.width.saturating_sub(2));
    let h = h.min(area.height.saturating_sub(2));
    Rect::new(
        area.x + (area.width - w) / 2,
        area.y + (area.height - h) / 2,
        w,
        h,
    )
}

const HELP_LEFT: &[(&str, &str)] = &[
    ("Motions", ""),
    ("j k  ↓ ↑", "down / up  (count: 5j)"),
    ("gg  G", "first / last  (5G, 5gg: row 5)"),
    ("Ctrl-d Ctrl-u", "half page down / up"),
    ("Ctrl-f Ctrl-b", "page down / up"),
    ("Ctrl-e Ctrl-y", "scroll view"),
    ("H  M  L", "top / middle / bottom of view"),
    ("zz zt zb", "center / top / bottom cursor"),
    ("l  Enter  →", "open folder · reveal in tree"),
    ("h  -  Backspace", "parent folder"),
    ("gt gT  {n}gt", "next / prev / n-th tab"),
    ("Tab S-Tab", "next / prev tab"),
    ("", ""),
    ("Search", ""),
    ("/pat  ?pat", "search forward / backward"),
    ("n  N", "next / previous match"),
    ("Esc  :noh", "clear highlight"),
];

const HELP_RIGHT: &[(&str, &str)] = &[
    ("Cleaning", ""),
    ("Space", "mark / unmark (count ok)"),
    ("V  v", "visual line selection"),
    ("a  u", "mark all visible / clear marks"),
    ("dd  x  Del", "delete marks, or row(s): 3dd"),
    ("  y / Enter", "  → move to Trash"),
    ("  D", "  → delete permanently"),
    ("yy  Y", "yank path(s) to clipboard"),
    ("", ""),
    ("Other", ""),
    ("e", "edit file in $EDITOR / Neovim"),
    ("o  gx", "reveal in Finder / file mgr"),
    ("f", "find junk/large item in tree"),
    ("s  :sort name", "sort by size / name"),
    ("r  :e", "rescan"),
    (":{n}", "go to row n"),
    ("q  ZZ  :q", "quit"),
];

fn help_lines(rows: &[(&str, &str)]) -> Vec<Line<'static>> {
    rows.iter()
        .map(|(k, d)| {
            if d.is_empty() && !k.is_empty() {
                Line::from(Span::styled(
                    k.to_string(),
                    Style::default().fg(ACCENT).bold(),
                ))
            } else {
                Line::from(vec![
                    Span::styled(format!(" {k:<16}"), Style::default().fg(Color::Yellow)),
                    Span::raw(d.to_string()),
                ])
            }
        })
        .collect()
}

fn draw_help(f: &mut Frame) {
    let h = HELP_LEFT.len().max(HELP_RIGHT.len()) as u16 + 2;
    let area = centered(f.area(), 104, h);
    f.render_widget(Clear, area);
    let outer = block(" Help — press any key ");
    let inner = outer.inner(area);
    f.render_widget(outer, area);
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(inner);
    f.render_widget(Paragraph::new(help_lines(HELP_LEFT)), cols[0]);
    f.render_widget(Paragraph::new(help_lines(HELP_RIGHT)), cols[1]);
}

fn draw_confirm(f: &mut Frame, app: &App, items: &[(std::path::PathBuf, u64)], total: u64) {
    let mut text = vec![
        Line::from(vec![
            Span::raw("Remove "),
            Span::styled(format!("{} item(s)", items.len()), Style::default().bold()),
            Span::raw(", "),
            Span::styled(human(total), Style::default().fg(Color::Yellow).bold()),
            Span::raw("?"),
        ]),
        Line::from(""),
    ];
    for (p, s) in items.iter().take(8) {
        text.push(Line::from(vec![
            Span::styled(
                format!("  {:>10}  ", human(*s)),
                Style::default().fg(Color::Yellow),
            ),
            Span::raw(p.display().to_string()),
        ]));
    }
    if items.len() > 8 {
        text.push(Line::from(Span::styled(
            format!("  … and {} more", items.len() - 8),
            Style::default().fg(Color::DarkGray),
        )));
    }
    text.push(Line::from(""));
    if app.dry_run {
        text.push(Line::from(Span::styled(
            "DRY-RUN: nothing will actually be deleted.",
            Style::default().fg(Color::Magenta),
        )));
    }
    text.push(Line::from(vec![
        Span::styled(
            " y ",
            Style::default().fg(Color::Black).bg(Color::Green).bold(),
        ),
        Span::raw(" Move to Trash   "),
        Span::styled(
            " D ",
            Style::default().fg(Color::White).bg(Color::Red).bold(),
        ),
        Span::raw(" Delete permanently   "),
        Span::styled(
            " n ",
            Style::default().fg(Color::Black).bg(Color::Gray).bold(),
        ),
        Span::raw(" Cancel"),
    ]));
    let area = centered(f.area(), 80, text.len() as u16 + 2);
    f.render_widget(Clear, area);
    f.render_widget(
        Paragraph::new(text).alignment(Alignment::Left).block(
            block(Span::styled(
                " Confirm delete ",
                Style::default().fg(Color::Red).bold(),
            ))
            .border_style(Style::default().fg(Color::Red)),
        ),
        area,
    );
}

fn draw_deleting(f: &mut Frame, done: usize, total: usize) {
    let area = centered(f.area(), 50, 3);
    f.render_widget(Clear, area);
    let ratio = if total == 0 {
        1.0
    } else {
        done as f64 / total as f64
    };
    f.render_widget(
        Gauge::default()
            .block(block(" Deleting… "))
            .gauge_style(Style::default().fg(Color::Red))
            .ratio(ratio)
            .label(format!("{done}/{total}")),
        area,
    );
}
