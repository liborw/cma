//! All drawing code for the TUI.
//! Uses subtle selection highlight and keeps the footer compact.

use ratatui::{prelude::*, widgets::*};

use crate::app::App;

/// Top-level draw entry.
pub fn draw_ui(f: &mut Frame, app: &mut App) {
    let area = f.area(); // use Frame::area() as requested

    let [top, footer] = Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).areas(area);
    let [left, right] = Layout::horizontal([Constraint::Percentage(45), Constraint::Percentage(55)]).areas(top);

    draw_left(f, left, app);
    draw_right(f, right, app);
    draw_footer(f, footer, app);

    if app.show_help {
        draw_help(f);
    }
    if app.show_confirm {
        draw_confirm(f, app);
    }
}

/// Left pane: package list with header controls.
fn draw_left(f: &mut Frame, area: Rect, app: &mut App) {
    // Title bar inside the panel
    let title = Line::from(vec![
        Span::raw(format!("installed: {}  [", app.names.len())),
        Span::styled("s", if app.show_only_marked { Style::default().fg(Color::Yellow) } else { Style::default().fg(Color::Gray) }),
        Span::raw("]elected: "),
        Span::raw(format!("{}  [", app.marked.len())),
        Span::styled("f", if app.focus_filter { Style::default().fg(Color::Yellow) } else { Style::default().fg(Color::Gray) }),
        Span::raw("]ilter: "),
        Span::raw(&app.filter_input),
    ]);

    let block = Block::default().borders(Borders::ALL).title(title);
    let inner = block.inner(area);
    f.render_widget(block, area);

    // List items
    let items: Vec<ListItem> = app
        .filtered_names
        .iter()
        .map(|name| {
            let mut line = name.clone();
            if app.marked.contains(name) {
                line.push_str("  [*]");
            }
            ListItem::new(line)
        })
        .collect();

    let list = List::new(items)
        .highlight_style(Style::default().bg(Color::DarkGray).fg(Color::Yellow))
        .highlight_symbol("▸ ");

    // Keep selection visible using stateful list
    app.list_state
        .select(Some(app.selected.min(app.filtered_names.len().saturating_sub(1))));
    f.render_stateful_widget(list, inner, &mut app.list_state);
}

/// Right pane: details for the highlighted package.
fn draw_right(f: &mut Frame, area: Rect, app: &mut App) {
    let block = Block::default().borders(Borders::ALL).title("Package info");
    let inner = block.inner(area);
    f.render_widget(block, area);

    if let Some(pkg) = app.current_pkg() {
        let lines = vec![
            Line::from(format!("{}  {}", pkg.name, pkg.version)).style(Style::default().fg(Color::Yellow)),
            Line::from(pkg.description.clone()),
            Line::from(""),
            Line::from(format!("Install reason: {:?}", pkg.install_reason)),
            Line::from(format!("Depends on: {}", if pkg.depends.is_empty() { "(none)".into() } else { pkg.depends.join(", ") })),
            Line::from(format!("Required by: {}", if pkg.required_by.is_empty() { "(none)".into() } else { pkg.required_by.join(", ") })),
        ];
        let para = Paragraph::new(Text::from(lines)).wrap(Wrap { trim: true });
        f.render_widget(para, inner);
    } else {
        f.render_widget(Paragraph::new("No package selected"), inner);
    }
}

/// Footer: compact help so it fits small terminals.
fn draw_footer(f: &mut Frame, area: Rect, _app: &App) {
    let help = "↑/↓ PgUp/PgDn g/G • s show-selected • f filter • Space mark • Enter run • ? help • q quit";
    let block = Block::default().borders(Borders::ALL);
    let p = Paragraph::new(help).block(block);
    f.render_widget(p, area);
}

/// Help modal centered on screen.
fn draw_help(f: &mut Frame) {
    let area = f.area();
    let popup = centered_rect(70, 80, area);
    f.render_widget(Clear, popup);
    let block = Block::default().borders(Borders::ALL).title("Help");
    let inner = block.inner(popup);
    f.render_widget(block, popup);

    let content = vec![
        "Keys:",
        "  ↑/↓/PgUp/PgDn/g/G : navigate",
        "  s                 : toggle show only marked",
        "  f                 : focus filter (live typing)",
        "  Space             : mark/unmark",
        "  Enter             : confirm uninstall",
        "  ?                 : toggle help",
        "  q                 : quit",
        "",
        "Notes:",
        "  - Startup logs are printed to stdout before the TUI opens.",
        "  - Actual removal suspends the TUI and runs pacman interactively.",
    ].join("\n");

    f.render_widget(Paragraph::new(content).wrap(Wrap { trim: true }), inner);
}

/// Confirm modal.
fn draw_confirm(f: &mut Frame, app: &mut App) {
    let area = f.area();
    let popup = centered_rect(60, 30, area);
    f.render_widget(Clear, popup);
    let block = Block::default().borders(Borders::ALL).title("Confirm removal");
    let inner = block.inner(popup);
    f.render_widget(block, popup);

    let cmd = format!(
        "pacman -R {} {}",
        app.flags.as_run_args().join(" "),
        app.marked.iter().cloned().collect::<Vec<_>>().join(" ")
    );
    let lines = vec![
        Line::from("Run this command? TUI will suspend for sudo/pacman."),
        Line::from(""),
        Line::from(cmd),
        Line::from(""),
        Line::from("[Enter] Yes   [Esc] Cancel"),
    ];
    f.render_widget(Paragraph::new(Text::from(lines)).wrap(Wrap { trim: true }), inner);
}

/// Utility: center a rect by percentage.
fn centered_rect(pct_x: u16, pct_y: u16, r: Rect) -> Rect {
    let [vtop, vmid, _vbot] =
        Layout::vertical([Constraint::Percentage((100 - pct_y) / 2), Constraint::Percentage(pct_y), Constraint::Percentage((100 - pct_y) / 2)])
            .areas(r);
    let [_l, mid, _r] =
        Layout::horizontal([Constraint::Percentage((100 - pct_x) / 2), Constraint::Percentage(pct_x), Constraint::Percentage((100 - pct_x) / 2)])
            .areas(vmid);
    mid
}
