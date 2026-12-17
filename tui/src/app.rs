//! The TUI application state and its synchronous, pure reducer (native-clients
//! D6). `App` holds all UI state; `on_event` folds core [`client::Event`]s into
//! it and `on_key` turns key presses into state changes and [`Action`]s for the
//! runtime (`main.rs`) to run against the [`client::Client`]. No `Client` call
//! happens here, so the reducer is unit-testable without a server.

use client::{Chat, ChatId, ConnectionState, Event, Message, MessageBody};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// What the runtime should do after a key press.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Nothing beyond the state change already applied.
    None,
    /// Send this text to the selected chat.
    SendText(String),
    /// Quit the app.
    Quit,
}

/// All TUI state, rendered each frame by [`crate::ui::draw`].
pub struct App {
    /// The chat list (lobby, named groups, DMs), newest activity first.
    pub chats: Vec<Chat>,
    /// The chat the conversation pane shows and `send` targets.
    pub selected: ChatId,
    /// The selected chat's messages, oldest first.
    pub messages: Vec<Message>,
    /// The composer text.
    pub composer: String,
    /// The connection state, for the status line.
    pub conn: ConnectionState,
    /// This device's signed-in identity (e.g. `tui@chat`), for the status line.
    pub identity: Option<String>,
    /// A transient status/error line, if any.
    pub status_line: Option<String>,
    /// Set when the user asked to quit.
    pub should_quit: bool,
    /// The runtime should reload the chat list.
    pub chats_dirty: bool,
    /// The runtime should reload the selected chat's messages.
    pub messages_dirty: bool,
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}

impl App {
    /// A fresh app: the lobby selected, disconnected, nothing loaded.
    pub fn new() -> Self {
        Self {
            chats: Vec::new(),
            selected: ChatId::MAIN,
            messages: Vec::new(),
            composer: String::new(),
            conn: ConnectionState::Disconnected,
            identity: None,
            status_line: None,
            should_quit: false,
            chats_dirty: true,
            messages_dirty: true,
        }
    }

    /// Records this device's signed-in identity, shown in the status line.
    pub fn set_identity(&mut self, identity: String) {
        self.identity = Some(identity);
    }

    /// The runtime loaded the chat list.
    pub fn set_chats(&mut self, chats: Vec<Chat>) {
        self.chats = chats;
        self.chats_dirty = false;
        // Keep the selection valid; default to the lobby if it vanished.
        if !self.chats.iter().any(|c| c.id == self.selected) && !self.chats.is_empty() {
            self.selected = ChatId::MAIN;
            self.messages_dirty = true;
        }
    }

    /// The runtime loaded the selected chat's messages.
    pub fn set_messages(&mut self, messages: Vec<Message>) {
        self.messages = messages;
        self.messages_dirty = false;
    }

    /// The index of the selected chat in [`App::chats`], if present.
    pub fn selected_index(&self) -> Option<usize> {
        self.chats.iter().position(|c| c.id == self.selected)
    }

    /// Folds a core event into the state (native-clients: a live conversation).
    pub fn on_event(&mut self, event: &Event) {
        match event {
            Event::Message(message) => {
                if message.chat == self.selected {
                    self.messages.push(message.clone());
                }
                // The chat list's unread counts / ordering changed.
                self.chats_dirty = true;
            }
            Event::ChatsChanged | Event::MembersChanged { .. } | Event::JoinedGroup => {
                self.chats_dirty = true;
            }
            Event::Connection(state) => {
                self.conn = *state;
            }
            Event::Removed => {
                self.status_line = Some("this device was removed".to_owned());
            }
            _ => {}
        }
    }

    /// Turns a key press into an [`Action`], applying the local state change.
    pub fn on_key(&mut self, key: KeyEvent) -> Action {
        // Ctrl+C always quits.
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            self.should_quit = true;
            return Action::Quit;
        }
        match key.code {
            KeyCode::Enter => {
                let text = self.composer.trim().to_owned();
                if text.is_empty() {
                    Action::None
                } else {
                    self.composer.clear();
                    Action::SendText(text)
                }
            }
            KeyCode::Char(c) => {
                self.composer.push(c);
                Action::None
            }
            KeyCode::Backspace => {
                self.composer.pop();
                Action::None
            }
            KeyCode::Up => {
                self.select_by(-1);
                Action::None
            }
            KeyCode::Down => {
                self.select_by(1);
                Action::None
            }
            KeyCode::Esc => {
                self.should_quit = true;
                Action::Quit
            }
            _ => Action::None,
        }
    }

    /// Moves the selection by `delta` through the chat list.
    fn select_by(&mut self, delta: isize) {
        if self.chats.is_empty() {
            return;
        }
        let current = self.selected_index().unwrap_or(0) as isize;
        let last = (self.chats.len() - 1) as isize;
        let next = (current + delta).clamp(0, last) as usize;
        let id = self.chats[next].id;
        if id != self.selected {
            self.selected = id;
            self.messages.clear();
            self.messages_dirty = true;
        }
    }
}

/// A one-line rendering of a message body (text, or a kind tag for media).
pub fn body_line(message: &Message) -> String {
    match &message.body {
        MessageBody::Text(text) => text.clone(),
        MessageBody::Image(image) => match &image.caption {
            Some(caption) => format!("[image] {caption}"),
            None => "[image]".to_owned(),
        },
        MessageBody::Audio(_) => "[voice message]".to_owned(),
        MessageBody::Video(video) => match &video.caption {
            Some(caption) => format!("[video] {caption}"),
            None => "[video]".to_owned(),
        },
        MessageBody::Deleted { .. } => "[deleted]".to_owned(),
        _ => "[unsupported]".to_owned(),
    }
}

/// A short label for the connection state, for the status line.
pub fn conn_label(state: ConnectionState) -> &'static str {
    match state {
        ConnectionState::Connecting => "connecting…",
        ConnectionState::Connected => "connected",
        ConnectionState::Disconnected => "disconnected",
        _ => "unknown",
    }
}

/// A short label for a chat, for the chat-list pane.
pub fn chat_label(chat: &Chat) -> String {
    use client::ChatKind;
    let name = match &chat.kind {
        ChatKind::Lobby => "lobby".to_owned(),
        ChatKind::Group { name, .. } => {
            name.clone().unwrap_or_else(|| "(unnamed group)".to_owned())
        }
        ChatKind::Channel { name, .. } => {
            format!("#{}", name.as_deref().unwrap_or("(unnamed channel)"))
        }
        ChatKind::Dm { peer, .. } => format!("DM: {peer}"),
    };
    if chat.unread > 0 {
        format!("{name} ({})", chat.unread)
    } else {
        name
    }
}
