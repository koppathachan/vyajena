//! native-clients: the TUI shows the chat list and a live conversation. These
//! exercise the pure reducer — a core `Event` for the selected chat appends to
//! the pane, a submit yields a send `Action`, and a `Connection` event updates
//! the status — with no `Client` or server, as the runtime feeds it the same
//! events the core emits.

use client::{Chat, ChatId, ChatKind, ConnectionState, Event, Message, MessageBody, UserId};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use tui::app::{Action, App};

fn user(name: &str) -> UserId {
    UserId::new(name, "chat")
}

/// A received text message in `chat`.
fn text_message(id: i64, chat: ChatId, sender: &str, text: &str) -> Message {
    Message {
        id: client::MessageId(id),
        chat,
        sender: user(sender),
        sender_device: [0u8; 16],
        outgoing: false,
        own_user: false,
        body: MessageBody::Text(text.to_owned()),
        mentions: Vec::new(),
        mentions_me: false,
        reply: None,
        sent_at: None,
        accepted_at: None,
        status: None,
    }
}

fn lobby_chat() -> Chat {
    Chat {
        id: ChatId::MAIN,
        kind: ChatKind::Lobby,
        unread: 0,
        unseen_mentions: 0,
        last_message_at: None,
        muted: false,
    }
}

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

fn typed(text: &str, app: &mut App) {
    for c in text.chars() {
        app.on_key(key(KeyCode::Char(c)));
    }
}

// spec: native-clients/the-tui-shows-the-chat-list-and-a-live-conversation
#[test]
fn a_message_for_the_selected_chat_appends_to_the_pane() {
    let mut app = App::new();
    app.set_chats(vec![lobby_chat()]);
    assert_eq!(app.selected, ChatId::MAIN);
    assert!(app.messages.is_empty());

    app.on_event(&Event::Message(text_message(
        1,
        ChatId::MAIN,
        "akhil",
        "live!",
    )));
    assert_eq!(app.messages.len(), 1);
    assert!(matches!(&app.messages[0].body, MessageBody::Text(t) if t == "live!"));

    // A message for another chat does not appear in the selected pane.
    app.on_event(&Event::Message(text_message(
        2,
        ChatId(7),
        "bob",
        "elsewhere",
    )));
    assert_eq!(app.messages.len(), 1);
}

// spec: native-clients/the-tui-shows-the-chat-list-and-a-live-conversation
#[test]
fn submitting_the_composer_yields_a_send_action() {
    let mut app = App::new();
    typed("hello there", &mut app);
    assert_eq!(app.composer, "hello there");

    let action = app.on_key(key(KeyCode::Enter));
    assert_eq!(action, Action::SendText("hello there".to_owned()));
    assert!(app.composer.is_empty(), "the composer clears after sending");

    // Enter on an empty composer sends nothing.
    assert_eq!(app.on_key(key(KeyCode::Enter)), Action::None);
}

// spec: native-clients/the-tui-shows-the-chat-list-and-a-live-conversation
#[test]
fn a_connection_event_updates_the_status() {
    let mut app = App::new();
    assert_eq!(app.conn, ConnectionState::Disconnected);
    app.on_event(&Event::Connection(ConnectionState::Connecting));
    assert_eq!(app.conn, ConnectionState::Connecting);
    app.on_event(&Event::Connection(ConnectionState::Connected));
    assert_eq!(app.conn, ConnectionState::Connected);
}

// spec: native-clients/the-tui-shows-the-chat-list-and-a-live-conversation
#[test]
fn ctrl_c_quits() {
    let mut app = App::new();
    let action = app.on_key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
    assert_eq!(action, Action::Quit);
    assert!(app.should_quit);
}
