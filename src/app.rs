//! App state, startup loading with stdout logs, and the event loop.

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use anyhow::Result;
use crossterm::event::{self, Event, KeyCode, KeyEvent};
use indexmap::IndexMap;
use ratatui::{backend::CrosstermBackend, Terminal, widgets::ListState};

use crate::exec::source::Source;
use crate::exec::source_pacman::PacmanSource;
use crate::exec::pacman;
use crate::model::{InstallReason, Package, RemoveFlags};

/// Application state shared with the UI.
pub struct App {
    // Backend
    pub source: Box<dyn Source>,

    // Data
    pub pkgs: IndexMap<String, Package>,
    pub names: Vec<String>,
    pub filtered_names: Vec<String>,

    // UI state
    pub selected: usize,
    pub list_state: ListState,
    pub filter_input: String,
    pub focus_filter: bool,
    pub show_only_marked: bool,
    pub show_help: bool,
    pub show_confirm: bool,

    // Removal staging
    pub marked: BTreeSet<String>,
    pub flags: RemoveFlags,
}

impl App {
    /// Construct a new `App` with defaults.
    pub fn new() -> Self {
        Self {
            source: Box::new(PacmanSource),
            pkgs: IndexMap::new(),
            names: vec![],
            filtered_names: vec![],
            selected: 0,
            list_state: ListState::default(),
            filter_input: String::new(),
            focus_filter: false,
            show_only_marked: false,
            show_help: false,
            show_confirm: false,
            marked: BTreeSet::new(),
            flags: RemoveFlags { recursive: true, recurse_all: false, cascade: false, unneeded: false, nosave: false },
        }
    }

    /// Load packages with progress logs printed to stdout.
    pub fn load(&mut self) -> Result<()> {
        println!("Listing installed packages…");
        self.names = self.source.list_installed()?;
        println!("Found {} packages. Querying details…", self.names.len());
        self.pkgs = self.source.query_packages(&self.names)?;
        self.filtered_names = self.names.clone();
        println!("Details loaded.");
        Ok(())
    }

    /// Get the currently highlighted package.
    pub fn current_pkg(&self) -> Option<&Package> {
        self.filtered_names.get(self.selected).and_then(|n| self.pkgs.get(n))
    }
}

/// Launch the TUI and event loop.
pub fn run() -> Result<()> {
    // stdout progress logs before TUI
    let mut app = App::new();
    app.load()?;

    // Enter TUI mode
    crossterm::terminal::enable_raw_mode()?;
    let mut stdout = std::io::stdout();
    crossterm::execute!(stdout, crossterm::terminal::EnterAlternateScreen, crossterm::event::EnableMouseCapture)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let res = {
        let tick_rate = Duration::from_millis(200);
        let mut last_tick = Instant::now();

        loop {
            terminal.draw(|f| crate::ui::draw_ui(f, &mut app))?;

            let timeout = tick_rate.checked_sub(last_tick.elapsed()).unwrap_or(Duration::from_secs(0));
            if crossterm::event::poll(timeout)? {
                if let Event::Key(key) = event::read()? {
                    if handle_key(&mut app, key)? {
                        break;
                    }
                }
            }
            if last_tick.elapsed() >= tick_rate {
                last_tick = Instant::now();
            }
        }
        Ok::<(), anyhow::Error>(())
    };

    // Leave TUI
    crossterm::terminal::disable_raw_mode()?;
    crossterm::execute!(std::io::stdout(), crossterm::terminal::LeaveAlternateScreen, crossterm::event::DisableMouseCapture)?;

    res
}

/// Handle key events in normal and modal states.
fn handle_key(app: &mut App, key: KeyEvent) -> Result<bool> {
    // Global: close help/confirm first
    if app.show_help {
        match key.code {
            KeyCode::Char('?') | KeyCode::Esc => { app.show_help = false; }
            _ => {}
        }
        return Ok(false);
    }
    if app.show_confirm {
        match key.code {
            KeyCode::Enter => {
                // Suspend TUI to run pacman
                crossterm::terminal::disable_raw_mode()?;
                crossterm::execute!(std::io::stdout(), crossterm::terminal::LeaveAlternateScreen, crossterm::event::DisableMouseCapture)?;
                let _ = pacman::run_remove(&app.flags, &app.marked);
                // Restore TUI
                crossterm::execute!(std::io::stdout(), crossterm::terminal::EnterAlternateScreen, crossterm::event::EnableMouseCapture)?;
                crossterm::terminal::enable_raw_mode()?;
                app.load().ok(); // reload data after changes
                app.show_confirm = false;
            }
            KeyCode::Esc => { app.show_confirm = false; }
            _ => {}
        }
        return Ok(false);
    }

    // Filter typing mode
    if app.focus_filter {
        match key.code {
            KeyCode::Enter | KeyCode::Esc => { app.focus_filter = false; }
            KeyCode::Backspace => { app.filter_input.pop(); apply_filter(app); }
            KeyCode::Char(ch) => { app.filter_input.push(ch); apply_filter(app); }
            _ => {}
        }
        return Ok(false);
    }

    // Normal mode
    match key.code {
        KeyCode::Char('q') => return Ok(true),
        KeyCode::Char('?') => { app.show_help = true; }
        KeyCode::Char('s') => { app.show_only_marked = !app.show_only_marked; apply_filter(app); }
        KeyCode::Char('f') => { app.focus_filter = true; }
        KeyCode::Char(' ') => {
            if let Some(name) = app.filtered_names.get(app.selected).cloned() {
                if app.marked.contains(&name) { app.marked.remove(&name); } else { app.marked.insert(name); }
                if app.show_only_marked { apply_filter(app); }
            }
        }
        KeyCode::Enter => { app.show_confirm = true; }
        KeyCode::Up => if app.selected > 0 { app.selected -= 1; },
        KeyCode::Down => if app.selected + 1 < app.filtered_names.len() { app.selected += 1; },
        KeyCode::PageUp => { if app.selected >= 10 { app.selected -= 10; } else { app.selected = 0; } }
        KeyCode::PageDown => { app.selected = (app.selected + 10).min(app.filtered_names.len().saturating_sub(1)); }
        KeyCode::Char('g') => { app.selected = 0; }
        KeyCode::Char('G') => { if !app.filtered_names.is_empty() { app.selected = app.filtered_names.len() - 1; } }
        _ => {}
    }
    Ok(false)
}

/// Apply filter text and "show only marked".
fn apply_filter(app: &mut App) {
    let q = app.filter_input.to_lowercase();
    let mut out = Vec::new();
    for n in &app.names {
        if app.show_only_marked && !app.marked.contains(n) {
            continue;
        }
        if q.is_empty() {
            out.push(n.clone());
        } else if n.to_lowercase().contains(&q) {
            out.push(n.clone());
        } else if let Some(p) = app.pkgs.get(n) {
            if p.description.to_lowercase().contains(&q) {
                out.push(n.clone());
            }
        }
    }
    app.filtered_names = out;
    if app.selected >= app.filtered_names.len() {
        app.selected = app.filtered_names.len().saturating_sub(1);
    }
}
