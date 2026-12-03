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

    let mut terminal = ratatui::init();
    let result = run(
        &mut terminal,
        App::new(root, cli.one_file_system, cli.dry_run),
    );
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
        if event::poll(Duration::from_millis(80))?
            && let Event::Key(key) = event::read()?
            && key.kind == KeyEventKind::Press
        {
            app.on_key(key);
        }
    }
    Ok(())
}
