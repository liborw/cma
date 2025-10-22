use std::collections::{BTreeSet, HashMap};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyModifiers};
use indexmap::IndexMap;
use ratatui::{backend::CrosstermBackend, Terminal};

use crate::exec::pacman::{list_installed, preview_remove, query_packages, run_remove};
use crate::model::{Graph, InstallReason, Package, RemoveFlags, RemoveReason, reason_for};
use crate::ui::draw_ui;

pub struct App {
    pub pkgs: IndexMap<String, Package>,
    pub names: Vec<String>,
    pub filtered_names: Vec<String>,
    pub selected: usize,
    pub filter_input: String,
    pub show_filter_input: bool,

    pub graph: Graph,

    // Remove/marking
    pub marked: BTreeSet<String>,
    pub flags: RemoveFlags,

    // Transient modal
    pub show_transient_remove: bool,
    pub show_confirm: bool,

    // Preview cache
    pub preview_removed: BTreeSet<String>,
    pub preview_reason: HashMap<String, String>, // name -> short tag
}

impl App {
    pub fn new() -> Self {
        Self {
            pkgs: IndexMap::new(),
            names: vec![],
            filtered_names: vec![],
            selected: 0,
            filter_input: String::new(),
            show_filter_input: false,
            graph: Graph::default(),
            marked: BTreeSet::new(),
            flags: RemoveFlags { recursive: true, recurse_all: false, cascade: false, unneeded: false, nosave: false },
            show_transient_remove: false,
            show_confirm: false,
            preview_removed: BTreeSet::new(),
            preview_reason: HashMap::new(),
        }
    }

    pub fn load(&mut self) -> Result<()> {
        let names = list_installed().context("listing installed packages")?;
        let pkgs = query_packages(&names).context("querying package details")?;
        self.names = names.clone();
        self.filtered_names = names;
        self.pkgs = pkgs;
        self.graph = Graph::from_packages(&self.pkgs);
        Ok(())
    }

    pub fn current_pkg(&self) -> Option<&Package> {
        self.filtered_names.get(self.selected).and_then(|n| self.pkgs.get(n))
    }

    pub fn rebuild_preview(&mut self) {
        // Compute preview via pacman
        if self.marked.is_empty() {
            self.preview_removed.clear();
            self.preview_reason.clear();
            return;
        }
        match preview_remove(&self.flags, &self.marked) {
            Ok(list) => {
                let set: BTreeSet<String> = list.into_iter().collect();
                self.preview_reason.clear();
                // Classify reasons
                for name in &set {
                    let r = reason_for(name, &self.flags, &self.marked, &set, &self.graph, &self.pkgs);
                    let tag = match r {
                        RemoveReason::Target => "target",
                        RemoveReason::AutoDep { .. } => "auto-dep",
                        RemoveReason::ExplicitDep => "explicit-dep",
                        RemoveReason::Cascade { .. } => "cascade",
                        RemoveReason::Unneeded => "unneeded",
                        RemoveReason::Blocked { .. } => "blocked",
                    };
                    self.preview_reason.insert(name.clone(), tag.to_string());
                }
                // Also mark blocked items (targets not in preview)
                for t in &self.marked {
                    if !set.contains(t) {
                        // Check if blocked or excluded by -u
                        let deps = self.graph.rev.get(t).cloned().unwrap_or_default();
                        let kept_dependents: Vec<_> = deps.into_iter().filter(|d| !set.contains(d)).collect();
                        if !kept_dependents.is_empty() {
                            self.preview_reason.insert(t.clone(), "blocked".into());
                        } else if self.flags.unneeded {
                            self.preview_reason.insert(t.clone(), "kept (needed)".into());
                        }
                    }
                }
                self.preview_removed = set;
            }
            Err(err) => {
                self.preview_removed.clear();
                self.preview_reason.clear();
                eprintln!("Preview error: {err:?}");
            }
        }
    }
}

// Event loop and TUI bootstrap
pub fn run() -> Result<()> {
    // Setup terminal
    crossterm::terminal::enable_raw_mode()?;
    let mut stdout = std::io::stdout();
    crossterm::execute!(stdout, crossterm::terminal::EnterAlternateScreen, crossterm::event::EnableMouseCapture)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let res = {
        let mut app = App::new();
        if let Err(e) = app.load() {
            // Clean terminal before printing error
            crossterm::terminal::disable_raw_mode().ok();
            crossterm::execute!(std::io::stdout(), crossterm::terminal::LeaveAlternateScreen, crossterm::event::DisableMouseCapture).ok();
            eprintln!("Failed to load packages: {e:?}");
            std::process::exit(1);
        }

        let tick_rate = Duration::from_millis(200);
        let mut last_tick = Instant::now();

        loop {
            terminal.draw(|f| crate::ui::draw_ui(f, &mut app))?;

            let timeout = tick_rate.checked_sub(last_tick.elapsed()).unwrap_or(Duration::from_secs(0));
            if crossterm::event::poll(timeout)? {
                match event::read()? {
                    Event::Key(key) => {
                        if handle_key(&mut app, key)? { break; }
                    }
                    Event::Resize(_, _) => {}
                    _ => {}
                }
            }
            if last_tick.elapsed() >= tick_rate {
                last_tick = Instant::now();
            }
        }
        Ok::<(), anyhow::Error>(())
    };

    crossterm::terminal::disable_raw_mode()?;
    crossterm::execute!(std::io::stdout(), crossterm::terminal::LeaveAlternateScreen, crossterm::event::DisableMouseCapture)?;

    res
}

