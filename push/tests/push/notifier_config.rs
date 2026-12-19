//! push-notifier: Callers depend on a notifier interface. The `[notifier]`
//! section picks exactly one implementation, and refuses the remote one, which
//! is not built.

use std::path::Path;

use push::{
    LocalSocketNotifier, LoggingNotifier, Notifier, NotifierConfig, NotifierConfigError, Payload,
    SendResult, Target, pb,
};

fn section(text: &str) -> toml::Table {
    text.parse().expect("toml")
}

fn parse(text: &str) -> Result<NotifierConfig, NotifierConfigError> {
    let table = section(text);
    NotifierConfig::from_toml(table.get("notifier"), Path::new("/etc/caller"))
}

// spec: push-notifier/callers-depend-on-a-notifier-interface
#[test]
fn socket_gives_the_local_socket_notifier_and_no_section_the_logging_one() {
    assert_eq!(
        parse("[notifier]\nsocket = \"/run/vyajena-notify/chat.sock\"\n").expect("socket"),
        NotifierConfig::LocalSocket("/run/vyajena-notify/chat.sock".into())
    );
    assert_eq!(parse("").expect("none"), NotifierConfig::Logging);
    assert_eq!(
        parse("[notifier]\nsocket = \"n.sock\"\n").expect("relative"),
        NotifierConfig::LocalSocket("/etc/caller/n.sock".into())
    );
}

// spec: push-notifier/callers-depend-on-a-notifier-interface
#[test]
fn an_endpoint_or_both_keys_refuse_to_start() {
    let remote = parse("[notifier]\nendpoint = \"notifier.example:9000\"\n").expect_err("remote");
    assert!(matches!(remote, NotifierConfigError::RemoteNotBuilt));
    assert!(remote.to_string().contains("not built"), "{remote}");
    assert!(matches!(
        parse("[notifier]\nsocket = \"a\"\nendpoint = \"b\"\n").expect_err("both"),
        NotifierConfigError::Both
    ));
    assert!(matches!(
        parse("[notifier]\nsocket = \"\"\n").expect_err("empty"),
        NotifierConfigError::Socket
    ));
    assert!(matches!(
        parse("[notifier]\nsockt = \"a\"\n").expect_err("typo"),
        NotifierConfigError::Unknown(_)
    ));
    assert!(matches!(
        parse("notifier = \"a\"\n").expect_err("not a table"),
        NotifierConfigError::NotATable
    ));
}

fn token() -> Target {
    Target::Token(pb::PushToken {
        platform: pb::PushPlatform::Apns as i32,
        token: "ab".repeat(32),
    })
}

// spec: push-notifier/callers-depend-on-a-notifier-interface
// spec: push-notifier/callers-degrade-when-the-notifier-is-down
#[tokio::test]
async fn the_logging_notifier_sends_nothing_and_a_missing_socket_is_not_sent() {
    assert_eq!(
        LoggingNotifier
            .send(token(), Payload::Wake { queued: 1 })
            .await,
        SendResult::Sent
    );
    let dir = tempfile::tempdir().expect("dir");
    let missing = LocalSocketNotifier::new(&dir.path().join("chat.sock"));
    assert_eq!(
        missing.send(token(), Payload::Wake { queued: 1 }).await,
        SendResult::NotSent
    );
    // No fallback: the config names one implementation and keeps it.
    let built = NotifierConfig::LocalSocket(dir.path().join("chat.sock")).build();
    assert_eq!(
        built.send(token(), Payload::Wake { queued: 1 }).await,
        SendResult::NotSent
    );
}
