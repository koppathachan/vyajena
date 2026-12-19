//! server-deployment (notifier-service): the notifier's committed unit and
//! sockets, the user and groups `harden.sh` makes, and the order `deploy.sh`
//! installs in, checked as written. The host itself is checked by the private
//! hardening check (`~/.vyajena-relay/check.sh`).

use std::path::{Path, PathBuf};

use crate::support::Check;

fn read(path: &str) -> String {
    let repo: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .check("repo root")
        .to_path_buf();
    std::fs::read_to_string(repo.join(path)).check(path)
}

fn has_line(text: &str, line: &str) -> bool {
    text.lines().any(|l| l == line)
}

/// Where `needle` first appears in `text`.
fn at(text: &str, needle: &str) -> usize {
    text.find(needle)
        .unwrap_or_else(|| panic!("missing {needle}"))
}

// spec: server-deployment/notifier-service-sandbox
#[test]
fn the_notifier_runs_as_its_own_user_sandboxed_loopback_only_and_restarted() {
    let unit = read("deploy/server/vyajena-notify.service");
    let server = read("deploy/server/vyajena.service");
    for line in [
        "User=vyajena-notify",
        "Group=vyajena-notify",
        "ExecStart=/usr/local/bin/vyajena-notify --config /etc/vyajena-notify/push.toml",
        "Sockets=vyajena-notify-chat.socket vyajena-notify-game.socket",
        "StateDirectory=vyajena-notify",
        "StateDirectoryMode=0700",
        "UMask=0077",
        "Restart=always",
        "IPAddressAllow=localhost",
        "IPAddressDeny=any",
        "MemoryMax=64M",
    ] {
        assert!(has_line(&unit, line), "vyajena-notify.service lacks {line}");
    }
    // The same sandbox as the chat server, line for line.
    let sandbox = |text: &str| -> Vec<String> {
        let start = at(text, "NoNewPrivileges=yes");
        let end = at(text, "IPAddressDeny=any");
        text[start..end]
            .lines()
            .filter(|l| !l.starts_with('#'))
            .map(str::to_owned)
            .collect()
    };
    assert_eq!(sandbox(&unit), sandbox(&server));
    // Its only writable paths are its state and the socket units' directory.
    assert!(!unit.contains("ReadWritePaths"));
    assert!(!unit.contains("RuntimeDirectory"));
    assert!(
        !unit.contains("ListenStream"),
        "the notifier itself listens on nothing"
    );

    for (role, member) in [("chat", "vyajena"), ("game", "refereed")] {
        let socket = read(&format!("deploy/server/vyajena-notify-{role}.socket"));
        for line in [
            format!("ListenStream=/run/vyajena-notify/{role}.sock"),
            "SocketUser=vyajena-notify".to_owned(),
            format!("SocketGroup=vyajena-notify-{role}"),
            "SocketMode=0660".to_owned(),
            "DirectoryMode=0751".to_owned(),
            format!("FileDescriptorName={role}"),
            "Service=vyajena-notify.service".to_owned(),
        ] {
            assert!(has_line(&socket, &line), "{role} socket lacks {line}");
        }
        assert!(
            socket.contains(member),
            "{role} socket names its one member"
        );
    }

    let harden = read("deploy/server/harden.sh");
    for line in [
        "    useradd --system --user-group --home-dir /var/lib/vyajena-notify --no-create-home \\",
        "      --shell /usr/sbin/nologin vyajena-notify",
        "  for group in vyajena-notify-chat vyajena-notify-game; do",
        "    [ \"$group\" = vyajena-notify-game ] && want=refereed",
        "        gpasswd -d \"$member\" \"$group\" >/dev/null",
    ] {
        assert!(has_line(&harden, line), "harden.sh lacks {line}");
    }
}

// spec: server-deployment/deploy-moves-the-push-credentials-to-the-notifier
#[test]
fn deploy_starts_the_notifier_before_the_chat_server_then_deletes_the_old_keys() {
    let deploy = read("deploy/server/deploy.sh");
    let install = &deploy[at(&deploy, "remote_install() {")..];
    let install = &install[..at(install, "\n}\n")];
    let keys = at(install, "remote_notifier_install \"$staging\"");
    let notifier = at(install, "remote_notifier_start");
    let restart = at(install, "systemctl restart vyajena.service");
    let healthy = at(
        install,
        "remote_wait_ready vyajena.service \"$server_port\"",
    );
    let delete = at(
        install,
        "rm -rf /var/lib/vyajena/push /etc/vyajena/push.toml",
    );
    assert!(keys < notifier && notifier < restart && restart < healthy && healthy < delete);
    assert!(has_line(&deploy, "remote_notifier_start() {"));
    assert!(
        deploy.contains(
            "[ -S /run/vyajena-notify/chat.sock ] && [ -S /run/vyajena-notify/game.sock ]"
        )
    );
    assert!(
        !install.contains("\"$staging/push.toml\" /etc/vyajena/push.toml"),
        "no push.toml for the chat server"
    );

    let config = read("deploy/server/config.toml");
    assert!(has_line(&config, "[notifier]"));
    assert!(has_line(
        &config,
        "socket = \"/run/vyajena-notify/chat.sock\""
    ));
    let review = read("deploy/server/review.toml");
    assert!(
        !review.contains("[notifier]"),
        "the review server pushes nothing"
    );

    // Rollback to a server from before the notifier: keys back in its folder,
    // --push back, [notifier] out, the notifier off.
    let rollback = &deploy[at(&deploy, "remote_rollback() {")..];
    let rollback = &rollback[..at(rollback, "\n}\n")];
    for needle in [
        "if grep -q -- '--push' <<<\"$help\"; then",
        "remote_push_keys \"$staging/push\" vyajena",
        "& --push /etc/vyajena/push.toml|' \"$unit\"",
        "sed -i '/^# Wake pings go through the notifier/,/^socket = /d' \"$config\"",
        "systemctl disable --now --quiet vyajena-notify.service vyajena-notify-chat.socket vyajena-notify-game.socket",
    ] {
        assert!(rollback.contains(needle), "rollback lacks {needle}");
    }
    let build = read("deploy/server/build.sh");
    assert!(build.contains("-p notifier"));
}

// spec: server-deployment/the-notifier-keeps-no-state-of-its-own
#[test]
fn the_notifiers_state_is_only_the_installed_keys() {
    let unit = read("deploy/server/vyajena-notify.service");
    // Its state directory is only the credentials deploy.sh installs; the
    // keys are copied from the Mac on every deploy.
    assert!(has_line(&unit, "StateDirectory=vyajena-notify"));
    let deploy = read("deploy/server/deploy.sh");
    assert!(deploy.contains("  remote_push_keys \"$staging/push\"\n"));
    let push = read("deploy/server/push.toml");
    assert!(has_line(
        &push,
        "credentials_dir = \"/var/lib/vyajena-notify/push\""
    ));
    for key in ["database", "store", "sqlite"] {
        assert!(!push.contains(key), "push.toml names {key}");
    }
}