fn handle_key(app: &mut App, key: KeyEvent) -> Result<bool> {
    if key.code == KeyCode::Char('q') && !app.show_filter_input && !app.show_transient_remove && !app.show_confirm {
        return Ok(true);
    }

    if app.show_confirm {
        match key.code {
            KeyCode::Esc => {
                app.show_confirm = false;
            }
            KeyCode::Enter => {
                // Suspend TUI and run command
                crossterm::terminal::disable_raw_mode()?;
                crossterm::execute!(std::io::stdout(), crossterm::terminal::LeaveAlternateScreen, crossterm::event::DisableMouseCapture)?;
                let code = run_remove(&app.flags, &app.marked)?;
                // Restore TUI
                crossterm::execute!(std::io::stdout(), crossterm::terminal::EnterAlternateScreen, crossterm::event::EnableMouseCapture)?;
                crossterm::terminal::enable_raw_mode()?;
                // Reload data after removal
                app.load().ok();
                app.rebuild_preview();
                app.show_confirm = false;
            }
            _ => {}
        }
        return Ok(false);
    }

    if app.show_filter_input {
        match key.code {
            KeyCode::Esc => {
                app.show_filter_input = false;
                app.filter_input.clear();
            }
            KeyCode::Enter => {
                apply_filter(app);
                app.show_filter_input = false;
            }
            KeyCode::Backspace => { app.filter_input.pop(); }
            KeyCode::Char(ch) => {
                app.filter_input.push(ch);
            }
            _ => {}
        }
        return Ok(false);
    }

    if app.show_transient_remove {
        match key.code {
            KeyCode::Char('s') => { app.flags.recursive = !app.flags.recursive; if !app.flags.recursive { app.flags.recurse_all = false; } app.rebuild_preview(); }
            KeyCode::Char('S') => { app.flags.recursive = true; app.flags.recurse_all = !app.flags.recurse_all; app.rebuild_preview(); }
            KeyCode::Char('c') => { app.flags.cascade = !app.flags.cascade; app.rebuild_preview(); }
            KeyCode::Char('u') => { app.flags.unneeded = !app.flags.unneeded; app.rebuild_preview(); }
            KeyCode::Char('n') => { app.flags.nosave = !app.flags.nosave; /* no preview impact */ }
            KeyCode::Enter => {
                app.show_confirm = true;
            }
            KeyCode::Esc => {
                app.show_transient_remove = false;
            }
            _ => {}
        }
        return Ok(false);
    }

    match key.code {
        KeyCode::Up => if app.selected > 0 { app.selected -= 1; },
        KeyCode::Down => if app.selected + 1 < app.filtered_names.len() { app.selected += 1; },
        KeyCode::PageUp => {
            if app.selected >= 10 { app.selected -= 10; } else { app.selected = 0; }
        }
        KeyCode::PageDown => {
            app.selected = (app.selected + 10).min(app.filtered_names.len().saturating_sub(1));
        }
        KeyCode::Char('g') => { app.selected = 0; }
        KeyCode::Char('G') => { if !app.filtered_names.is_empty() { app.selected = app.filtered_names.len() - 1; } }
        KeyCode::Char('/') => { app.show_filter_input = true; }
        KeyCode::Char('d') => {
            app.show_transient_remove = true;
            app.rebuild_preview();
        }
        KeyCode::Char(' ') => {
            if let Some(name) = app.filtered_names.get(app.selected).cloned() {
                if app.marked.contains(&name) { app.marked.remove(&name); } else { app.marked.insert(name); }
                app.rebuild_preview();
            }
        }
        _ => {}
    }
    Ok(false)
}

fn apply_filter(app: &mut App) {
    let q = app.filter_input.to_lowercase();
    if q.trim().is_empty() {
        app.filtered_names = app.names.clone();
        app.selected = 0;
        return;
    }
    app.filtered_names = app.names
        .iter()
        .filter(|n| {
            if n.to_lowercase().contains(&q) { return true; }
            if let Some(p) = app.pkgs.get(*n) {
                return p.description.to_lowercase().contains(&q);
            }
            false
        })
        .cloned()
        .collect();
    if app.selected >= app.filtered_names.len() { app.selected = app.filtered_names.len().saturating_sub(1); }
}
