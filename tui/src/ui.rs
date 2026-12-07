//! Rendering: one pure `draw` turns [`App`] state into a frame (native-clients
//! D6). A chat-list pane, a conversation pane, a composer and a status line.

use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, List, ListItem, Paragraph, Wrap};

use crate::app::{App, body_line, chat_label, conn_label};

/// Draws the whole UI for the current state.
pub fn draw(frame: &mut Frame, app: &App) {
    let columns = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(28), Constraint::Min(20)])
        .split(frame.area());

    draw_chats(frame, app, columns[0]);

    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(3),
            Constraint::Length(3),
            Constraint::Length(1),
        ])
        .split(columns[1]);

    draw_messages(frame, app, rows[0]);
    draw_composer(frame, app, rows[1]);
    draw_status(frame, app, rows[2]);
}

fn draw_chats(frame: &mut Frame, app: &App, area: ratatui::layout::Rect) {
    let selected = app.selected_index();
    let items: Vec<ListItem> = app
        .chats
        .iter()
        .enumerate()
        .map(|(i, chat)| {
            let label = chat_label(chat);
            let style = if Some(i) == selected {
                Style::default().add_modifier(Modifier::REVERSED)
            } else {
                Style::default()
            };
            ListItem::new(Line::from(Span::styled(label, style)))
        })
        .collect();
    let list = List::new(items).block(Block::default().borders(Borders::ALL).title("chats"));
    frame.render_widget(list, area);
}

fn draw_messages(frame: &mut Frame, app: &App, area: ratatui::layout::Rect) {
    let lines: Vec<Line> = app
        .messages
        .iter()
        .map(|m| {
            let who = if m.own_user {
                "me".to_owned()
            } else {
                m.sender.username.clone()
            };
            Line::from(vec![
                Span::styled(
                    format!("{who}: "),
                    Style::default().add_modifier(Modifier::BOLD),
                ),
                Span::raw(body_line(m)),
            ])
        })
        .collect();
    // Keep the newest lines in view by scrolling past the overflow.
    let height = area.height.saturating_sub(2) as usize; // minus the border rows
    let scroll = lines.len().saturating_sub(height) as u16;
    let paragraph = Paragraph::new(lines)
        .block(Block::default().borders(Borders::ALL).title("conversation"))
        .wrap(Wrap { trim: false })
        .scroll((scroll, 0));
    frame.render_widget(paragraph, area);
}

fn draw_composer(frame: &mut Frame, app: &App, area: ratatui::layout::Rect) {
    let composer = Paragraph::new(app.composer.as_str()).block(
        Block::default()
            .borders(Borders::ALL)
            .title("message (Enter to send)"),
    );
    frame.render_widget(composer, area);
}

fn draw_status(frame: &mut Frame, app: &App, area: ratatui::layout::Rect) {
    let chat_name = app
        .chats
        .iter()
        .find(|c| c.id == app.selected)
        .map(chat_label)
        .unwrap_or_else(|| "lobby".to_owned());
    let conn = conn_label(app.conn);
    let mut text = match &app.identity {
        Some(id) => format!(" {id} · {conn} · {chat_name} · Ctrl+C to quit"),
        None => format!(" {conn} · {chat_name} · Ctrl+C to quit"),
    };
    if let Some(status) = &app.status_line {
        text.push_str(" · ");
        text.push_str(status);
    }
    let status = Paragraph::new(text).style(Style::default().add_modifier(Modifier::DIM));
    frame.render_widget(status, area);
}
