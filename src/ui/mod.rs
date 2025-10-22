use ratatui::{prelude::*, widgets::*};
use crate::app::App;

pub fn draw_ui(f: &mut Frame, app: &mut App) {
    let size = f.size();
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(1), Constraint::Length(1)].as_ref())
        .split(size);

    let top = chunks[0];
    let footer = chunks[1];

    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(45), Constraint::Percentage(55)].as_ref())
        .split(top);

    draw_left(f, cols[0], app);
    draw_right(f, cols[1], app);
    draw_footer(f, footer);

    if app.show_confirm {
        draw_confirm(f, app);
    }
}

fn draw_left(f: &mut Frame, area: Rect, app: &mut App) {
    // Header/title with filter
    let installed = app.names.len();
    let sel_count = app.marked.len();
    let mut title = vec![
        Span::raw(format!("installed: {}  [", installed)),
        if app.show_only_marked {
            Span::styled("s", Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD))
        } else {
            Span::styled("s", Style::default().fg(Color::Gray))
        },
        Span::raw("]elected: "),
        Span::raw(format!("{}  [", sel_count)),
        if app.focus_filter {
            Span::styled("f", Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD))
        } else {
            Span::styled("f", Style::default().fg(Color::Gray))
        },
        Span::raw("]ilter: "),
        Span::raw(&app.filter_input),
    ];
    let block = Block::default().borders(Borders::ALL).title(Line::from(title));
    let inner = block.inner(area);
    f.render_widget(block, area);

    // List items
    let items: Vec<ListItem> = app.filtered_names.iter().map(|name| {
        let mut line = format!("{}", name);
        if app.marked.contains(name) { line.push_str("  [*]"); }
        if let Some(reason) = app.preview_reason.get(name) {
            line.push_str(&format!("  <{}>", reason));
        }
        ListItem::new(line)
    }).collect();

    let list = List::new(items)
        .highlight_style(Style::default().bg(Color::Blue).fg(Color::White))
        .highlight_symbol("▸ ");

    app.list_state.select(Some(app.selected.min(app.filtered_names.len().saturating_sub(1))));
    f.render_stateful_widget(list, inner, &mut app.list_state);
}

fn draw_right(f: &mut Frame, area: Rect, app: &mut App) {
    let block = Block::default().borders(Borders::ALL).title("Package info");
    let inner = block.inner(area);
    f.render_widget(block, area);

    if let Some(pkg) = app.current_pkg() {
        let mut text = vec![
            Line::from(format!("{}  {}", pkg.name, pkg.version)).style(Style::default().fg(Color::Yellow)),
            Line::from(pkg.description.clone()),
            Line::from(""),
            Line::from(format!("Install reason: {:?}", pkg.install_reason)),
            Line::from(format!("Installed size: {} bytes", pkg.installed_size_bytes)),
        ];

        if let Some(tag) = app.preview_reason.get(&pkg.name) {
            text.push(Line::from(""));
            text.push(Line::from(format!("Removal reason: {}", tag)));
            if tag == "blocked" {
                let kept: Vec<_> = pkg.required_by.iter().filter(|d| !app.preview_removed.contains(*d)).take(8).cloned().collect();
                if !kept.is_empty() {
                    text.push(Line::from(format!("Blocked by: {}", kept.join(", "))));
                }
            }
        }

        text.push(Line::from(""));
        text.push(Line::from("Depends on:"));
        if pkg.depends.is_empty() {
            text.push(Line::from("  (none)"));
        } else {
            let mut deps = pkg.depends.clone();
            deps.sort();
            for d in deps {
                let mut suffix = String::new();
                if app.preview_removed.contains(&d) { suffix.push_str("  [will remove]"); }
                text.push(Line::from(format!("  {d}{suffix}")));
            }
        }

        text.push(Line::from(""));
        text.push(Line::from("Required by:"));
        if pkg.required_by.is_empty() {
            text.push(Line::from("  (none)"));
        } else {
            let mut r = pkg.required_by.clone();
            r.sort();
            for d in r {
                let mut suffix = String::new();
                if app.preview_removed.contains(&d) { suffix.push_str("  [removed]"); }
                else { suffix.push_str("  [kept]"); }
                text.push(Line::from(format!("  {d}{suffix}")));
            }
        }

        let paragraph = Paragraph::new(Text::from(text)).wrap(Wrap { trim: true });
        f.render_widget(paragraph, inner);
    } else {
        f.render_widget(Paragraph::new("No package selected"), inner);
    }
}

fn draw_footer(f: &mut Frame, area: Rect) {
    let help = "↑/↓ PgUp/PgDn g/G • s show-selected • f filter • Space mark • Enter run • q quit";
    let block = Block::default().borders(Borders::ALL);
    let p = Paragraph::new(help).block(block);
    f.render_widget(p, area);
}

pub fn draw_confirm(f: &mut Frame, app: &mut App) {
    let area = centered_rect(60, 25, f.size());
    f.render_widget(Clear, area);
    let block = Block::default().borders(Borders::ALL).title("Confirm removal");
    let inner = block.inner(area);
    f.render_widget(block, area);

    let cmd = format!("pacman -R {} {}", app.flags.as_run_args().join(" "), app.marked.iter().cloned().collect::<Vec<_>>().join(" ") );
    let lines = vec![
        Line::from("Run the following command?"),
        Line::from(""),
        Line::from(cmd),
        Line::from(""),
        Line::from("[Enter] Yes    [Esc] Cancel"),
    ];
    let p = Paragraph::new(Text::from(lines)).wrap(Wrap { trim: true });
    f.render_widget(p, inner);
}

fn centered_rect(pct_x: u16, pct_y: u16, r: Rect) -> Rect {
    let popup_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints(
            [
                Constraint::Percentage((100 - pct_y) / 2),
                Constraint::Percentage(pct_y),
                Constraint::Percentage((100 - pct_y) / 2),
            ]
            .as_ref(),
        )
        .split(r);

    Layout::default()
        .direction(Direction::Horizontal)
        .constraints(
            [
                Constraint::Percentage((100 - pct_x) / 2),
                Constraint::Percentage(pct_x),
                Constraint::Percentage((100 - pct_x) / 2),
            ]
            .as_ref(),
        )
        .split(popup_layout[1])[1]
}
