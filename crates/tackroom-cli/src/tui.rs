use std::io;

use ratatui::Frame;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind};
use ratatui::layout::{Constraint, Layout};
use ratatui::style::{Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph, Row, Table, TableState};
use tackroom::{Acp, Detected};

use crate::{acp_label, login_label, source_label, version_or_unknown};

pub fn run(scan: impl Fn() -> Vec<Detected>) -> io::Result<()> {
    let mut detected = scan();
    let mut state = TableState::default().with_selected(Some(0));

    ratatui::run(|terminal| {
        loop {
            terminal.draw(|frame| draw(frame, &detected, &mut state))?;

            let Event::Key(key) = event::read()? else {
                continue;
            };

            if key.kind != KeyEventKind::Press {
                continue;
            }

            match key.code {
                KeyCode::Char('q') | KeyCode::Esc => return Ok(()),
                KeyCode::Down | KeyCode::Char('j') => state.select_next(),
                KeyCode::Up | KeyCode::Char('k') => state.select_previous(),
                KeyCode::Char('r') => detected = scan(),
                _ => {}
            }
        }
    })
}

fn draw(frame: &mut Frame, detected: &[Detected], state: &mut TableState) {
    let [list, details, help] = Layout::vertical([
        Constraint::Fill(1),
        Constraint::Length(5),
        Constraint::Length(1),
    ])
    .areas(frame.area());

    let rows = detected.iter().map(|d| {
        Row::new([
            d.install.harness.id,
            version_or_unknown(&d.install.version),
            source_label(&d.source),
            login_label(d.logged_in),
            acp_label(d),
        ])
    });

    let widths = [
        Constraint::Length(12),
        Constraint::Length(10),
        Constraint::Length(10),
        Constraint::Length(8),
        Constraint::Fill(1),
    ];

    let table = Table::new(rows, widths)
        .header(Row::new(["Harness", "Version", "Source", "Login", "ACP"]).bold())
        .block(Block::bordered().title(" Installs "))
        .row_highlight_style(Style::new().reversed());

    frame.render_stateful_widget(table, list, state);

    let selected = state.selected().and_then(|i| detected.get(i));
    let text = match selected {
        Some(d) => details_lines(d),
        None => vec![Line::from("No harness installs found.")],
    };

    frame.render_widget(
        Paragraph::new(text).block(Block::bordered().title(" Details ")),
        details,
    );
    frame.render_widget(Line::from(" ↑↓ select   r rescan   q quit").dim(), help);
}

fn details_lines(d: &Detected) -> Vec<Line<'static>> {
    let state_dir = d
        .state_dir
        .as_ref()
        .map_or("unknown".to_owned(), |dir| dir.display().to_string());

    let acp = match (d.install.harness.acp, &d.adapter) {
        (Acp::Native { args, .. }, _) => format!("native: {}", args.join(" ")),
        (Acp::Adapter { .. }, Some(bin)) => format!("adapter: {}", bin.display()),
        (Acp::Adapter { bin, .. }, None) => format!("{bin} not found"),
        (Acp::None, _) => "unsupported".to_owned(),
    };

    vec![
        field("Binary", d.install.bin.display().to_string()),
        field("State", state_dir),
        field("ACP", acp),
    ]
}

fn field(name: &'static str, value: String) -> Line<'static> {
    Line::from(vec![
        Span::raw(format!("{name:<8}")).dim(),
        Span::raw(value),
    ])
}
