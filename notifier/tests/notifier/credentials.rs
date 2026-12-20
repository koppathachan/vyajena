//! push-notifier: Notifier is the only holder of push credentials. The binary
//! refuses to start when a key file is not owner-only; the mode rules for every
//! file and the folder are fast tests on `Credentials::load` (push/tests/push/config.rs).

use std::process::Command;

use crate::push_support::{apns_key, set_mode, write_key};

fn run(config_dir: &std::path::Path) -> std::process::Output {
    let config = config_dir.join("push.toml");
    std::fs::write(
        &config,
        "credentials_dir = \"creds\"\napns_team_id = \"XMVHK3YASX\"\napns_topic = \"com.purplechaamba.vyajena\"\nchat_socket = \"chat.sock\"\ngame_socket = \"game.sock\"\n",
    )
    .expect("config");
    Command::new(env!("CARGO_BIN_EXE_vyajena-notify"))
        .arg("--config")
        .arg(&config)
        .env("RUST_LOG", "info")
        .output()
        .expect("run vyajena-notify")
}

// spec: push-notifier/notifier-is-the-only-holder-of-push-credentials
#[test]
fn a_loose_key_file_stops_the_notifier_naming_the_file_and_mode() {
    let root = tempfile::tempdir().expect("root");
    let creds = root.path().join("creds");
    std::fs::create_dir(&creds).expect("creds");
    set_mode(&creds, 0o700);
    let key = write_key(&creds, "AuthKey_ABC123DEFG.p8", &apns_key().0);
    set_mode(&key, 0o644);

    let out = run(root.path());
    assert!(!out.status.success());
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(text.contains("AuthKey_ABC123DEFG.p8"), "{text}");
    assert!(text.contains("644"), "{text}");
    assert!(
        !root.path().join("chat.sock").exists(),
        "no socket was made"
    );
}
