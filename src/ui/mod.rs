use ratatui::{prelude::*, widgets::*};
use crate::app::App;


pub fn draw_ui(f: &mut Frame, app: &mut App) {
    let size = f.area();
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

    draw_footer(f, footer, app);

    // Modals last
    if app.show_filter_input {
        draw_filter_modal(f, app);
    }
    if app.show_transient_remove {
        draw_transient_remove(f, app);
    }
    if app.show_confirm {
        draw_confirm(f, app);
    }
}

fn draw_left(f: &mut Frame, area: Rect, app: &mut App) {
    let title = format!("Installed packages [{}] — marked: {}", app.filtered_names.len(), app.marked.len());
    let block = Block::default().borders(Borders::ALL).title(title);
    let mut items: Vec<ListItem> = Vec::with_capacity(app.filtered_names.len());
    for (idx, name) in app.filtered_names.iter().enumerate() {
        let mut line = name.to_string();
        if app.marked.contains(name) { line.push_str("  [*]"); }
        if let Some(reason) = app.preview_reason.get(name) {
            let tag = match reason.as_str() {
                "target" => "target",
                "auto-dep" => "auto-dep",
                "explicit-dep" => "explicit(-ss)",
                "cascade" => "cascade",
                "unneeded" => "unneeded",
                "blocked" => "blocked",
                _ => "",
            };
            if !tag.is_empty() {
                line.push_str(&format!("  <{}>", tag));
            }
        }
        let mut item = ListItem::new(line);
        if idx == app.selected {
            item = item.style(Style::default().fg(Color::Yellow));
        }
        items.push(item);
    }

    let list = List::new(items)
        .block(block)
        .highlight_style(Style::default().bg(Color::Blue).fg(Color::White))
        .highlight_symbol("▸ ");

    f.render_widget(list, area);
}

fn draw_right(f: &mut Frame, area: Rect, app: &mut App) {
    let block = Block::default().borders(Borders::ALL).title("Package info");
    let inner = block.inner(area);
    f.render_widget(block, area);

    if let Some(pkg) = app.current_pkg() {
        // Header
        let mut text = vec![
            Line::from(format!("{}  {}", pkg.name, pkg.version)).style(Style::default().fg(Color::Yellow)),
            Line::from(pkg.description.clone()),
            Line::from(""),
            Line::from(format!("Install reason: {:?}", pkg.install_reason)),
            Line::from(format!("Installed size: {} bytes", pkg.installed_size_bytes)),
        ];

        // Why would this be removed?
        if let Some(tag) = app.preview_reason.get(&pkg.name) {
            text.push(Line::from(""));
            text.push(Line::from(format!("Removal reason: {}", tag)));
            if tag == "blocked" {
                if let Some(reqs) = app.graph.rev.get(&pkg.name) {
                    let kept: Vec<_> = reqs.iter().filter(|r| !app.preview_removed.contains(*r)).cloned().collect();
                    if !kept.is_empty() {
                        text.push(Line::from(format!("Blocked by kept dependents: {}", kept.join(", "))));
                    }
                }
            }
        } else if app.marked.contains(&pkg.name) {
            text.push(Line::from(""));
            text.push(Line::from("Removal reason: (not in preview) — likely BLOCKED (has dependents) or excluded by -u."));
        }

        // Depends
        text.push(Line::from(""));
        text.push(Line::from("Depends on:"));
        if pkg.depends.is_empty() {
            text.push(Line::from("  (none)"));
        } else {
            let mut deps = pkg.depends.clone();
            deps.sort();
            for d in deps {
                let mut suffix = String::new();
                if app.preview_removed.contains(&d) {
                    suffix.push_str("  [will remove]");
                }
                text.push(Line::from(format!("  {d}{suffix}")));
            }
        }

        // Required by
        text.push(Line::from(""));
        text.push(Line::from("Required by:"));
        if pkg.required_by.is_empty() {
            text.push(Line::from("  (none)"));
        } else {
            let mut r = pkg.required_by.clone();
            r.sort();
            for d in r {
                let mut suffix = String::new();
                if app.preview_removed.contains(&d) {
                    suffix.push_str("  [removed]");
                } else {
                    suffix.push_str("  [kept]");
                }
                text.push(Line::from(format!("  {d}{suffix}")));
            }
        }

        let paragraph = Paragraph::new(text).wrap(Wrap { trim: true });
        f.render_widget(paragraph, inner);
    } else {
        let paragraph = Paragraph::new("No package selected").block(Block::default());
        f.render_widget(paragraph, inner);
    }
}

