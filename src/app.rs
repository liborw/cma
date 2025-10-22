use std::collections::{BTreeSet, HashMap};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use crossterm::event::{self, Event, KeyCode, KeyEvent};
use indexmap::IndexMap;
use ratatui::{backend::CrosstermBackend, Terminal, widgets::ListState};

use crate::exec::source::Source;
use crate::exec::source_pacman::PacmanSource;
use crate::model::{Package, RemoveFlags, RemoveReason};

use crate::ui::draw_ui;

pub struct App {
    pub source_name: String,
    pub source: Box<dyn Source>,

    pub pkgs: IndexMap<String, Package>,
    pub names: Vec<String>,
    pub filtered_names: Vec<String>,

    pub selected: usize,
    pub list_state: ListState,
    pub filter_input: String,
    pub focus_filter: bool,
    pub show_only_marked: bool,

    pub marked: BTreeSet<String>,
    pub flags: RemoveFlags,

    pub show_confirm: bool,

    pub preview_removed: BTreeSet<String>,
    pub preview_reason: HashMap<String, String>,
}

impl App {
    pub fn new() -> Self {
        Self {
            source_name: "pacman".into(),
            source: Box::new(PacmanSource),
            pkgs: IndexMap::new(),
            names: vec![],
            filtered_names: vec![],
            selected: 0,
            list_state: ListState::default(),
            filter_input: String::new(),
            focus_filter: false,
            show_only_marked: false,
            marked: BTreeSet::new(),
            flags: RemoveFlags { recursive: true, recurse_all: false, cascade: false, unneeded: false, nosave: false },
            show_confirm: false,
            preview_removed: BTreeSet::new(),
            preview_reason: HashMap::new(),
        }
    }

    pub fn load(&mut self) -> Result<()> {
        let names = self.source.list_installed().context("listing installed packages")?;
        self.names = names.clone();
        self.filtered_names = names;
        self.pkgs = self.source.query_packages(&self.names).context("querying package details")?;
        Ok(())
    }

    pub fn current_pkg(&self) -> Option<&Package> {
        self.filtered_names.get(self.selected).and_then(|n| self.pkgs.get(n))
    }

    pub fn rebuild_preview(&mut self) {
        if self.marked.is_empty() {
            self.preview_removed.clear();
            self.preview_reason.clear();
            return;
        }
        match self.source.preview_remove(&self.flags, &self.marked) {
            Ok(list) => {
                let set: BTreeSet<String> = list.into_iter().collect();
                self.preview_reason.clear();
                for name in &set {
                    let r = reason_for_local(name, &self.flags, &self.marked, &set, &self.pkgs);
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
                for t in &self.marked {
                    if !set.contains(t) {
                        if let Some(pkg) = self.pkgs.get(t) {
                            let kept_blockers: Vec<_> = pkg.required_by.iter().filter(|d| !set.contains(*d)).collect();
                            if !kept_blockers.is_empty() {
                                self.preview_reason.insert(t.clone(), "blocked".into());
                            }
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

fn reason_for_local(
    pkg: &str,
    flags: &RemoveFlags,
    targets: &BTreeSet<String>,
    removed_set: &BTreeSet<String>,
    pkgs: &IndexMap<String, Package>,
) -> RemoveReason {
    use crate::model::{InstallReason, RemoveReason as R};

    if targets.contains(pkg) {
        if flags.unneeded {
            if let Some(p) = pkgs.get(pkg) {
                let blockers: Vec<_> = p.required_by.iter().filter(|d| !removed_set.contains(*d)).collect();
                if blockers.is_empty() { return R::Unneeded; }
            }
        }
        return R::Target;
    }

    if flags.cascade {
        if let Some(p) = pkgs.get(pkg) {
            let because_of: Vec<String> = p.required_by.iter().filter(|d| removed_set.contains(*d)).cloned().collect();
            if !because_of.is_empty() { return R::Cascade { because_of }; }
        }
    }

    if flags.recursive {
        if let Some(p) = pkgs.get(pkg) {
            let kept_dependents: Vec<_> = p.required_by.iter().filter(|d| !removed_set.contains(*d)).collect();
            if kept_dependents.is_empty() {
                let explicit = p.install_reason == InstallReason::Explicit;
                if explicit && !flags.recurse_all { return R::ExplicitDep; }
                let parents: Vec<String> = p.required_by.iter().filter(|d| removed_set.contains(*d)).cloned().collect();
                return R::AutoDep { parents };
            }
        }
    }

    R::Target
}

// Event loop
pub fn run() -> Result<()> {
    crossterm::terminal::enable_raw_mode()?;
    let mut stdout = std::io::stdout();
    crossterm::execute!(stdout, crossterm::terminal::EnterAlternateScreen, crossterm::event::EnableMouseCapture)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let res = {
        let mut app = App::new();
        if let Err(e) = app.load() {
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
    if key.code == KeyCode::Char('q') && !app.show_confirm { return Ok(true); }

    if app.show_confirm {
        match key.code {
            KeyCode::Esc => app.show_confirm = false,
            KeyCode::Enter => {
                // Suspend TUI and run
                crossterm::terminal::disable_raw_mode()?;
                crossterm::execute!(std::io::stdout(), crossterm::terminal::LeaveAlternateScreen, crossterm::event::DisableMouseCapture)?;
                let _code = app.source.run_remove(&app.flags, &app.marked)?;
                // Restore
                crossterm::execute!(std::io::stdout(), crossterm::terminal::EnterAlternateScreen, crossterm::event::EnableMouseCapture)?;
                crossterm::terminal::enable_raw_mode()?;
                app.load().ok();
                app.rebuild_preview();
                app.show_confirm = false;
            }
            _ => {}
        }
        return Ok(false);
    }

    if app.focus_filter {
        match key.code {
            KeyCode::Esc | KeyCode::Enter => { app.focus_filter = false; }
            KeyCode::Backspace => { app.filter_input.pop(); apply_filter(app); }
            KeyCode::Char(ch) => { app.filter_input.push(ch); apply_filter(app); }
            _ => {}
        }
        return Ok(false);
    }

    match key.code {
        KeyCode::Char('s') => { app.show_only_marked = !app.show_only_marked; apply_filter(app); }
        KeyCode::Char('f') => { app.focus_filter = true; }
        KeyCode::Char(' ') => {
            if let Some(name) = app.filtered_names.get(app.selected).cloned() {
                if app.marked.contains(&name) { app.marked.remove(&name); } else { app.marked.insert(name); }
                app.rebuild_preview();
                if app.show_only_marked { apply_filter(app); }
            }
        }
        KeyCode::Enter => { app.rebuild_preview(); app.show_confirm = true; }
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

fn apply_filter(app: &mut App) {
    let q = app.filter_input.to_lowercase();
    let mut out: Vec<String> = Vec::new();
    for n in &app.names {
        if app.show_only_marked && !app.marked.contains(n) { continue; }
        if q.is_empty() {
            out.push(n.clone());
        } else if n.to_lowercase().contains(&q) {
            out.push(n.clone());
        } else if let Some(p) = app.pkgs.get(n) {
            if p.description.to_lowercase().contains(&q) { out.push(n.clone()); }
        }
    }
    app.filtered_names = out;
    if app.selected >= app.filtered_names.len() { app.selected = app.filtered_names.len().saturating_sub(1); }
}
