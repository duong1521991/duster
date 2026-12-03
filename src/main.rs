mod app;
mod junk;
mod scanner;
mod ui;

use app::App;
use clap::Parser;
use crossterm::event::{self, Event, KeyEventKind};
use std::path::PathBuf;
use std::time::Duration;

/// duster — a terminal disk cleaner. Find what eats your disk and clean it up.
#[derive(Parser, Debug)]
#[command(version, about)]
struct Cli {
    /// Folder to scan (default: your home folder)
    path: Option<PathBuf>,

    /// Stay on one filesystem (don't descend into other mounts)
    #[arg(short = 'x', long)]
    one_file_system: bool,

    /// Never delete anything, only show what would be removed
    #[arg(short = 'n', long)]
    dry_run: bool,

    /// Editor integration: when a file is opened with `e` (or Enter), write its
    /// path to FILE and exit instead of launching $EDITOR. Used by the Neovim plugin.
    #[arg(long, value_name = "FILE")]
    choose_file: Option<PathBuf>,
}

fn main() -> std::process::ExitCode {
    let cli = Cli::parse();
    let root = cli
        .path
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("."));
    let root = match std::fs::canonicalize(&root) {
        Ok(r) if r.is_dir() => r,
        Ok(r) => {
            eprintln!("duster: {} is not a folder", r.display());
            return std::process::ExitCode::from(2);
        }
        Err(e) => {
            eprintln!("duster: cannot open {}: {e}", root.display());
            return std::process::ExitCode::from(2);
        }
    };

    let mut app = App::new(root, cli.one_file_system, cli.dry_run);
    app.choose_file = cli.choose_file;

    let mut terminal = ratatui::init();
    let result = run(&mut terminal, app);
    ratatui::restore();
    match result {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("duster: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}

fn run(terminal: &mut ratatui::DefaultTerminal, mut app: App) -> std::io::Result<()> {
    while !app.should_quit {
        app.tick();
        terminal.draw(|f| ui::draw(f, &app))?;

        if let Some(text) = app.clipboard.take() {
            copy_osc52(&text)?;
        }
        if let Some(path) = app.pending_edit.take() {
            open_in_editor(terminal, &mut app, &path)?;
            continue;
        }

        if event::poll(Duration::from_millis(80))?
            && let Event::Key(key) = event::read()?
            && key.kind == KeyEventKind::Press
        {
            app.on_key(key);
        }
    }
    Ok(())
}

/// Suspend the TUI, run `$VISUAL` / `$EDITOR` (default `vi`) on `path`, then resume.
fn open_in_editor(
    terminal: &mut ratatui::DefaultTerminal,
    app: &mut App,
    path: &std::path::Path,
) -> std::io::Result<()> {
    let editor = std::env::var("VISUAL")
        .or_else(|_| std::env::var("EDITOR"))
        .unwrap_or_else(|_| "vi".into());
    ratatui::restore();
    // `$EDITOR` may contain arguments, e.g. "code --wait".
    let mut parts = editor.split_whitespace();
    let status = std::process::Command::new(parts.next().unwrap_or("vi"))
        .args(parts)
        .arg(path)
        .status();
    *terminal = ratatui::init();
    terminal.clear()?;
    app.status = match status {
        Ok(s) if s.success() => format!("Edited {}", path.display()),
        Ok(s) => format!("{editor} exited with {s}"),
        Err(e) => format!("Cannot run {editor}: {e}"),
    };
    Ok(())
}

/// Copy to the system clipboard with the OSC 52 escape sequence. Works in most
/// modern terminals, over SSH, inside tmux (with `set -g set-clipboard on`) and
/// inside Neovim's terminal.
fn copy_osc52(text: &str) -> std::io::Result<()> {
    use std::io::Write;
    let mut out = std::io::stdout();
    write!(out, "\x1b]52;c;{}\x07", base64(text.as_bytes()))?;
    out.flush()
}

fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (b[0] as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32;
        for i in 0..4 {
            if i <= chunk.len() {
                s.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                s.push('=');
            }
        }
    }
    s
}

#[cfg(test)]
mod tests {
    #[test]
    fn base64_matches_rfc4648() {
        for (i, o) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(super::base64(i.as_bytes()), o);
        }
    }
}