fn draw_footer(f: &mut Frame, area: Rect, app: &App) {
    let help = "↑/↓ select • / filter • Space mark • d remove… (toggle flags + live preview) • Enter run • q quit";
    let block = Block::default().borders(Borders::ALL);
    let p = Paragraph::new(help).block(block);
    f.render_widget(p, area);
}

fn draw_filter_modal(f: &mut Frame, app: &mut App) {
    let area = centered_rect(60, 25, f.area());
    let block = Block::default().borders(Borders::ALL).title("Filter (type, Enter apply, Esc cancel)");
    f.render_widget(Clear, area); // clear under the popup
    f.render_widget(block, area);
    let inner = Rect { x: area.x + 1, y: area.y + 1, width: area.width - 2, height: 3 };
    let p = Paragraph::new(app.filter_input.clone()).block(Block::default());
    f.render_widget(p, inner);
}

fn draw_transient_remove(f: &mut Frame, app: &mut App) {
    let area = centered_rect(90, 80, f.area());
    f.render_widget(Clear, area);
    let block = Block::default().borders(Borders::ALL).title("Remove (transient)");
    let inner = block.inner(area);
    f.render_widget(block, area);

    let rows = vec![
        Line::from(format!("Targets: {}", if app.marked.is_empty(){ "(none)".into() } else { app.marked.iter().cloned().collect::<Vec<_>>().join(", ") })),
        Line::from(""),
        Line::from(format!("Flags:   s:recursive(-s)={}   S:recurse-all(-ss)={}   c:cascade(-c)={}   u:unneeded(-u)={}   n:nosave(-n)={}",
            yes(app.flags.recursive), yes(app.flags.recurse_all), yes(app.flags.cascade), yes(app.flags.unneeded), yes(app.flags.nosave))),
        Line::from(""),
        Line::from("Live preview (from pacman -R --print):"),
    ];

    let mut text = Text::from(rows);

    if app.preview_removed.is_empty() {
        text.extend(Text::from(Line::from("  (no packages to remove)")));
    } else {
        let mut items: Vec<String> = app.preview_removed.iter().cloned().collect();
        items.sort();
        for n in items {
            let tag = app.preview_reason.get(&n).cloned().unwrap_or_default();
            text.extend(Text::from(Line::from(format!("  - {n}    <{tag}>"))));
        }
    }

    // Command line preview
    text.extend(Text::from(vec![Line::from(""), Line::from(format!("Command: pacman -R {} {}", app.flags.as_run_args().join(" "), app.marked.iter().cloned().collect::<Vec<_>>().join(" ")))]));

    let para = Paragraph::new(text).wrap(Wrap { trim: true });
    f.render_widget(para, inner);
}

fn draw_confirm(f: &mut Frame, app: &mut App) {
    let area = centered_rect(60, 25, f.area());
    f.render_widget(Clear, area);
    let block = Block::default().borders(Borders::ALL).title("Confirm removal");
    let inner = block.inner(area);
    f.render_widget(block, area);

    let lines = vec![
        Line::from("Are you sure you want to run the command below?"),
        Line::from("TUI will temporarily suspend for sudo/pacman output."),
        Line::from(""),
        Line::from(format!("pacman -R {} {}", app.flags.as_run_args().join(" "), app.marked.iter().cloned().collect::<Vec<_>>().join(" "))),
        Line::from(""),
        Line::from("[Enter] Yes    [Esc] Cancel"),
    ];
    let p = Paragraph::new(Text::from(lines)).wrap(Wrap { trim: true });
    f.render_widget(p, inner);
}

fn yes(b: bool) -> &'static str { if b { "ON" } else { "off" } }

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

    let area = Layout::default()
        .direction(Direction::Horizontal)
        .constraints(
            [
                Constraint::Percentage((100 - pct_x) / 2),
                Constraint::Percentage(pct_x),
                Constraint::Percentage((100 - pct_x) / 2),
            ]
            .as_ref(),
        )
        .split(popup_layout[1])[1];
    area
}
