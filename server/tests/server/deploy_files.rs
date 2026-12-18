//! relay and server-deployment: the committed deploy files (relay design D11).
//! Checks `deploy/relay/` and `deploy/server/` as written, and runs the scripts
//! that need no host (`secrets.sh`, `render.sh`, `create.sh --dry-run`,
//! `deploy.sh --reset` up to its guards) in temp folders, with fake `ssh`,
//! `scp` and `gcloud` that only record being called. The hosts themselves are
//! checked by `deploy/relay/check.sh` and `deploy/server/check.sh`.

use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use crate::support::Check;
use server::runtime::Config;

const RELAY_IP: &str = "203.0.113.10";

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .check("repo root")
        .to_path_buf()
}

fn read(path: &str) -> String {
    std::fs::read_to_string(repo().join(path)).check(path)
}

/// A `KEY=value` file of the repository as a map.
fn key_values(path: &str) -> BTreeMap<String, String> {
    read(path)
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| {
            let (key, value) = line.split_once('=').check("KEY=value");
            (key.to_owned(), value.to_owned())
        })
        .collect()
}

/// `deploy/relay/relay.conf` and the example network settings
/// (`deploy/network.conf.example`: the real ones are outside the repository).
fn conf(key: &str) -> String {
    if let Some(value) = key_values("deploy/relay/relay.conf").get(key) {
        return value.clone();
    }
    key_values("deploy/network.conf.example")
        .get(key)
        .cloned()
        .check(key)
}

fn mode(path: &Path) -> u32 {
    std::fs::metadata(path)
        .check("metadata")
        .permissions()
        .mode()
        & 0o777
}

/// A temp home with fake `ssh`, `scp` and `gcloud` first on PATH; each
/// appends its arguments to `calls.log` and fails.
struct Sandbox {
    dir: tempfile::TempDir,
}

impl Sandbox {
    fn new() -> Self {
        let dir = tempfile::tempdir().check("temp dir");
        let bin = dir.path().join("bin");
        std::fs::create_dir(&bin).check("bin");
        for tool in ["ssh", "scp", "gcloud"] {
            let path = bin.join(tool);
            let log = dir.path().join("calls.log");
            std::fs::write(
                &path,
                format!(
                    "#!/bin/sh\necho \"{tool} $*\" >> '{}'\nexit 1\n",
                    log.display()
                ),
            )
            .check("fake tool");
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).check("chmod");
        }
        // The real network settings live outside the repository; a sandbox gets
        // the example ones.
        let secrets = dir.path().join("relay-secrets");
        std::fs::create_dir(&secrets).check("secrets dir");
        std::fs::set_permissions(&secrets, std::fs::Permissions::from_mode(0o700)).check("chmod");
        std::fs::write(
            secrets.join("network.conf"),
            read("deploy/network.conf.example"),
        )
        .check("network.conf");
        Self { dir }
    }

    fn secrets(&self) -> PathBuf {
        self.dir.path().join("relay-secrets")
    }

    fn calls(&self) -> String {
        std::fs::read_to_string(self.dir.path().join("calls.log")).unwrap_or_default()
    }

    fn run(&self, script: &str, args: &[&str], stdin: &str) -> Output {
        let path = format!(
            "{}:{}",
            self.dir.path().join("bin").display(),
            std::env::var("PATH").unwrap_or_default()
        );
        let mut child = Command::new("bash")
            .arg(repo().join(script))
            .args(args)
            .env("PATH", path)
            .env("HOME", self.dir.path())
            .env("RELAY_SECRETS", self.secrets())
            .env("BACKUP_ROOT", self.dir.path().join("backups"))
            .env("SERVER", "nobody@192.0.2.1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .check(script);
        if let Some(mut input) = child.stdin.take() {
            use std::io::Write as _;
            input.write_all(stdin.as_bytes()).check("stdin");
        }
        child.wait_with_output().check(script)
    }

    /// Secrets made by `secrets.sh`, plus the relay.env `create.sh` writes.
    fn with_secrets(self) -> Self {
        let out = self.run("deploy/relay/secrets.sh", &[], "");
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        std::fs::write(
            self.secrets().join("relay.env"),
            format!("RELAY_IP={RELAY_IP}\n"),
        )
        .check("relay.env");
        self
    }

    fn secret(&self, name: &str) -> String {
        std::fs::read_to_string(self.secrets().join(name))
            .check(name)
            .trim()
            .to_owned()
    }

    fn render(&self, what: &str) -> String {
        let out = self.run("deploy/relay/render.sh", &[what], "");
        assert!(
            out.status.success(),
            "render {what}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).check("utf-8")
    }
}

fn text(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn toml(text: &str) -> toml::Table {
    text.parse().check("rendered TOML")
}

fn get<'a>(table: &'a toml::Table, path: &str) -> &'a toml::Value {
    let mut parts = path.split('.');
    let first = parts.next().check("path");
    let mut value = table.get(first).check(path);
    for part in parts {
        value = value.get(part).check(path);
    }
    value
}

fn string(table: &toml::Table, path: &str) -> String {
    get(table, path).as_str().check(path).to_owned()
}

/// The `create.sh --dry-run` commands, one per line.
fn dry_run(sandbox: &Sandbox) -> Vec<String> {
    let out = sandbox.run("deploy/relay/create.sh", &["--dry-run"], "");
    assert!(out.status.success(), "{}", text(&out));
    String::from_utf8(out.stdout)
        .check("utf-8")
        .lines()
        .map(|line| line.replace('\\', ""))
        .collect()
}

// --- relay ---------------------------------------------------------------------

// spec: relay/relay-host
#[test]
fn the_relay_is_an_e2_micro_in_mumbai_on_its_own_network() {
    // relay-mumbai: next to the server and its users, not a US region.
    let region = conf("REGION");
    assert_eq!(region, "asia-south1");
    assert!(conf("ZONE").starts_with(&format!("{region}-")));
    // The relay check enforces the same region.
    assert!(read("deploy/relay/check.sh").contains("RELAY_REGION=\"asia-south1\""));
    assert_eq!(conf("MACHINE_TYPE"), "e2-micro");
    assert_eq!(conf("DISK_TYPE"), "pd-standard");
    let disk: u32 = conf("DISK_GB").parse().check("DISK_GB");
    assert!(disk <= 30, "{disk} GB is over the 30 GB limit");
    assert_eq!(conf("PROJECT"), "vyajena");
    assert_eq!(conf("PUBLIC_PORT"), "443");
    assert_eq!(conf("RELAY_HOST"), "vyajarelay.purplechaamba.com");

    let sandbox = Sandbox::new().with_secrets();
    let commands = dry_run(&sandbox);
    let vm = commands
        .iter()
        .find(|c| c.starts_with("gcloud compute instances create"))
        .check("instance create");
    for flag in [
        "--machine-type=e2-micro",
        "--no-service-account",
        "--no-scopes",
        "--boot-disk-type=pd-standard",
        "--zone=asia-south1-c",
        "subnet=vyajena-relay,address=",
        "block-project-ssh-keys=TRUE",
        "enable-oslogin=FALSE",
        "serial-port-enable=FALSE",
    ] {
        assert!(vm.contains(flag), "VM create lacks {flag}: {vm}");
    }
    // Its own VPC, never `default`, and a static address (no DNS).
    assert!(
        commands
            .iter()
            .any(|c| c.starts_with("gcloud compute networks create vyajena-relay"))
    );
    assert!(
        commands
            .iter()
            .any(|c| c.starts_with("gcloud compute addresses create vyajena-relay"))
    );
    // The address and subnet are made in Mumbai.
    for create in [
        "compute addresses create",
        "compute networks subnets create",
    ] {
        let line = commands
            .iter()
            .find(|c| c.contains(create))
            .check("regional create");
        assert!(line.contains("--region=asia-south1"), "{line}");
    }
    assert!(
        !commands
            .iter()
            .any(|c| c.contains("network=default") || c.contains("dns"))
    );
}

// spec: relay/relay-firewall
#[test]
fn the_firewall_opens_443_and_the_tunnel_and_ssh_only_from_iap() {
    let sandbox = Sandbox::new().with_secrets();
    let commands = dry_run(&sandbox);
    let rules: Vec<&String> = commands
        .iter()
        .filter(|c| c.contains("firewall-rules create"))
        .collect();
    assert_eq!(rules.len(), 4, "{rules:#?}");
    let tunnel = conf("TUNNEL_PORT");
    let review = conf("REVIEW_PORT");
    let expect = [
        ("tcp:443", "0.0.0.0/0"),
        (&*format!("tcp:{review}"), "0.0.0.0/0"),
        (&*format!("tcp:{tunnel}"), "0.0.0.0/0"),
        ("tcp:22", &*conf("IAP_RANGE")),
    ];
    for (port, range) in expect {
        let rule = rules
            .iter()
            .find(|r| r.contains(&format!("--rules={port} ")))
            .check(port);
        assert!(
            rule.contains(&format!("--source-ranges={range} ")),
            "{rule}"
        );
        assert!(
            rule.contains("--direction=INGRESS --action=ALLOW"),
            "{rule}"
        );
        assert!(rule.contains("--network=vyajena-relay"), "{rule}");
        assert!(rule.contains("--no-enable-logging"), "{rule}");
    }
    let subnet = commands
        .iter()
        .find(|c| c.contains("subnets create"))
        .check("subnet");
    assert!(subnet.contains("--no-enable-flow-logs"), "{subnet}");
}

// spec: relay/tunnel-authentication
#[test]
fn the_tunnel_uses_noise_with_the_pinned_relay_key_and_the_token() {
    let sandbox = Sandbox::new().with_secrets();
    let server = toml(&sandbox.render("relay-server"));
    let client = toml(&sandbox.render("server-tunnel"));
    let tunnel = conf("TUNNEL_PORT");

    for (side, table) in [("server", &server), ("client", &client)] {
        assert_eq!(string(table, &format!("{side}.transport.type")), "noise");
        assert_eq!(
            string(table, &format!("{side}.transport.noise.pattern")),
            "Noise_NK_25519_ChaChaPoly_BLAKE2s"
        );
        assert_eq!(
            string(table, &format!("{side}.services.vyajena.token")),
            sandbox.secret("token")
        );
        assert_eq!(
            string(table, &format!("{side}.services.vyajena.type")),
            "tcp"
        );
    }
    // The relay holds the private key; the server pins the public one.
    assert_eq!(
        string(&server, "server.transport.noise.local_private_key"),
        sandbox.secret("noise.key")
    );
    assert_eq!(
        string(&client, "client.transport.noise.remote_public_key"),
        sandbox.secret("noise.pub")
    );
    assert_ne!(sandbox.secret("noise.key"), sandbox.secret("noise.pub"));
    // The server dials out; the relay listens.
    assert_eq!(
        string(&server, "server.bind_addr"),
        format!("0.0.0.0:{tunnel}")
    );
    assert_eq!(
        string(&client, "client.remote_addr"),
        format!("{RELAY_IP}:{tunnel}")
    );
    assert_eq!(
        string(&server, "server.services.vyajena.bind_addr"),
        "0.0.0.0:443"
    );
    assert_eq!(
        string(&client, "client.services.vyajena.local_addr"),
        format!("127.0.0.1:{}", conf("SERVER_PORT"))
    );
}

// spec: relay/relay-host-hardening
#[test]
fn rathole_on_the_relay_is_sandboxed_with_only_the_bind_capability() {
    let unit = read("deploy/relay/vyajena-relay.service");
    for line in [
        "DynamicUser=yes",
        "CapabilityBoundingSet=CAP_NET_BIND_SERVICE",
        "AmbientCapabilities=CAP_NET_BIND_SERVICE",
        "NoNewPrivileges=yes",
        "ProtectSystem=strict",
        "ProtectHome=yes",
        "PrivateTmp=yes",
        "RestrictAddressFamilies=AF_INET AF_INET6",
        "SystemCallFilter=~@privileged @resources",
    ] {
        assert!(
            unit.lines().any(|l| l == line),
            "vyajena-relay.service lacks {line}"
        );
    }
    assert!(
        !unit.contains("PrivateUsers=yes"),
        "PrivateUsers voids the capability"
    );
    let deploy = read("deploy/relay/deploy.sh");
    for line in [
        "PermitRootLogin no",
        "PasswordAuthentication no",
        "KbdInteractiveAuthentication no",
        "Unattended-Upgrade::Automatic-Reboot \"false\";",
    ] {
        assert!(deploy.contains(line), "relay deploy.sh lacks {line}");
    }
    // SSH only through IAP: the scripts dial through start-iap-tunnel.
    let lib = read("deploy/relay/lib.sh");
    assert!(lib.contains("ProxyCommand=gcloud compute start-iap-tunnel"));
    assert!(lib.contains("StrictHostKeyChecking=yes"));
}

// spec: relay/relay-keeps-no-state
#[test]
fn the_relay_has_no_writable_path_and_logs_in_ram_only() {
    let unit = read("deploy/relay/vyajena-relay.service");
    for absent in [
        "StateDirectory",
        "LogsDirectory",
        "CacheDirectory",
        "ReadWritePaths",
    ] {
        assert!(!unit.contains(absent), "vyajena-relay.service has {absent}");
    }
    assert!(unit.lines().any(|l| l == "Environment=RUST_LOG=warn"));
    assert!(unit.contains("LoadCredential=server.toml:/etc/vyajena-relay/server.toml"));
    let deploy = read("deploy/relay/deploy.sh");
    assert!(deploy.contains("Storage=volatile"));
    let sandbox = Sandbox::new().with_secrets();
    let vm = dry_run(&sandbox)
        .into_iter()
        .find(|c| c.starts_with("gcloud compute instances create"))
        .check("instance create");
    assert!(vm.contains("--no-service-account --no-scopes"), "{vm}");
}

// spec: relay/relay-secrets
#[test]
fn secrets_are_made_once_owner_only_and_never_printed() {
    let sandbox = Sandbox::new();
    let first = sandbox.run("deploy/relay/secrets.sh", &[], "");
    assert!(first.status.success(), "{}", text(&first));
    let dir = sandbox.secrets();
    assert_eq!(mode(&dir), 0o700);
    let names = [
        "token",
        "review-token",
        "noise.key",
        "noise.pub",
        "ssh_ed25519",
        "ssh_ed25519.pub",
    ];
    let mut values = Vec::new();
    for name in names {
        let path = dir.join(name);
        assert_eq!(mode(&path), 0o600, "{name}");
        values.push(std::fs::read(&path).check(name));
    }
    let token = sandbox.secret("token");
    assert_eq!(token.len(), 64);
    assert!(token.bytes().all(|b| b.is_ascii_hexdigit()));
    for key in ["noise.key", "noise.pub"] {
        assert_eq!(sandbox.secret(key).len(), 44, "{key}: base64 of 32 bytes");
    }
    let shown = text(&first);
    for secret in [
        token.as_str(),
        &sandbox.secret("noise.key"),
        &sandbox.secret("noise.pub"),
    ] {
        assert!(!shown.contains(secret), "secrets.sh printed a secret");
    }

    let second = sandbox.run("deploy/relay/secrets.sh", &[], "");
    assert!(second.status.success());
    assert!(
        text(&second).contains("nothing changed"),
        "{}",
        text(&second)
    );
    for (name, before) in names.iter().zip(values) {
        assert_eq!(
            std::fs::read(dir.join(name)).check(name),
            before,
            "{name} changed"
        );
    }

    // Never inside the repository.
    let inside = Command::new("bash")
        .arg(repo().join("deploy/relay/secrets.sh"))
        .env("RELAY_SECRETS", repo().join("target/should-not-exist"))
        .output()
        .check("secrets.sh in the repo");
    assert!(!inside.status.success());
    assert!(
        text(&inside).contains("inside the repository"),
        "{}",
        text(&inside)
    );
    let _ = std::fs::remove_dir(repo().join("target/should-not-exist"));
}

// spec: relay/relay-secrets
#[test]
fn templates_in_the_repo_hold_placeholders_not_secrets() {
    for path in [
        "deploy/relay/server.toml",
        "deploy/server/tunnel.toml",
        "deploy/server/config.toml",
        "deploy/server/vyajena-tunnel.service",
    ] {
        let text = read(path);
        assert!(text.contains('@'), "{path} has no placeholder");
        for key in ["token", "local_private_key", "remote_public_key"] {
            for line in text.lines().filter(|l| l.trim_start().starts_with(key)) {
                assert!(
                    line.contains(" = \"@"),
                    "{path}: {line} is not a placeholder"
                );
            }
        }
    }
    // Rendering refuses a secret in the wrong format instead of writing it.
    let sandbox = Sandbox::new().with_secrets();
    std::fs::write(sandbox.secrets().join("token"), "not hex\n").check("token");
    let out = sandbox.run("deploy/relay/render.sh", &["relay-server"], "");
    assert!(!out.status.success());
    assert!(out.stdout.is_empty());
}

// spec: relay/provision-and-deploy-the-relay
#[test]
fn the_dry_run_prints_every_gcloud_command_and_runs_none() {
    let sandbox = Sandbox::new().with_secrets();
    let commands = dry_run(&sandbox);
    assert!(
        sandbox.calls().is_empty(),
        "dry run called: {}",
        sandbox.calls()
    );
    let gcloud: Vec<&String> = commands
        .iter()
        .filter(|c| c.starts_with("gcloud "))
        .collect();
    // APIs, network, subnet, 4 rules, address, VM, host keys.
    assert_eq!(gcloud.len(), 10, "{gcloud:#?}");
    assert!(gcloud.iter().all(|c| c.contains("--project=vyajena")));
    // The real run refuses without a gcloud login (the fake fails).
    let out = sandbox.run("deploy/relay/create.sh", &[], "");
    assert!(!out.status.success());
    assert!(text(&out).contains("gcloud auth login"), "{}", text(&out));
    assert!(!sandbox.calls().contains("create"), "{}", sandbox.calls());

    // rathole: the pinned version from crates.io, with its own lock file.
    let build = read("deploy/relay/build.sh");
    assert!(build.contains("cargo install \"rathole@$RATHOLE_VERSION\" --locked"));
    assert_eq!(conf("RATHOLE_VERSION"), "0.5.0");
    let deploy = read("deploy/relay/deploy.sh");
    assert!(deploy.contains("--rollback"));
    assert!(deploy.contains("\"$bin.prev\""));
}

// spec: relay/relay-hardening-check
#[test]
fn the_relay_check_names_every_area() {
    let check = read("deploy/relay/check.sh");
    for name in [
        "vm type",
        "vm region",
        "disk",
        "vm service account",
        "static address",
        "dns",
        "firewall rule",
        "flow logs",
        "ssh root-login",
        "sandbox exposure",
        "rathole version",
        "listening",
        "unattended-upgrades no-reboot",
        "journal volatile",
        "warn reboot-required",
        "warn tunnel",
    ] {
        assert!(check.contains(name), "relay check.sh has no {name:?} check");
    }
}

// --- server-deployment ----------------------------------------------------------

// spec: server-deployment/reachable-through-the-relay
#[test]
fn the_server_listens_on_loopback_and_invites_name_the_relay() {
    let sandbox = Sandbox::new().with_secrets();
    let config = Config::from_toml(&sandbox.render("server-config"), Path::new("/"))
        .check("rendered deploy/server/config.toml");
    assert_eq!(
        config.listen_address.to_string(),
        format!("127.0.0.1:{}", conf("SERVER_PORT"))
    );
    // Invites name the relay's DNS name; the server itself never resolves it.
    assert_eq!(config.public_address, "vyajarelay.purplechaamba.com:443");
    assert!(!sandbox.render("server-config").contains(RELAY_IP));
    assert_eq!(
        config.admin_user_id(),
        format!("{}@purplechaamba.com", conf("ADMIN_USERNAME"))
    );
}

// spec: server-deployment/host-hardening
#[test]
fn nftables_opens_only_ssh_from_home() {
    let rules = read("deploy/server/nftables.conf");
    assert!(
        !rules.contains(&conf("SERVER_PORT")),
        "the server port is still in nftables.conf"
    );
    let accepts: Vec<&str> = rules
        .lines()
        .map(str::trim)
        .filter(|l| l.contains("tcp dport"))
        .collect();
    assert_eq!(accepts, ["ip saddr $home_v4 tcp dport 22 accept"]);
    assert!(rules.contains("type filter hook input priority filter; policy drop;"));
}

// spec: server-deployment/sandboxed-service
#[test]
fn the_server_reaches_loopback_only_and_the_tunnel_only_the_relay() {
    let server = read("deploy/server/vyajena.service");
    assert!(server.lines().any(|l| l == "IPAddressAllow=localhost"));
    assert!(server.lines().any(|l| l == "IPAddressDeny=any"));

    let sandbox = Sandbox::new().with_secrets();
    let tunnel = sandbox.render("server-tunnel-unit");
    for line in [
        "DynamicUser=yes".to_owned(),
        "LoadCredential=tunnel.toml:/etc/vyajena/tunnel.toml".to_owned(),
        "NoNewPrivileges=yes".to_owned(),
        "ProtectSystem=strict".to_owned(),
        "ProtectHome=yes".to_owned(),
        "PrivateTmp=yes".to_owned(),
        "PrivateUsers=yes".to_owned(),
        "CapabilityBoundingSet=".to_owned(),
        "AmbientCapabilities=".to_owned(),
        "RestrictAddressFamilies=AF_INET AF_INET6".to_owned(),
        "Restart=always".to_owned(),
        format!("IPAddressAllow=localhost {RELAY_IP}"),
        "IPAddressDeny=any".to_owned(),
    ] {
        assert!(
            tunnel.lines().any(|l| l == line),
            "vyajena-tunnel.service lacks {line}"
        );
    }
    assert!(!tunnel.contains("StateDirectory"));
}

// spec: server-deployment/build-for-the-server
#[test]
fn the_server_build_also_builds_rathole_for_arm64() {
    let build = read("deploy/server/build.sh");
    assert!(build.contains("\"$repo/deploy/relay/build.sh\" arm64"));
    let relay_build = read("deploy/relay/build.sh");
    assert!(relay_build.contains("arm64) arch=arm64 out=\"$repo/target/server/rathole\""));
}

// spec: server-deployment/install-and-upgrade
#[test]
fn deploy_installs_the_tunnel_with_a_root_only_token_file() {
    let deploy = read("deploy/server/deploy.sh");
    for line in [
        "install -m 0600 -o root -g root \"$staging/tunnel.toml\" /etc/vyajena/tunnel.toml",
        "install -m 0755 -o root -g root \"$staging/rathole\" /usr/local/bin/rathole",
        "\"$RENDER\" server-tunnel | server \"umask 077; cat > '$staging/tunnel.toml'\"",
        "systemctl restart vyajena-tunnel.service",
        "mv -f \"$bin\" \"$bin.prev\"",
    ] {
        assert!(deploy.contains(line), "deploy.sh lacks {line}");
    }
}

// spec: server-deployment/scripted-reset
#[test]
fn a_reset_needs_the_server_id_and_a_backup_before_anything_is_deleted() {
    let sandbox = Sandbox::new().with_secrets();

    // A wrong answer: nothing runs on the server, not even the backup.
    let out = sandbox.run(
        "deploy/server/deploy.sh",
        &["--no-build", "--reset"],
        "yes\n",
    );
    assert!(!out.status.success());
    assert!(
        text(&out).contains("not confirmed; nothing changed"),
        "{}",
        text(&out)
    );
    assert!(sandbox.calls().is_empty(), "{}", sandbox.calls());

    // The right answer, but the backup fails (the fake ssh): the deploy stops
    // before opening its own session to the server.
    let server_id = Config::from_toml(&sandbox.render("server-config"), Path::new("/"))
        .check("rendered deploy/server/config.toml")
        .server_id;
    let out = sandbox.run(
        "deploy/server/deploy.sh",
        &["--no-build", "--reset"],
        &format!("{server_id}\n"),
    );
    assert!(!out.status.success());
    assert!(
        text(&out).contains("the backup failed; nothing was deleted"),
        "{}",
        text(&out)
    );
    let calls = sandbox.calls();
    assert_eq!(calls.lines().count(), 1, "{calls}");
    assert!(
        calls.contains("sudo bash -s"),
        "only backup.sh's ssh ran: {calls}"
    );

    // The wipe lives only in the deploy script's remote install, behind reset.
    let deploy = read("deploy/server/deploy.sh");
    assert!(deploy.contains("find /var/lib/vyajena -mindepth 1 -delete"));
    assert!(deploy.contains("if [ \"$reset\" = yes ]; then\n    remote_wipe"));
    assert!(deploy.contains("kind=bootstrap-invite"));
}

// spec: server-deployment/hardening-check
#[test]
fn the_server_check_covers_the_tunnel_and_the_relay_path() {
    let check = read("deploy/server/check.sh");
    for name in [
        "tunnel-running",
        "tunnel sandbox",
        "tunnel attached",
        "nftables no server port",
        "lan-closed",
        "relay-pin",
        "listening on loopback",
        "/etc/vyajena/tunnel.toml:\"600 root\"",
        "kernel-reboot",
    ] {
        assert!(
            check.contains(name),
            "server check.sh has no {name:?} check"
        );
    }
}

// spec: server-deployment/hardening-check
#[test]
fn the_listening_checks_read_the_hosts_sockets() {
    // The listening checks match against `$listeners`; unset, every one of them
    // fails on an empty string whatever the host listens on (lost in #149).
    let check = read("deploy/server/check.sh");
    let assigned = check
        .find("listeners=\"$(ss -H -tulnp)\"")
        .expect("check.sh never reads the host's sockets into $listeners");
    let used = check
        .find("<<<\"$listeners\"")
        .expect("check.sh matches no listeners");
    assert!(assigned < used, "$listeners is read before it is set");
}

// spec: server-deployment/host-hardening
#[test]
fn loopback_neighbours_are_allowed_on_loopback_only() {
    let example = read("deploy/network.conf.example");
    assert!(
        example.contains("\nLOOPBACK_NEIGHBOURS=\n"),
        "empty by default"
    );
    assert!(read("deploy/network.sh").contains("LOOPBACK_NEIGHBOURS entry"));
    let check = read("deploy/server/check.sh");
    assert!(
        check.contains("LOOPBACK_NEIGHBOURS=%q"),
        "passed to the host"
    );
    assert!(
        check.contains(r#"nb != "" && $5 ~ /^127\.0\.0\.1:[0-9]+$/"#),
        "a neighbour is accepted on 127.0.0.1 only"
    );
}

// --- review-server -----------------------------------------------------------

// spec: server-deployment/review-admin-invite-hand-off
#[test]
fn only_the_review_server_has_the_reusable_admin_invite() {
    let sandbox = Sandbox::new().with_secrets();
    let review = Config::from_toml(&sandbox.render("server-review-config"), Path::new("/"))
        .check("rendered deploy/server/review.toml");
    let real = Config::from_toml(&sandbox.render("server-config"), Path::new("/"))
        .check("rendered deploy/server/config.toml");
    assert!(
        review.review.reusable_admin_invite,
        "the review server has it"
    );
    assert!(
        !real.review.reusable_admin_invite,
        "the real server never has it"
    );
    assert!(
        !read("deploy/server/config.toml")
            .lines()
            .any(|l| l.trim() == "[review]"),
        "config.toml must have no [review] table"
    );
    // check.sh fails if the real server ever gets one; deploy.sh saves the
    // invite to an owner-only file instead of printing it.
    assert!(read("deploy/server/check.sh").contains("real review flag"));
    let deploy = read("deploy/server/deploy.sh");
    assert!(deploy.contains("--review-invite)"));
    assert!(deploy.contains("review-admin-invite-"));
    assert!(deploy.contains("umask 077"));
}

// spec: review-server/separate-review-server
#[test]
fn the_review_server_has_its_own_ids_port_user_and_data() {
    let sandbox = Sandbox::new().with_secrets();
    let review = Config::from_toml(&sandbox.render("server-review-config"), Path::new("/"))
        .check("rendered deploy/server/review.toml");
    let real = Config::from_toml(&sandbox.render("server-config"), Path::new("/"))
        .check("rendered deploy/server/config.toml");
    assert_eq!(review.admin_user_id(), "review@review.purplechaamba.com");
    assert_eq!(
        review.listen_address.to_string(),
        format!("127.0.0.1:{}", conf("REVIEW_SERVER_PORT"))
    );
    assert_ne!(review.server_id, real.server_id);
    assert_ne!(review.listen_address, real.listen_address);
    assert_ne!(review.database_path, real.database_path);
    assert_ne!(review.key_dir, real.key_dir);
    assert!(review.key_dir.starts_with("/var/lib/vyajena-review"));

    // The unit differs from the real one only in user, config and state dir.
    let real_unit = read("deploy/server/vyajena.service");
    let review_unit = read("deploy/server/vyajena-review.service");
    for line in [
        "User=vyajena-review",
        "Group=vyajena-review",
        "StateDirectory=vyajena-review",
        "ExecStart=/usr/local/bin/vyajena-server --config /etc/vyajena/review.toml",
    ] {
        assert!(
            review_unit.lines().any(|l| l == line),
            "review unit lacks {line}"
        );
    }
    let settings = |unit: &str| -> Vec<String> {
        let own = [
            "User=",
            "Group=",
            "StateDirectory=",
            "ExecStart=",
            "Description=",
        ];
        unit.lines()
            .filter(|l| !l.starts_with('#') && l.contains('='))
            .filter(|l| !own.iter().any(|k| l.starts_with(k)))
            .map(str::to_owned)
            .collect()
    };
    assert_eq!(
        settings(&review_unit),
        settings(&real_unit),
        "same sandbox as the real server"
    );
    assert!(read("deploy/server/harden.sh").contains("--shell /usr/sbin/nologin vyajena-review"));
}

// spec: review-server/review-route-through-the-relay
#[test]
fn the_review_route_has_its_own_token_and_ports() {
    let sandbox = Sandbox::new().with_secrets();
    let server = toml(&sandbox.render("relay-server"));
    let client = toml(&sandbox.render("server-tunnel"));
    let review_token = sandbox.secret("review-token");
    assert_ne!(review_token, sandbox.secret("token"));
    assert_eq!(
        string(&server, "server.services.review.token"),
        review_token
    );
    assert_eq!(
        string(&client, "client.services.review.token"),
        review_token
    );
    assert_eq!(
        string(&server, "server.services.review.bind_addr"),
        format!("0.0.0.0:{}", conf("REVIEW_PORT"))
    );
    assert_eq!(
        string(&client, "client.services.review.local_addr"),
        format!("127.0.0.1:{}", conf("REVIEW_SERVER_PORT"))
    );
    // Review invites name the relay's DNS name and the review port.
    let review = Config::from_toml(&sandbox.render("server-review-config"), Path::new("/"))
        .check("review config");
    assert_eq!(
        review.public_address,
        format!("vyajarelay.purplechaamba.com:{}", conf("REVIEW_PORT"))
    );
}

// spec: review-server/review-reset
#[test]
fn a_review_reset_needs_the_review_id_and_never_touches_the_real_server() {
    let sandbox = Sandbox::new().with_secrets();
    let out = sandbox.run(
        "deploy/server/deploy.sh",
        &["--no-build", "--reset-review"],
        "server\n",
    );
    assert!(!out.status.success());
    assert!(
        text(&out).contains("not confirmed; nothing changed"),
        "{}",
        text(&out)
    );
    assert!(sandbox.calls().is_empty(), "{}", sandbox.calls());

    // The right id: no backup is taken; the deploy goes straight to the server
    // (the fake ssh refuses, so nothing more happens).
    let out = sandbox.run(
        "deploy/server/deploy.sh",
        &["--no-build", "--reset-review"],
        "review.purplechaamba.com\n",
    );
    assert!(!out.status.success());
    assert!(text(&out).contains("REVIEW RESET"), "{}", text(&out));
    assert!(!text(&out).contains("backing up"), "{}", text(&out));
    assert!(
        !sandbox.calls().contains("sudo bash -s"),
        "no backup: {}",
        sandbox.calls()
    );

    let deploy = read("deploy/server/deploy.sh");
    let wipe = deploy
        .split("remote_wipe_review() {")
        .nth(1)
        .and_then(|rest| rest.split("\n}\n").next())
        .check("remote_wipe_review");
    assert!(wipe.contains("find /var/lib/vyajena-review -mindepth 1 -delete"));
    assert!(
        !wipe.contains("/var/lib/vyajena "),
        "the review wipe names the real dir"
    );
    assert!(
        !wipe.contains("vyajena.service"),
        "the review wipe stops the real server"
    );
    assert!(deploy.contains("kind=review-bootstrap-invite"));
}

// spec: review-server/review-server-check
#[test]
fn the_server_check_covers_the_review_server_and_separate_pins() {
    let check = read("deploy/server/check.sh");
    for name in [
        "server_checks vyajena-review.service vyajena-review /var/lib/vyajena-review",
        "review listening on loopback",
        "review-pin",
        "pins differ",
        "lan-closed",
        "/etc/vyajena/review.toml:\"644 root\"",
    ] {
        assert!(check.contains(name), "server check.sh has no {name:?}");
    }
    let relay_check = read("deploy/relay/check.sh");
    assert!(relay_check.contains("$NAME-review INGRESS false false tcp:$REVIEW_PORT"));
}

// --- media-blobs: the blob store on the server ---------------------------------------

/// A `server.conf` that names `blob_dir` (empty for none).
fn server_conf_with(sandbox: &Sandbox, blob_dir: &str) -> PathBuf {
    let path = sandbox.dir.path().join("server.conf");
    // Quoted, so an odd value reaches the script's own checks as text.
    std::fs::write(&path, format!("BLOB_DIR='{blob_dir}'\n")).check("server.conf");
    path
}

/// `render.sh server-config` with `blob_dir` in the server's settings.
fn render_server_config(sandbox: &Sandbox, blob_dir: &str) -> Output {
    let conf = server_conf_with(sandbox, blob_dir);
    let mut command = Command::new("bash");
    command
        .arg(repo().join("deploy/relay/render.sh"))
        .arg("server-config")
        .env("RELAY_SECRETS", sandbox.secrets())
        .env("SERVER_CONF", conf)
        .env("HOME", sandbox.dir.path());
    command.output().check("render.sh")
}

/// The one function `name` out of deploy.sh, run with `args`, with fake tools
/// first on PATH that log their calls and print what `fakes` say. Returns
/// the output and the tools' calls, one per line.
fn run_deploy_function(
    name: &str,
    args: &[&str],
    fakes: &[(&str, &str)],
    env: &[(&str, &Path)],
) -> (Output, Vec<String>) {
    let dir = tempfile::tempdir().check("temp dir");
    let bin = dir.path().join("bin");
    std::fs::create_dir(&bin).check("bin");
    let log = dir.path().join("calls.log");
    for tool in ["systemctl", "findmnt", "chown", "install", "rmdir"] {
        let body = fakes
            .iter()
            .find(|(t, _)| *t == tool)
            .map_or(String::new(), |(_, body)| (*body).to_owned());
        let path = bin.join(tool);
        std::fs::write(
            &path,
            format!(
                "#!/bin/sh\necho \"{tool} $*\" >> '{}'\n{body}\n",
                log.display()
            ),
        )
        .check("fake tool");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).check("chmod");
    }
    let path = format!(
        "{}:{}",
        bin.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let mut command = Command::new("bash");
    command
        .arg("-c")
        .arg(format!(
            "eval \"$(sed -n '/^{name}() {{/,/^}}/p' \"$0\")\"; {name} \"$@\""
        ))
        .arg(repo().join("deploy/server/deploy.sh"))
        .args(args)
        .env("PATH", path);
    for (key, value) in env {
        command.env(key, value);
    }
    let out = command.output().check(name);
    let calls = std::fs::read_to_string(&log)
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect();
    (out, calls)
}

// spec: server-deployment/blob-store-deployment
#[test]
fn images_are_off_until_the_owner_names_the_drives_path() {
    // As committed: the owner's drive (mounted at /mnt/vyajena through fstab),
    // so the server's config names that folder.
    let conf = read("deploy/server/server.conf");
    assert!(
        conf.lines().any(|l| l == "BLOB_DIR=/mnt/vyajena/blobs"),
        "the committed server.conf names the owner's drive"
    );
    let sandbox = Sandbox::new().with_secrets();
    let config =
        Config::from_toml(&sandbox.render("server-config"), Path::new("/")).check("config");
    assert_eq!(
        config.blob_store,
        Some(server::runtime::config::BlobStoreConfig::Filesystem {
            path: "/mnt/vyajena/blobs".into()
        })
    );

    // With no path: no [blob_store], and the server is as before (images off).
    let out = render_server_config(&sandbox, "");
    assert!(out.status.success(), "{}", text(&out));
    let rendered = String::from_utf8(out.stdout).check("utf-8");
    let config = Config::from_toml(&rendered, Path::new("/")).check("config");
    assert_eq!(config.blob_store, None);

    // With a path: the server's config names exactly it.
    let out = render_server_config(&sandbox, "/mnt/vyajena-blobs");
    assert!(out.status.success(), "{}", text(&out));
    let rendered = String::from_utf8(out.stdout).check("utf-8");
    let config = Config::from_toml(&rendered, Path::new("/")).check("config");
    assert_eq!(
        config.blob_store,
        Some(server::runtime::config::BlobStoreConfig::Filesystem {
            path: "/mnt/vyajena-blobs".into()
        })
    );
    // The rest of the config is the same as without.
    assert_eq!(config.server_id, "purplechaamba.com");
}

// spec: server-deployment/blob-store-deployment
#[test]
fn a_blob_path_that_could_put_blobs_on_the_wrong_storage_is_refused() {
    let sandbox = Sandbox::new().with_secrets();
    for bad in [
        "blobs",                  // relative
        "/",                      // the root
        "/var/lib/vyajena/blobs", // what the backup copies and a reset wipes
        "/var/lib/vyajena",
        "/var/lib/vyajena-review/b",
        "/home/user/blobs", // the service cannot see /home
        "/root/blobs",
        "/mnt/a b",
        "/mnt/../etc",
        "/mnt/blobs/", // a trailing slash is not a plain path
        "/mnt/$(id)",
    ] {
        let out = render_server_config(&sandbox, bad);
        assert!(!out.status.success(), "{bad:?} was accepted");
        assert!(text(&out).contains("BLOB_DIR"), "{bad:?}: {}", text(&out));
    }
    for good in ["/mnt/vyajena-blobs", "/media/drive_1/vyajena", "/srv/blobs"] {
        let out = render_server_config(&sandbox, good);
        assert!(out.status.success(), "{good:?}: {}", text(&out));
    }
}

// spec: server-deployment/blob-store-deployment
#[test]
fn deploy_never_makes_the_folder_and_only_hands_over_one_on_its_own_mount() {
    let work = tempfile::tempdir().check("temp dir");
    let dropins = work.path().join("dropins");
    let blobs = work.path().join("drive");
    let env = [("VYAJENA_DROPIN_DIR", dropins.as_path())];
    let dropin = dropins.join("blob-store.conf");

    // The drive is not mounted: its path is not there. The drop-in is written
    // (the service may write the path once it is), a warning says so, and
    // nothing is created or given away.
    let (out, calls) = run_deploy_function(
        "remote_blob_store",
        &[blobs.to_str().check("path")],
        &[("install", "for last; do :; done; mkdir -p \"$last\"")],
        &env,
    );
    assert!(out.status.success(), "{}", text(&out));
    assert!(text(&out).contains("WARN blob store"), "{}", text(&out));
    assert!(!blobs.exists(), "deploy made the folder");
    assert!(!calls.iter().any(|c| c.starts_with("chown")), "{calls:?}");
    let written = std::fs::read_to_string(&dropin).check("drop-in");
    assert!(
        written
            .lines()
            .any(|l| l == format!("ReadWritePaths=-{}", blobs.display())),
        "{written}"
    );
    assert!(written.starts_with("[Service]"));

    // The path exists but is on the main storage (`findmnt` says "/"): the
    // service is not given it.
    std::fs::create_dir(&blobs).check("drive folder");
    let (out, calls) = run_deploy_function(
        "remote_blob_store",
        &[blobs.to_str().check("path")],
        &[("findmnt", "echo /")],
        &env,
    );
    assert!(out.status.success(), "{}", text(&out));
    assert!(text(&out).contains("main storage"), "{}", text(&out));
    assert!(!calls.iter().any(|c| c.starts_with("chown")), "{calls:?}");

    // On a mount of its own: it is the service's, owner-only.
    let (out, calls) = run_deploy_function(
        "remote_blob_store",
        &[blobs.to_str().check("path")],
        &[("findmnt", "echo /mnt/thumb")],
        &env,
    );
    assert!(out.status.success(), "{}", text(&out));
    assert!(
        calls.contains(&format!("chown vyajena:vyajena {}", blobs.display())),
        "{calls:?}"
    );
    assert_eq!(mode(&blobs), 0o700);

    // No path: images are off and the drop-in is gone.
    let (out, _) = run_deploy_function("remote_blob_store", &[""], &[], &env);
    assert!(out.status.success(), "{}", text(&out));
    assert!(!dropin.exists());
}

// spec: server-deployment/blob-store-deployment
// spec: server-deployment/sandboxed-service
#[test]
fn the_unit_stays_closed_and_only_the_drop_in_opens_the_blob_path() {
    // The committed unit writes nothing but its state directory...
    let unit = read("deploy/server/vyajena.service");
    assert!(unit.lines().any(|l| l == "ProtectSystem=strict"));
    assert!(unit.lines().any(|l| l == "StateDirectory=vyajena"));
    assert!(!unit.contains("ReadWritePaths"));
    assert!(
        !unit.contains("RequiresMountsFor"),
        "a missing drive must not stop the server"
    );
    // ...and deploy installs the drop-in only when a path is named, and runs
    // the function that does it, on the server, for every install.
    let deploy = read("deploy/server/deploy.sh");
    assert!(deploy.contains("remote_blob_store \"$blob_dir\""));
    assert!(deploy.contains("\"${BLOB_DIR:-}\" \\\n    \"$SERVER_PORT\""));
    assert!(deploy.contains("remote_push_keys remote_blob_store"));
    // The path is never created by deploy: the function has no mkdir.
    let function: String = deploy
        .lines()
        .skip_while(|l| !l.starts_with("remote_blob_store() {"))
        .take_while(|l| *l != "}")
        .collect::<Vec<_>>()
        .join("\n");
    assert!(!function.contains("mkdir"), "{function}");
    assert!(!function.contains("install -d -m 0700"), "{function}");
}

// spec: server-deployment/scripted-reset
#[test]
fn a_reset_deletes_the_groups_blobs_and_only_files_named_like_blobs() {
    let work = tempfile::tempdir().check("temp dir");
    let drive = work.path().join("drive");
    std::fs::create_dir(&drive).check("drive");
    let blob = "0123456789abcdef0123456789abcdef";
    for name in [
        blob,
        ".tmp-0123-ab",
        ".probe-12",
        "notes.txt",
        "0123456789abcdef",
        "0123456789abcdef0123456789abcdeX",
    ] {
        std::fs::write(drive.join(name), b"x").check(name);
    }
    std::fs::create_dir(drive.join("ab".repeat(16))).check("a folder is not a blob");

    let (out, _) = run_deploy_function("remote_wipe", &[drive.to_str().check("path")], &[], &[]);
    assert!(out.status.success(), "{}", text(&out));
    let mut left: Vec<String> = std::fs::read_dir(&drive)
        .check("read_dir")
        .map(|e| e.check("entry").file_name().to_string_lossy().into_owned())
        .collect();
    left.sort();
    assert_eq!(
        left,
        [
            "0123456789abcdef",
            "0123456789abcdef0123456789abcdeX",
            "abababababababababababababababab",
            "notes.txt"
        ],
        "only blobs and leftovers went"
    );

    // With no path (images off) or a drive that is gone, nothing is touched.
    let (out, _) = run_deploy_function("remote_wipe", &[""], &[], &[]);
    assert!(out.status.success(), "{}", text(&out));
    let (out, _) = run_deploy_function(
        "remote_wipe",
        &[work.path().join("not-mounted").to_str().check("path")],
        &[],
        &[],
    );
    assert!(out.status.success(), "{}", text(&out));
}

// spec: server-deployment/backup-to-the-mac
#[test]
fn the_backup_copies_the_database_and_keys_and_never_the_blobs() {
    let backup = read("deploy/server/backup.sh");
    let code: Vec<&str> = backup
        .lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .collect();
    let code = code.join("\n");
    // The one folder it copies from is /var/lib/vyajena, and deploy refuses a
    // blob path inside it.
    assert!(code.contains("tar -C /var/lib/vyajena -cf - \"backup/$name\" keys"));
    assert!(
        !code.contains("BLOB_DIR") && !code.contains("blob"),
        "{code}"
    );
    assert!(backup.contains("Image blobs are not backed up"));
}

// spec: server-deployment/hardening-check
#[test]
fn the_server_check_covers_the_blob_store_and_only_warns_about_an_absent_drive() {
    let check = read("deploy/server/check.sh");
    for name in [
        "blob-store off (no [blob_store] in the config)",
        "blob-store mount",
        "blob-store sandbox ReadWritePaths",
        "blob-store service can write",
        "blob-store service writes",
    ] {
        assert!(
            check.contains(name),
            "server check.sh has no {name:?} check"
        );
    }
    // An absent drive is a WARN, which never fails the check.
    assert!(check.contains("warn blob-store \"$blob_dir is not there"));
    assert!(!check.contains("fail blob-store \"$blob_dir is not there"));
    // On the main storage is a failure.
    assert!(check.contains("fail \"blob-store mount\""));
}

// --- generic-deployment: no real network details in the repository ---------------

// spec: server-deployment/deployment-details-stay-out-of-the-repository
#[test]
fn the_example_network_settings_are_complete_and_the_templates_fill_from_them() {
    let example = key_values("deploy/network.conf.example");
    for key in [
        "SERVER",
        "HOME_LAN",
        "ROUTER",
        "ADMIN_USERNAME",
        "SERVER_PORT",
        "REVIEW_SERVER_PORT",
        "EGRESS_PORT",
        "TUNNEL_PORT",
        "REVIEW_PORT",
        "SUBNET_RANGE",
        "IAP_RANGE",
    ] {
        assert!(example.contains_key(key), "the example lacks {key}");
    }
    // The host-side templates fill completely, and the values land in them.
    let sandbox = Sandbox::new().with_secrets();
    for name in [
        "harden.sh",
        "nftables.conf",
        "push.toml",
        "vyajena-egress.service",
    ] {
        let out = sandbox.run("deploy/relay/render.sh", &["server-file", name], "");
        assert!(out.status.success(), "{name}: {}", text(&out));
        let rendered = String::from_utf8(out.stdout).check("utf-8");
        assert!(!rendered.contains("@ADDRESS@") && !rendered.contains("@HOME_LAN@"));
    }
}

// spec: server-deployment/deployment-details-stay-out-of-the-repository
#[test]
fn no_real_address_or_port_of_the_deployment_is_committed() {
    let files = Command::new("git")
        .args(["ls-files"])
        .current_dir(repo())
        .output()
        .check("git ls-files");
    let files = String::from_utf8(files.stdout).check("utf-8");
    // What this deployment used before it was moved out of the repository.
    // The values are written as pieces so this file does not hold them either.
    let banned = [
        format!("192.168.{}.{}", 1, 8),
        format!("{}:a2:9e:f3:2c:55", 88),
        format!("{}{}", "vyaj", "an@"),
    ];
    for file in files.lines() {
        if file.ends_with(".lock")
            || file.contains("Runner.xcscheme")
            || file.ends_with("push/tasks.md")
        {
            continue;
        }
        let Ok(content) = std::fs::read_to_string(repo().join(file)) else {
            continue;
        };
        for needle in &banned {
            assert!(!content.contains(needle.as_str()), "{file} holds {needle}");
        }
        if file.starts_with("deploy/") && file != "deploy/network.conf.example" {
            for port in ["2333", "8443", "8444", "8445"] {
                assert!(
                    !content
                        .split(|c: char| !c.is_ascii_digit())
                        .any(|w| w == port),
                    "{file} holds the port {port}"
                );
            }
        }
    }
}

// spec: relay/provision-and-deploy-the-relay
#[test]
fn update_ports_changes_the_shared_rules_only_when_asked() {
    let sandbox = Sandbox::new().with_secrets();
    let plain = dry_run(&sandbox);
    assert!(!plain.iter().any(|c| c.contains("firewall-rules update")));
    let out = sandbox.run(
        "deploy/relay/create.sh",
        &["--dry-run", "--update-ports"],
        "",
    );
    assert!(out.status.success(), "{}", text(&out));
    let printed = String::from_utf8(out.stdout).check("utf-8");
    let updates: Vec<&str> = printed
        .lines()
        .filter(|l| l.starts_with("gcloud compute firewall-rules update"))
        .collect();
    assert_eq!(updates.len(), 2, "{printed}");
    assert!(
        updates
            .iter()
            .any(|u| u.contains(&format!("--rules=tcp:{}", conf("TUNNEL_PORT"))))
    );
    assert!(
        updates
            .iter()
            .any(|u| u.contains(&format!("--rules=tcp:{}", conf("REVIEW_PORT"))))
    );
    // The public and SSH rules are never updated.
    assert!(
        !updates
            .iter()
            .any(|u| u.contains("-public") || u.contains("-iap-ssh"))
    );
}

// spec: server-deployment/service-resource-limits
#[test]
fn both_servers_have_memory_and_task_ceilings_and_the_check_verifies_them() {
    for unit in [
        "deploy/server/vyajena.service",
        "deploy/server/vyajena-review.service",
    ] {
        let text = read(unit);
        for line in ["MemoryHigh=384M", "MemoryMax=512M", "TasksMax=256"] {
            assert!(text.lines().any(|l| l == line), "{unit} lacks {line}");
        }
    }
    // The check compares what systemd reports (bytes) for both servers.
    let check = read("deploy/server/check.sh");
    assert!(check.contains("MemoryHigh=402653184 MemoryMax=536870912 TasksMax=256"));
    assert_eq!(384 * 1024 * 1024, 402_653_184);
    assert_eq!(512 * 1024 * 1024, 536_870_912);
}

// --- host-status-display: the status screen on an attached display ----------------

/// The functions `names` out of `script`, then `call`, with fake tools first
/// on PATH. Each fake logs its arguments and then runs what `fakes` gives it
/// (nothing: it succeeds silently). Returns the output and the fakes' calls.
fn run_functions(
    script: &str,
    names: &[&str],
    call: &str,
    fakes: &[(&str, &str)],
    env: &[(&str, &Path)],
) -> (Output, Vec<String>) {
    let dir = tempfile::tempdir().check("temp dir");
    let bin = dir.path().join("bin");
    std::fs::create_dir(&bin).check("bin");
    let log = dir.path().join("calls.log");
    for tool in ["systemctl", "findmnt", "journalctl", "sleep", "stat"] {
        let body = fakes
            .iter()
            .find(|(t, _)| *t == tool)
            .map_or(String::new(), |(_, body)| (*body).to_owned());
        let path = bin.join(tool);
        std::fs::write(
            &path,
            format!(
                "#!/bin/sh\necho \"{tool} $*\" >> '{}'\n{body}\n",
                log.display()
            ),
        )
        .check("fake tool");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).check("chmod");
    }
    let path = format!(
        "{}:{}",
        bin.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let mut program = String::new();
    for name in names {
        program.push_str(&format!(
            "eval \"$(sed -n '/^{name}() {{/,/^}}/p' \"$0\")\"\n"
        ));
    }
    program.push_str(call);
    let mut command = Command::new("bash");
    command
        .arg("-c")
        .arg(program)
        .arg(repo().join(script))
        .env("PATH", path);
    for (key, value) in env {
        command.env(key, value);
    }
    let out = command.output().check(script);
    let calls = std::fs::read_to_string(&log)
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect();
    (out, calls)
}

const STATUS_OVERLAY: &str = "dtoverlay=piscreen,drm,speed=16000000,rotate=90";
const STATUS_BEGIN: &str = "# vyajena-status begin (managed by deploy.sh)";
const STATUS_END: &str = "# vyajena-status end";

/// A boot config like the host's, before any display line.
const BOOT_CONFIG: &str = "# For more options see the documentation\ndtparam=audio=on\ndtoverlay=vc4-kms-v3d\n\n[cm4]\notg_mode=1\n\n[all]\n";

/// A fake host root with the folders the status display's files go in, and
/// `boot` as its boot config.
fn status_root(boot: &str) -> tempfile::TempDir {
    let root = tempfile::tempdir().check("temp root");
    for dir in ["etc/systemd/system", "usr/local/bin", "boot/firmware"] {
        std::fs::create_dir_all(root.path().join(dir)).check(dir);
    }
    std::fs::write(root.path().join("boot/firmware/config.txt"), boot).check("config.txt");
    root
}

fn boot_config(root: &Path) -> String {
    std::fs::read_to_string(root.join("boot/firmware/config.txt")).check("config.txt")
}

/// `remote_boot_block` on `root`'s boot config with `overlay` (empty: none).
fn boot_block(root: &Path, overlay: &str) -> Output {
    let call = format!(
        "remote_boot_block '{}' '{overlay}'",
        root.join("boot/firmware/config.txt").display()
    );
    let (out, _) = run_functions(
        "deploy/server/deploy.sh",
        &["remote_boot_block"],
        &call,
        &[],
        &[],
    );
    assert!(out.status.success(), "{}", text(&out));
    out
}

/// `remote_status_display` on `root` with the committed script and unit as the
/// staged files; the blob store is on a mount of its own at `/mnt/vyajena`.
fn install_status_display(root: &Path, setting: &str) -> (Output, Vec<String>) {
    let blobs = root.join("blobs");
    std::fs::create_dir_all(&blobs).check("blobs");
    let call = format!(
        "remote_status_display '{}' '{setting}' '{}'",
        repo().join("deploy/server").display(),
        blobs.display()
    );
    run_functions(
        "deploy/server/deploy.sh",
        &["remote_boot_block", "remote_status_display"],
        &call,
        &[("findmnt", "echo /mnt/vyajena")],
        &[("VYAJENA_STATUS_ROOT", root)],
    )
}

/// One frame of the status script against a fake `/proc`, thermal file and
/// control-group tree in which exactly `up` have processes.
fn status_frame(up: &[&str], drive: Option<&str>) -> String {
    let dir = tempfile::tempdir().check("temp dir");
    let proc = dir.path().join("proc");
    std::fs::create_dir(&proc).check("proc");
    std::fs::write(proc.join("uptime"), "273600.52 1000000.00\n").check("uptime");
    std::fs::write(
        proc.join("meminfo"),
        "MemTotal:        2000000 kB\nMemFree:          100000 kB\nMemAvailable:    1500000 kB\n",
    )
    .check("meminfo");
    std::fs::write(dir.path().join("temp"), "48312\n").check("temp");
    let cgroup = dir.path().join("cgroup");
    for unit in [
        "vyajena",
        "vyajena-tunnel",
        "vyajena-egress",
        "vyajena-review",
    ] {
        // A stopped unit has no control group at all; one between a crash and
        // its restart has an empty one.
        if up.contains(&unit) || unit == "vyajena-review" {
            let unit_dir = cgroup.join(format!("{unit}.service"));
            std::fs::create_dir_all(&unit_dir).check("cgroup");
            let populated = u8::from(up.contains(&unit));
            std::fs::write(
                unit_dir.join("cgroup.events"),
                format!("populated {populated}\nfrozen 0\n"),
            )
            .check("cgroup.events");
        }
    }
    let mut command = Command::new("sh");
    command
        .arg(repo().join("deploy/server/vyajena-status"))
        .env("VYAJENA_STATUS_ONCE", "1")
        .env("VYAJENA_STATUS_PROC", &proc)
        .env("VYAJENA_STATUS_THERMAL", dir.path().join("temp"))
        .env("VYAJENA_STATUS_CGROUP", &cgroup)
        .stdin(Stdio::null());
    if let Some(drive) = drive {
        command.arg(drive);
    }
    let out = command.output().check("vyajena-status");
    assert!(out.status.success(), "{}", text(&out));
    String::from_utf8(out.stdout).check("utf-8")
}

/// The text after `label` on its line of a frame.
fn status_value(frame: &str, label: &str) -> String {
    frame
        .lines()
        .find_map(|line| line.trim_start().strip_prefix(label))
        .check(label)
        .trim()
        .to_owned()
}

// spec: server-deployment/optional-status-display
#[test]
fn the_status_screen_shows_each_service_and_the_hosts_load() {
    let all = [
        "vyajena",
        "vyajena-tunnel",
        "vyajena-egress",
        "vyajena-review",
    ];
    let frame = status_frame(&all, Some("/"));
    for label in ["server", "tunnel", "push proxy", "review"] {
        assert_eq!(status_value(&frame, label), "up", "{label}\n{frame}");
    }
    assert_eq!(status_value(&frame, "uptime"), "3d 4h 0m");
    assert_eq!(status_value(&frame, "cpu temp"), "48 C");
    assert_eq!(status_value(&frame, "memory"), "25%");
    assert!(status_value(&frame, "disk").ends_with('%'));
    assert!(status_value(&frame, "drive").ends_with('%'));
    let updated = status_value(&frame, "updated");
    assert!(
        updated.len() == 8 && updated.split(':').count() == 3,
        "the time of the last refresh: {updated:?}"
    );
    // It fits the panel's console, 40 columns by 30 rows (design D1).
    let visible = frame
        .replace("\u{1b}[?25l", "")
        .replace("\u{1b}[H\u{1b}[J", "");
    assert!(visible.lines().count() <= 30, "{frame}");
    assert!(visible.lines().all(|line| line.len() <= 40), "{frame}");

    // The tunnel stops: its line says so, the others are as before. Stopped
    // (no control group) and crashed (an empty one) both read as down.
    let frame = status_frame(&["vyajena", "vyajena-egress"], None);
    assert_eq!(status_value(&frame, "tunnel"), "DOWN");
    assert_eq!(status_value(&frame, "review"), "DOWN");
    assert_eq!(status_value(&frame, "server"), "up");
    assert_eq!(status_value(&frame, "push proxy"), "up");
    assert!(!frame.contains("drive"), "no drive line without a drive");

    // Redrawn at least every 10 seconds.
    assert!(read("deploy/server/vyajena-status").contains("  sleep 5\n"));
}

// spec: server-deployment/optional-status-display
#[test]
fn the_status_screen_is_off_unless_the_setting_names_a_display() {
    // As committed: off, for any deployment.
    let conf = read("deploy/server/server.conf");
    assert!(
        conf.lines().any(|l| l == "STATUS_DISPLAY="),
        "the committed server.conf leaves the status display off"
    );

    // An owner turns it on in their own server.conf, outside the repository,
    // which the scripts read after the committed one. An unknown value there
    // stops deploy by name, before any SSH.
    let sandbox = Sandbox::new().with_secrets();
    std::fs::write(
        sandbox.secrets().join("server.conf"),
        "STATUS_DISPLAY=hdmi
",
    )
    .check("server.conf");
    let out = sandbox.run("deploy/server/deploy.sh", &["--no-build"], "");
    assert!(!out.status.success());
    assert!(
        text(&out).contains("STATUS_DISPLAY in server.conf is 'hdmi'"),
        "{}",
        text(&out)
    );
    assert!(sandbox.calls().is_empty(), "{}", sandbox.calls());
    for script in [
        "deploy/server/deploy.sh",
        "deploy/server/check.sh",
        "deploy/relay/render.sh",
    ] {
        assert!(
            read(script).contains(". \"${RELAY_SECRETS:-$HOME/.vyajena-relay}/server.conf\""),
            "{script} does not read the owner's own server.conf"
        );
    }

    // Empty on a host that has the display: the unit, the script and the boot
    // block go, and the login prompt gets the console back.
    let root = status_root(&format!(
        "{BOOT_CONFIG}\n{STATUS_BEGIN}\n[all]\n{STATUS_OVERLAY}\n{STATUS_END}\n"
    ));
    let unit = root
        .path()
        .join("etc/systemd/system/vyajena-status.service");
    let bin = root.path().join("usr/local/bin/vyajena-status");
    std::fs::write(&unit, "[Unit]\n").check("unit");
    std::fs::write(&bin, "#!/bin/sh\n").check("bin");
    let (out, calls) = install_status_display(root.path(), "");
    assert!(out.status.success(), "{}", text(&out));
    assert!(!unit.exists() && !bin.exists());
    assert_eq!(boot_config(root.path()), BOOT_CONFIG);
    for call in [
        "systemctl disable --now --quiet vyajena-status.service",
        "systemctl unmask --quiet getty@tty1.service",
        "systemctl start getty@tty1.service",
    ] {
        assert!(calls.iter().any(|c| c == call), "no {call:?} in {calls:?}");
    }

    // Empty on a host that never had it: nothing is touched.
    let root = status_root(BOOT_CONFIG);
    let (out, calls) = install_status_display(root.path(), "");
    assert!(out.status.success(), "{}", text(&out));
    assert!(calls.is_empty(), "{calls:?}");
    assert_eq!(boot_config(root.path()), BOOT_CONFIG);
    assert!(
        !root
            .path()
            .join("boot/firmware/config.txt.vyajena-bak")
            .exists()
    );
}

// spec: server-deployment/status-display-shows-no-private-detail
#[test]
fn the_status_screen_shows_no_address_port_or_name_and_takes_no_input() {
    let frame = status_frame(&["vyajena", "vyajena-tunnel"], Some("/"));
    let visible = frame
        .replace("\u{1b}[?25l", "")
        .replace("\u{1b}[H\u{1b}[J", "");
    // Nothing on screen but the fixed labels, up/DOWN and plain figures: no
    // address (a dotted number), no user or host name, no path.
    assert!(
        !visible.contains('@') && !visible.contains('/'),
        "{visible}"
    );
    for word in visible.split_whitespace() {
        assert!(
            word.split('.').count() < 4,
            "{word:?} looks like an address\n{visible}"
        );
    }
    for name in [
        std::env::var("USER").unwrap_or_default(),
        std::env::var("HOSTNAME").unwrap_or_default(),
    ] {
        assert!(name.is_empty() || !visible.contains(&name), "{visible}");
    }

    // The script reads only /proc, the thermal file, control-group state and
    // df: never the server's data, its configs or the network.
    let script = read("deploy/server/vyajena-status");
    let code: Vec<&str> = script
        .lines()
        .filter(|line| !line.trim_start().starts_with('#'))
        .collect();
    for banned in [
        "/var/lib/vyajena",
        "/etc/vyajena",
        "hostname",
        "whoami",
        "ip addr",
        "ss -",
        "journalctl",
        "systemctl",
    ] {
        assert!(
            !code.iter().any(|line| line.contains(banned)),
            "vyajena-status uses {banned}"
        );
    }
    // No input: the unit gives it no stdin, and every `read` is from a file.
    let unit = read("deploy/server/vyajena-status.service");
    assert!(unit.lines().any(|l| l == "StandardInput=null"));
    assert!(!unit.contains("StandardInput=tty"));
    // (A `while read` loop takes its file at `done`.)
    for line in code.iter().filter(|line| line.contains("read -r")) {
        assert!(
            line.contains('<') || line.trim_start().starts_with("while read"),
            "a read from stdin: {line}"
        );
    }
    let loops = code.iter().filter(|l| l.contains("while read")).count();
    let fed = code.iter().filter(|l| l.contains("done <")).count();
    assert_eq!(loops, fed, "a read loop without a file");
}

// spec: server-deployment/status-display-sandbox
#[test]
fn the_status_unit_is_sandboxed_with_no_network_and_no_writable_path() {
    let unit = read("deploy/server/vyajena-status.service");
    for line in [
        "DynamicUser=yes",
        "NoNewPrivileges=yes",
        "ProtectSystem=strict",
        "ProtectHome=yes",
        "PrivateTmp=yes",
        "PrivateDevices=yes",
        "PrivateUsers=yes",
        "CapabilityBoundingSet=",
        "AmbientCapabilities=",
        "RestrictAddressFamilies=AF_UNIX",
        "IPAddressDeny=any",
        "DevicePolicy=closed",
        "DeviceAllow=/dev/tty1 w",
        "ProtectProc=invisible",
        "SystemCallFilter=@system-service",
        "Restart=always",
        "StandardOutput=tty",
        "TTYPath=/dev/tty1",
        "Conflicts=getty@tty1.service",
        "ExecStart=/usr/local/bin/vyajena-status @STATUS_DRIVE@",
    ] {
        assert!(unit.lines().any(|l| l == line), "the unit lacks {line:?}");
    }
    // No writable path, no address it may reach, no port, no other device.
    for banned in [
        "ReadWritePaths",
        "StateDirectory",
        "IPAddressAllow",
        "AF_INET",
        "User=",
        "/var/lib/vyajena",
    ] {
        let found = unit
            .lines()
            .filter(|line| !line.starts_with('#'))
            .any(|line| line.contains(banned) && !line.starts_with("DynamicUser="));
        assert!(!found, "the unit has {banned}");
    }
    assert_eq!(unit.matches("DeviceAllow=").count(), 1);

    // The check verifies the same on the host.
    let check = read("deploy/server/check.sh");
    for prop in [
        "DynamicUser=yes",
        "ProtectSystem=strict",
        "RestrictAddressFamilies=AF_UNIX",
        "ReadWritePaths=",
        "\"IPAddressDeny=0.0.0.0/0 ::/0\"",
        "StandardInput=null",
    ] {
        let body = check
            .split("status_display_checks() {")
            .nth(1)
            .check("status_display_checks");
        assert!(body.contains(prop), "the check lacks {prop}");
    }
}

// spec: server-deployment/status-display-install-and-check
#[test]
fn deploy_owns_one_block_of_the_boot_config_and_never_reboots() {
    // No block yet: it is appended, every other line stays, and the owner is
    // told to reboot.
    let root = status_root(BOOT_CONFIG);
    let out = boot_block(root.path(), STATUS_OVERLAY);
    let config = boot_config(root.path());
    let block = format!("{STATUS_BEGIN}\n[all]\n{STATUS_OVERLAY}\n{STATUS_END}\n");
    assert!(config.starts_with(BOOT_CONFIG), "{config}");
    assert!(config.ends_with(&block), "{config}");
    assert!(text(&out).contains("REBOOT NEEDED"), "{}", text(&out));
    let backup = root.path().join("boot/firmware/config.txt.vyajena-bak");
    assert_eq!(
        std::fs::read_to_string(&backup).check("backup"),
        BOOT_CONFIG
    );

    // Again: nothing changes and nothing is said.
    let out = boot_block(root.path(), STATUS_OVERLAY);
    assert_eq!(boot_config(root.path()), config);
    assert!(!text(&out).contains("REBOOT"), "{}", text(&out));

    // Another overlay: only the block's content changes.
    let out = boot_block(root.path(), "dtoverlay=piscreen,drm,rotate=270");
    let replaced = boot_config(root.path());
    assert!(replaced.starts_with(BOOT_CONFIG), "{replaced}");
    assert!(replaced.contains("rotate=270") && !replaced.contains(STATUS_OVERLAY));
    assert_eq!(replaced.matches(STATUS_BEGIN).count(), 1);
    assert!(text(&out).contains("REBOOT NEEDED"));

    // Removed: the file is as it was before the display.
    let out = boot_block(root.path(), "");
    assert_eq!(boot_config(root.path()), BOOT_CONFIG);
    assert!(text(&out).contains("REBOOT NEEDED"));

    // The overlay was added by hand before this change: it moves into the
    // block, appears once, and no reboot is asked for.
    let by_hand =
        format!("{BOOT_CONFIG}\n# 3.5 inch SPI LCD (ILI9486) + XPT2046 touch\n{STATUS_OVERLAY}\n");
    let root = status_root(&by_hand);
    let out = boot_block(root.path(), STATUS_OVERLAY);
    let config = boot_config(root.path());
    assert_eq!(config.matches(STATUS_OVERLAY).count(), 1, "{config}");
    assert!(config.ends_with(&block), "{config}");
    assert!(config.starts_with(BOOT_CONFIG), "{config}");
    assert!(!text(&out).contains("REBOOT"), "{}", text(&out));

    // Deploy itself never reboots or powers off the host.
    let deploy = read("deploy/server/deploy.sh");
    for banned in ["systemctl reboot", "shutdown ", "poweroff", " reboot\n"] {
        assert!(!deploy.contains(banned), "deploy.sh has {banned:?}");
    }
}

// spec: server-deployment/status-display-install-and-check
#[test]
fn deploy_installs_the_status_display_on_the_first_console() {
    let root = status_root(BOOT_CONFIG);
    let (out, calls) = install_status_display(root.path(), "piscreen");
    assert!(out.status.success(), "{}", text(&out));
    let bin = root.path().join("usr/local/bin/vyajena-status");
    assert_eq!(mode(&bin), 0o755);
    assert_eq!(
        std::fs::read_to_string(&bin).check("bin"),
        read("deploy/server/vyajena-status")
    );
    let unit_path = root
        .path()
        .join("etc/systemd/system/vyajena-status.service");
    assert_eq!(mode(&unit_path), 0o644);
    let unit = std::fs::read_to_string(&unit_path).check("unit");
    // The drive line shows the blob store's mount.
    assert!(
        unit.lines()
            .any(|l| l == "ExecStart=/usr/local/bin/vyajena-status /mnt/vyajena"),
        "{unit}"
    );
    assert!(boot_config(root.path()).contains(STATUS_OVERLAY));
    assert!(text(&out).contains("REBOOT NEEDED"), "{}", text(&out));
    // The login prompt leaves the console before the status display takes it.
    let position = |call: &str| calls.iter().position(|c| c == call).check(call);
    assert!(
        position("systemctl mask --quiet getty@tty1.service")
            < position("systemctl restart vyajena-status.service")
    );
    position("systemctl stop getty@tty1.service");
    position("systemctl enable --quiet vyajena-status.service");
    assert!(!calls.iter().any(|c| c.contains("reboot")), "{calls:?}");

    // deploy.sh stages both files and runs the step on every install.
    let deploy = read("deploy/server/deploy.sh");
    assert!(deploy.contains("\"$HERE/vyajena-status\" \"$HERE/vyajena-status.service\""));
    assert!(deploy.contains(
        "run_remote remote_status_display \"$staging\" \"${STATUS_DISPLAY:-}\" \"${BLOB_DIR:-}\""
    ));

    // An unknown display is refused on the host too.
    let (out, _) = install_status_display(root.path(), "hdmi");
    assert!(!out.status.success());
    assert!(text(&out).contains("unknown STATUS_DISPLAY 'hdmi'"));
}

/// `status_display_checks <setting>` of check.sh on `root`, with a fake
/// `systemctl` whose answers `systemctl` gives, and files that are root's.
fn status_checks(root: &Path, setting: &str, systemctl: &str) -> String {
    let call = format!(
        "ok() {{ echo \"ok   $1\"; }}; fail() {{ echo \"FAIL $1: $2\"; }}\nstatus_display_checks '{setting}'"
    );
    let stat = "[ -e \"$3\" ] || exit 1\ncase \"$3\" in */bin/*) echo '755 root' ;; *) echo '644 root' ;; esac";
    let (out, _) = run_functions(
        "deploy/server/check.sh",
        &["status_display_checks"],
        &call,
        &[("systemctl", systemctl), ("stat", stat)],
        &[("VYAJENA_STATUS_ROOT", root)],
    );
    assert!(out.status.success(), "{}", text(&out));
    text(&out)
}

/// A fake `systemctl` for a host whose status display runs as deployed:
/// `status` is the exit code of `is-active` for the status unit.
fn fake_systemctl(status: u8) -> String {
    format!(
        r#"case "$1" in
  is-enabled) exit 0 ;;
  is-active) case "$3" in getty@tty1.service) exit 3 ;; *) exit {status} ;; esac ;;
  show)
    case "$3" in
      DynamicUser | NoNewPrivileges | ProtectHome | PrivateTmp | PrivateDevices | PrivateUsers) echo yes ;;
      ProtectSystem) echo strict ;;
      RestrictAddressFamilies) echo AF_UNIX ;;
      Restart) echo always ;;
      IPAddressDeny) echo "0.0.0.0/0 ::/0" ;;
      StandardInput) echo null ;;
      TTYPath) echo /dev/tty1 ;;
      *) echo ;;
    esac ;;
esac"#
    )
}

// spec: server-deployment/status-display-install-and-check
#[test]
fn the_server_check_names_the_status_display() {
    // As deployed and running: every status-display check passes.
    let root = status_root(BOOT_CONFIG);
    let (out, _) = install_status_display(root.path(), "piscreen");
    assert!(out.status.success(), "{}", text(&out));
    let report = status_checks(root.path(), "piscreen", &fake_systemctl(0));
    assert!(!report.contains("FAIL"), "{report}");
    for name in [
        "ok   status-display running",
        "ok   status-display sandbox DynamicUser",
        "ok   status-display sandbox IPAddressDeny",
        "ok   status-display no login prompt on the first console",
        "ok   status-display boot block",
    ] {
        assert!(report.contains(name), "no {name:?} in\n{report}");
    }

    // The status service is stopped: the check fails and names it.
    let report = status_checks(root.path(), "piscreen", &fake_systemctl(3));
    assert!(
        report.contains("FAIL status-display running: vyajena-status.service is not active"),
        "{report}"
    );

    // A login prompt on its console, or a sandbox setting undone, fails too.
    let report = status_checks(
        root.path(),
        "piscreen",
        "case \"$1\" in show) echo no ;; esac",
    );
    assert!(
        report.contains("FAIL status-display login prompt"),
        "{report}"
    );
    assert!(
        report.contains("FAIL status-display sandbox DynamicUser"),
        "{report}"
    );

    // The setting is empty but the display is still on the host.
    let report = status_checks(root.path(), "", &fake_systemctl(0));
    assert!(report.contains("FAIL status-display off"), "{report}");
    assert!(
        report.contains("FAIL status-display boot config"),
        "{report}"
    );

    // Empty on a host without it passes.
    let root = status_root(BOOT_CONFIG);
    let report = status_checks(root.path(), "", &fake_systemctl(3));
    assert!(!report.contains("FAIL"), "{report}");
    assert!(report.contains("ok   status-display off"), "{report}");

    // check.sh runs the group with the setting of server.conf.
    let check = read("deploy/server/check.sh");
    assert!(check.contains("status_display_checks \"$status_display\""));
    assert!(check.contains("\"${STATUS_DISPLAY:-}\""));
}

// --- multi-server-instances: isolated server instances on one host ------------------

/// A unit's sandbox directives (not its own identity lines), as a set, for
/// comparing one unit's sandbox to another's.
fn sandbox_settings(unit: &str) -> Vec<String> {
    let own = [
        "User=",
        "Group=",
        "StateDirectory=",
        "ExecStart=",
        "Description=",
    ];
    unit.lines()
        .filter(|l| !l.starts_with('#') && l.contains('='))
        .filter(|l| !own.iter().any(|k| l.starts_with(k)))
        .map(str::to_owned)
        .collect()
}

/// `render.sh instance-config <name>` with the instance's values in the
/// environment, as provision.sh sets them.
fn render_instance(
    sandbox: &Sandbox,
    name: &str,
    server_id: &str,
    admin: &str,
    loopback: &str,
    public: &str,
) -> Output {
    Command::new("bash")
        .arg(repo().join("deploy/relay/render.sh"))
        .arg("instance-config")
        .arg(name)
        .env("RELAY_SECRETS", sandbox.secrets())
        .env("HOME", sandbox.dir.path())
        .env("INSTANCE_SERVER_ID", server_id)
        .env("INSTANCE_ADMIN", admin)
        .env("INSTANCE_LOOPBACK_PORT", loopback)
        .env("INSTANCE_PUBLIC_PORT", public)
        .output()
        .check("render.sh instance-config")
}

/// Sources `deploy/network.sh` with a given `INSTANCES` line in a temp
/// network.conf and prints each parsed row, or fails with the parser's message.
fn parse_instances(instances: &str) -> Output {
    let dir = tempfile::tempdir().check("temp dir");
    let secrets = dir.path().join("secrets");
    std::fs::create_dir(&secrets).check("secrets");
    std::fs::set_permissions(&secrets, std::fs::Permissions::from_mode(0o700)).check("chmod");
    let conf = read("deploy/network.conf.example")
        .lines()
        .map(|l| {
            if l.starts_with("INSTANCES=") {
                format!("INSTANCES=\"{instances}\"")
            } else {
                l.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    std::fs::write(secrets.join("network.conf"), conf).check("network.conf");
    Command::new("bash")
        .arg("-c")
        .arg(". \"$0\"; for i in \"${!INSTANCE_NAMES[@]}\"; do echo \"${INSTANCE_NAMES[$i]} ${INSTANCE_LOOPBACKS[$i]} ${INSTANCE_PUBLICS[$i]}\"; done")
        .arg(repo().join("deploy/network.sh"))
        .env("RELAY_SECRETS", &secrets)
        .env("SERVER", "nobody@192.0.2.1")
        .output()
        .check("network.sh")
}

// spec: server-instances/instance-systemd-template
#[test]
fn the_instance_template_parameterises_by_name_with_the_real_servers_sandbox() {
    let template = read("deploy/server/vyajena@.service");
    for line in [
        "User=vyajena-%i",
        "Group=vyajena-%i",
        "StateDirectory=vyajena-%i",
        "ExecStart=/usr/local/bin/vyajena-server --config /etc/vyajena/%i/config.toml",
        "WantedBy=multi-user.target",
    ] {
        assert!(template.lines().any(|l| l == line), "template lacks {line}");
    }
    // Design D3: one source of sandbox truth — identical to the real server's.
    let real = read("deploy/server/vyajena.service");
    assert_eq!(
        sandbox_settings(&template),
        sandbox_settings(&real),
        "the template must carry the real server's sandbox"
    );
    // A new instance is never a review server and does not push by default: no
    // non-comment line carries --push or a [review] table.
    for line in template
        .lines()
        .filter(|l| !l.trim_start().starts_with('#'))
    {
        assert!(
            !line.contains("--push"),
            "the template bakes in --push: {line}"
        );
        assert!(
            line.trim() != "[review]",
            "the template has a [review] table"
        );
    }
}

// spec: server-instances/independent-server-instances
#[test]
fn a_provisioned_instances_config_is_its_own_id_data_keys_and_loopback_port() {
    let sandbox = Sandbox::new().with_secrets();
    let out = render_instance(
        &sandbox,
        "friend",
        "friend.example.com",
        "pat",
        "40104",
        "40204",
    );
    assert!(out.status.success(), "{}", text(&out));
    let rendered = String::from_utf8(out.stdout).check("utf-8");
    let config = Config::from_toml(&rendered, Path::new("/")).check("instance config");
    assert_eq!(config.server_id, "friend.example.com");
    assert_eq!(config.admin_user_id(), "pat@friend.example.com");
    assert_eq!(config.listen_address.to_string(), "127.0.0.1:40104");
    assert_eq!(config.public_address, "vyajarelay.purplechaamba.com:40204");
    assert!(
        config
            .database_path
            .to_string_lossy()
            .ends_with("/var/lib/vyajena-friend/server.sqlite")
    );
    assert!(
        config
            .key_dir
            .to_string_lossy()
            .ends_with("/var/lib/vyajena-friend/keys")
    );
    // Isolated from the real server: different id, data and keys.
    let real =
        Config::from_toml(&sandbox.render("server-config"), Path::new("/")).check("real config");
    assert_ne!(config.server_id, real.server_id);
    assert_ne!(config.database_path, real.database_path);
    assert_ne!(config.key_dir, real.key_dir);
    // A new instance is never a review server.
    assert!(!config.review.reusable_admin_invite);
    assert!(!rendered.lines().any(|l| l.trim() == "[review]"));
}

// spec: server-runtime/configuration
#[test]
fn the_instance_template_carries_an_optional_display_name() {
    let template = read("deploy/server/instance.toml");
    assert!(
        template.lines().any(|l| l == "# display_name = \"Family\""),
        "the template lacks the commented display_name line"
    );
    let sandbox = Sandbox::new().with_secrets();
    let unset = render_instance(
        &sandbox,
        "friend",
        "friend.example.com",
        "pat",
        "40104",
        "40204",
    );
    assert!(unset.status.success(), "{}", text(&unset));
    let rendered = String::from_utf8(unset.stdout).check("utf-8");
    let config = Config::from_toml(&rendered, Path::new("/")).check("instance config");
    assert_eq!(config.display_name, None);

    let render_named = |display_name: &str| {
        Command::new("bash")
            .arg(repo().join("deploy/relay/render.sh"))
            .arg("instance-config")
            .arg("friend")
            .env("RELAY_SECRETS", sandbox.secrets())
            .env("HOME", sandbox.dir.path())
            .env("INSTANCE_SERVER_ID", "friend.example.com")
            .env("INSTANCE_ADMIN", "pat")
            .env("INSTANCE_LOOPBACK_PORT", "40104")
            .env("INSTANCE_PUBLIC_PORT", "40204")
            .env("INSTANCE_DISPLAY_NAME", display_name)
            .output()
            .check("render.sh instance-config")
    };
    let named = render_named("Book club");
    assert!(named.status.success(), "{}", text(&named));
    let rendered = String::from_utf8(named.stdout).check("utf-8");
    let config = Config::from_toml(&rendered, Path::new("/")).check("instance config");
    assert_eq!(config.display_name.as_deref(), Some("Book club"));
    for bad in ["a\"b", &"x".repeat(41)] {
        let out = render_named(bad);
        assert!(!out.status.success(), "{bad:?} accepted");
        assert!(
            text(&out).contains("INSTANCE_DISPLAY_NAME"),
            "{}",
            text(&out)
        );
    }
}

// spec: server-instances/independent-server-instances
#[test]
fn render_instance_config_refuses_a_bad_name_id_or_admin() {
    let sandbox = Sandbox::new().with_secrets();
    // A name that is not a lowercase slug.
    let out = render_instance(
        &sandbox,
        "Bad",
        "friend.example.com",
        "pat",
        "40104",
        "40204",
    );
    assert!(!out.status.success());
    assert!(text(&out).contains("is not lowercase"), "{}", text(&out));
    // A server_id that is not a DNS name.
    let out = render_instance(&sandbox, "friend", "Not A Domain", "pat", "40104", "40204");
    assert!(!out.status.success());
    assert!(text(&out).contains("is not a DNS name"), "{}", text(&out));
    // An admin that is not a plain username.
    let out = render_instance(
        &sandbox,
        "friend",
        "friend.example.com",
        "a b",
        "40104",
        "40204",
    );
    assert!(!out.status.success());
    assert!(text(&out).contains("plain username"), "{}", text(&out));
}

// spec: server-instances/host-only-provisioning-is-the-sole-authority
#[test]
fn provisioning_is_host_only_and_refuses_bad_names_reserved_names_and_review() {
    let sandbox = Sandbox::new().with_secrets();
    // Needs a name and a server_id.
    let out = sandbox.run("deploy/server/provision.sh", &["friend"], "");
    assert!(!out.status.success());
    assert!(text(&out).contains("usage:"), "{}", text(&out));
    // A bad instance name.
    let out = sandbox.run(
        "deploy/server/provision.sh",
        &["Bad_Name", "friend.example.com"],
        "",
    );
    assert!(!out.status.success());
    assert!(text(&out).contains("is not lowercase"), "{}", text(&out));
    // Reserved names clash with the tunnel, egress and review services.
    for name in ["review", "tunnel", "egress", "status"] {
        let out = sandbox.run("deploy/server/provision.sh", &[name, "x.example.com"], "");
        assert!(!out.status.success(), "{name} accepted");
        assert!(text(&out).contains("reserved"), "{name}: {}", text(&out));
    }
    // A server_id that is not a DNS name.
    let out = sandbox.run(
        "deploy/server/provision.sh",
        &["friend", "Not A Domain"],
        "",
    );
    assert!(!out.status.success());
    assert!(text(&out).contains("not a DNS name"), "{}", text(&out));
    // None of these validation failures reached the server.
    assert!(
        sandbox.calls().is_empty(),
        "provisioning validation hit the server: {}",
        sandbox.calls()
    );
    // Host access is the only authority: no network/API/RPC path, and a new
    // instance is never a review server.
    let provision = read("deploy/server/provision.sh");
    assert!(provision.contains("no network, API or RPC path"));
    assert!(provision.contains("never a review server"));
    assert!(provision.contains("getent passwd"));
    assert!(provision.contains("install -d -m 0700 -o \"$user\" -g \"$user\" \"$dir\""));
}

// spec: server-instances/one-box-is-one-host-trust-domain
#[test]
fn the_host_trust_domain_boundary_is_documented() {
    let provision = read("deploy/server/provision.sh");
    assert!(provision.contains("one host trust domain"));
    assert!(provision.contains("trust the host"));
    // The spec states the host sees metadata but cannot read message content.
    let spec = read("openspec/specs/server-instances/spec.md");
    assert!(spec.contains("message content"));
}

// spec: server-instances/independent-server-instances
#[test]
fn the_instance_table_parses_and_rejects_clashes_and_bad_rows() {
    // Two valid rows parse into the three parallel arrays.
    let out = parse_instances("friend:40104:40204 ref:40105:40205");
    assert!(out.status.success(), "{}", text(&out));
    let rows = String::from_utf8(out.stdout).check("utf-8");
    assert!(rows.contains("friend 40104 40204"), "{rows}");
    assert!(rows.contains("ref 40105 40205"), "{rows}");
    // A port that clashes with a fixed port (SERVER_PORT=40101).
    let out = parse_instances("friend:40104:40101");
    assert!(!out.status.success());
    assert!(text(&out).contains("clashes"), "{}", text(&out));
    // A port shared between two instances.
    let out = parse_instances("friend:40104:40204 ref:40104:40205");
    assert!(!out.status.success());
    assert!(text(&out).contains("clashes"), "{}", text(&out));
    // A name listed twice.
    let out = parse_instances("friend:40104:40204 friend:40106:40206");
    assert!(!out.status.success());
    assert!(text(&out).contains("listed twice"), "{}", text(&out));
    // A name that is not a lowercase slug, and a reserved name.
    let out = parse_instances("Bad:40104:40204");
    assert!(!out.status.success());
    assert!(text(&out).contains("not lowercase"), "{}", text(&out));
    let out = parse_instances("review:40104:40204");
    assert!(!out.status.success());
    assert!(text(&out).contains("reserved"), "{}", text(&out));
    // A malformed row.
    let out = parse_instances("friend:40104");
    assert!(!out.status.success());
    assert!(
        text(&out).contains("not name:loopback_port:relay_port"),
        "{}",
        text(&out)
    );
}

// spec: server-deployment/install-and-upgrade
#[test]
fn deploy_installs_the_instance_template_and_restarts_each_instance() {
    let deploy = read("deploy/server/deploy.sh");
    assert!(deploy.contains(
        "install -m 0644 -o root -g root \"$staging/vyajena@.service\" /etc/systemd/system/vyajena@.service"
    ));
    assert!(deploy.contains("for row in $instances; do"));
    assert!(deploy.contains("systemctl restart \"vyajena@$name.service\""));
    assert!(deploy.contains("\"$HERE/vyajena@.service\""));
    // The instance list, built from the network.conf arrays, is passed after
    // the ports, then the rotation authority to install.
    assert!(deploy.contains("\"$EGRESS_PORT\" \"$instances\" \"$authority\" | divert_invite"));
    // The legacy real and review install path is untouched (additive).
    assert!(deploy.contains("install -m 0644 -o root -g root \"$staging/vyajena.service\" /etc/systemd/system/vyajena.service"));
}

// spec: server-deployment/hardening-check
// spec: server-deployment/sandboxed-service
#[test]
fn the_server_check_loops_over_every_configured_instance() {
    let check = read("deploy/server/check.sh");
    for needle in [
        "remote_checks %q %q %q %q",
        "for irow in $instances; do",
        "server_checks \"vyajena@$iname.service\" \"vyajena-$iname\" \"/var/lib/vyajena-$iname\" \"$others\" \"$iname \"",
        "${irow%%:*} listening on loopback",
        "lan-closed: $HOST:$port (${INSTANCE_NAMES[$i]})",
        "FAIL instance keys: these present the same TLS key",
        "$iname review flag",
        "/etc/vyajena/$iname/config.toml",
    ] {
        assert!(check.contains(needle), "check.sh lacks {needle:?}");
    }
    // network.sh exposes the three parallel instance arrays the loops read.
    let net = read("deploy/network.sh");
    for arr in ["INSTANCE_NAMES", "INSTANCE_LOOPBACKS", "INSTANCE_PUBLICS"] {
        assert!(net.contains(arr), "network.sh lacks {arr}");
    }
    // The example network settings carry the (empty) instance table.
    assert!(read("deploy/network.conf.example").contains("INSTANCES="));
}

// --- TLS key rotation (change tls-key-rotation) ---------------------------------

/// Marks the sandbox's rotation key as backed up, as `rotation-key verify`
/// does on a match.
fn verify_rotation_key(sandbox: &Sandbox) {
    let line = sandbox.secret("tls-rotation.key");
    let out = sandbox.run(
        "deploy/relay/secrets.sh",
        &["rotation-key", "verify"],
        &format!("{line}\n"),
    );
    assert!(out.status.success(), "{}", text(&out));
}

/// Runs `body` in bash after loading every function of deploy.sh (sourced,
/// it does not run `main`), with the sandbox's settings and the server
/// binary standing in for the Mac's `cargo run -p server`.
fn run_deploy_sourced(sandbox: &Sandbox, body: &str) -> Output {
    let script = repo().join("deploy/server/deploy.sh");
    let path = format!(
        "{}:{}",
        sandbox.dir.path().join("bin").display(),
        std::env::var("PATH").unwrap_or_default()
    );
    Command::new("bash")
        .arg("-c")
        .arg(format!("source \"$1\"\nset +e\n{body}"))
        .arg("deploy-test")
        .arg(&script)
        .env("PATH", path)
        .env("HOME", sandbox.dir.path())
        .env("RELAY_SECRETS", sandbox.secrets())
        .env("BACKUP_ROOT", sandbox.dir.path().join("backups"))
        .env("SERVER", "nobody@192.0.2.1")
        .env("LOCAL_SERVER_BIN", env!("CARGO_BIN_EXE_server"))
        .env("SANDBOX", sandbox.dir.path())
        .output()
        .check("deploy.sh functions")
}

// spec: server-deployment/rotation-authority-key
#[test]
fn the_rotation_key_is_made_once_owner_only_and_never_printed() {
    let sandbox = Sandbox::new();
    let first = sandbox.run("deploy/relay/secrets.sh", &[], "");
    assert!(first.status.success(), "{}", text(&first));
    let path = sandbox.secrets().join("tls-rotation.key");
    assert_eq!(mode(&path), 0o600);
    let line = sandbox.secret("tls-rotation.key");
    let key = server::runtime::rotation::AuthorityKey::from_line(&line).check("key line");
    assert!(
        !text(&first).contains(&line[24..]),
        "secrets.sh printed the key"
    );
    assert!(
        text(&first).contains("rotation-key verify"),
        "{}",
        text(&first)
    );

    let second = sandbox.run("deploy/relay/secrets.sh", &[], "");
    assert!(second.status.success());
    assert_eq!(sandbox.secret("tls-rotation.key"), line, "made only once");

    // `show` writes to a terminal only: into a pipe it refuses.
    let shown = sandbox.run("deploy/relay/secrets.sh", &["rotation-key", "show"], "");
    assert!(!shown.status.success());
    assert!(!text(&shown).contains(&line[24..]));

    // A wrong copy: said so, nothing recorded.
    let marker = sandbox.secrets().join("tls-rotation.key.verified");
    let wrong = sandbox.run(
        "deploy/relay/secrets.sh",
        &["rotation-key", "verify"],
        "vyajena-rotation-key-v1:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA\n",
    );
    assert!(!wrong.status.success());
    assert!(text(&wrong).contains("does not match"), "{}", text(&wrong));
    assert!(!marker.exists());

    // The right copy: recorded, and the pasted line is never echoed.
    let right = sandbox.run(
        "deploy/relay/secrets.sh",
        &["rotation-key", "verify"],
        &format!("{line}\n"),
    );
    assert!(right.status.success(), "{}", text(&right));
    assert!(!text(&right).contains(&line[24..]));
    assert_eq!(mode(&marker), 0o600);

    // A lost Mac: the line from the password manager restores the key.
    std::fs::remove_file(&path).check("lose the key");
    std::fs::remove_file(&marker).check("lose the marker");
    let restored = sandbox.run(
        "deploy/relay/secrets.sh",
        &["rotation-key", "restore"],
        &format!("{line}\n"),
    );
    assert!(restored.status.success(), "{}", text(&restored));
    assert_eq!(mode(&path), 0o600);
    let back =
        server::runtime::rotation::AuthorityKey::from_line(&sandbox.secret("tls-rotation.key"))
            .check("restored key");
    assert_eq!(
        back.public(),
        key.public(),
        "statements it signs verify as before"
    );
    let bad = sandbox.run(
        "deploy/relay/secrets.sh",
        &["rotation-key", "restore"],
        "not a key\n",
    );
    assert!(!bad.status.success(), "a key is already there");
}

// spec: server-deployment/rotation-authority-key
#[test]
fn deploy_installs_the_authority_only_once_the_backup_is_verified() {
    let sandbox = Sandbox::new().with_secrets();
    let unverified = run_deploy_sourced(&sandbox, "authority_to_install");
    assert!(unverified.stdout.is_empty(), "{}", text(&unverified));
    assert!(
        text(&unverified).contains("backup must be verified first"),
        "{}",
        text(&unverified)
    );

    verify_rotation_key(&sandbox);
    let verified = run_deploy_sourced(&sandbox, "authority_to_install");
    let public =
        server::runtime::rotation::AuthorityKey::from_line(&sandbox.secret("tls-rotation.key"))
            .check("key")
            .public();
    assert_eq!(
        String::from_utf8_lossy(&verified.stdout).trim(),
        server::runtime::server_keys::hex(&public)
    );

    // On the server: the public half goes in once; another one is left alone.
    let keys = sandbox.dir.path().join("keys");
    std::fs::create_dir(&keys).check("keys");
    let hex = server::runtime::server_keys::hex(&public);
    let install = |value: &str| {
        run_deploy_sourced(
            &sandbox,
            &format!("VYAJENA_KEY_DIR=\"$SANDBOX/keys\" remote_rotation_authority {value}"),
        )
    };
    assert!(install(&hex).status.success());
    let file = keys.join("tls_rotation_authority.pub");
    assert_eq!(std::fs::read_to_string(&file).check("pub").trim(), hex);
    assert_eq!(mode(&file), 0o600);
    let other = install(&"ab".repeat(32));
    assert!(text(&other).contains("left alone"), "{}", text(&other));
    assert_eq!(std::fs::read_to_string(&file).check("pub").trim(), hex);
    // The private half never leaves the Mac: nothing in the key folder holds it.
    let line = sandbox.secret("tls-rotation.key");
    assert!(
        !std::fs::read_to_string(&file)
            .check("pub")
            .contains(&line[24..])
    );
}

// spec: server-deployment/rotation-authority-key
#[tokio::test(flavor = "multi_thread")]
async fn the_check_reads_the_authority_from_the_presented_certificate() {
    let mut server = crate::support::harness::TestServer::start().await;
    let owner = server::runtime::rotation::AuthorityKey::from_seed([3; 32]);
    std::fs::write(
        server
            .state
            .config
            .key_dir
            .join(server::runtime::server_keys::ROTATION_AUTHORITY_FILE),
        server::runtime::server_keys::hex(&owner.public()),
    )
    .check("authority");
    server.restart().await;
    let carries = |public: [u8; 32]| {
        Command::new("bash")
            .arg("-c")
            .arg("source \"$0\"; cert_carries_authority \"$1\" \"$2\"")
            .arg(repo().join("deploy/server/rotation.sh"))
            .arg(server.addr.to_string())
            .arg(server::runtime::server_keys::hex(&public))
            .status()
            .check("cert_carries_authority")
            .success()
    };
    assert!(carries(owner.public()));
    assert!(!carries([0xAB; 32]));
    let check = read("deploy/server/check.sh");
    assert!(check.contains("rotation_authority_check"));
    assert!(check.contains("FAIL rotation-authority"));
}

/// A sandbox whose fake server runs the rotation commands on a local key
/// folder with the real binary; the users in `not_ready` have a device that
/// has not learned the authority.
fn rotation_sandbox(not_ready: &[&str]) -> (Sandbox, PathBuf) {
    let sandbox = Sandbox::new().with_secrets();
    verify_rotation_key(&sandbox);
    let home = sandbox.dir.path().join("host");
    std::fs::create_dir(&home).check("host");
    std::fs::write(home.join("server.toml"), crate::support::config_text()).check("config");
    let key_dir = home.join("keys");
    server::runtime::ServerKeys::load_or_create(&key_dir).check("keys");
    let public =
        server::runtime::rotation::AuthorityKey::from_line(&sandbox.secret("tls-rotation.key"))
            .check("key")
            .public();
    std::fs::write(
        key_dir.join(server::runtime::server_keys::ROTATION_AUTHORITY_FILE),
        server::runtime::server_keys::hex(&public),
    )
    .check("authority");
    std::fs::write(home.join("not-ready"), not_ready.join("\n")).check("not ready");
    (sandbox, key_dir)
}

/// The fakes for `rotate_tls`: the server answers status from the not-ready
/// list (as `rotate-tls status` does, honouring --strand) and runs prepare and
/// commit with the real binary; the relay presents what was prepared.
const ROTATION_FAKES: &str = r#"
calls="$SANDBOX/calls.log"
open_session() { :; }
run_backup() { echo backup >>"$calls"; }
run_remote() { echo "run_remote $*" >>"$calls"; }
real_server_id() { echo chat; }
relay_pin() { sed -n 's/^spki_sha256=//p' "$SANDBOX/host/prepared"; }
server() {
  echo "server $*" >>"$calls"
  local cfg="$SANDBOX/host/server.toml" strand="" bad=0 user
  case "$*" in
    *"rotate-tls status"*)
      local all="$*"
      case "$all" in *--strand*) strand="${all##*--strand }" ;; esac
      while IFS= read -r user || [ -n "$user" ]; do
        [ -n "$user" ] || continue
        if [[ ",$strand," == *",$user,"* ]]; then
          echo "stranded (needs a new invite): device 01 of $user"
        else
          echo "not ready: device 01 of $user"
          bad=1
        fi
      done <"$SANDBOX/host/not-ready"
      echo "ready: device 02 of alice@chat"
      return "$bad"
      ;;
    *"rotate-tls prepare"*)
      "$LOCAL_SERVER_BIN" rotate-tls prepare --config "$cfg" | tee "$SANDBOX/host/prepared"
      ;;
    *"rotate-tls commit"*)
      "$LOCAL_SERVER_BIN" rotate-tls commit --config "$cfg" "${@: -1}"
      ;;
  esac
}
"#;

fn rotate(sandbox: &Sandbox, strand: &str) -> Output {
    run_deploy_sourced(
        sandbox,
        &format!("{ROTATION_FAKES}\n(rotate_tls '{strand}')"),
    )
}

// spec: server-deployment/scripted-tls-key-rotation
#[test]
fn a_rotation_backs_up_first_and_stops_when_the_backup_fails() {
    let sandbox = Sandbox::new().with_secrets();
    verify_rotation_key(&sandbox);
    // The fake ssh fails, so backup.sh fails: nothing else is called.
    let out = sandbox.run("deploy/server/deploy.sh", &["--rotate-tls"], "");
    assert!(!out.status.success());
    assert!(
        text(&out).contains("the backup failed; nothing on the server was changed"),
        "{}",
        text(&out)
    );
    let calls = sandbox.calls();
    assert_eq!(
        calls.lines().count(),
        1,
        "only backup.sh's ssh ran: {calls}"
    );

    // Without a verified backup of the authority nothing starts at all.
    let unverified = Sandbox::new().with_secrets();
    let out = unverified.run("deploy/server/deploy.sh", &["--rotate-tls"], "");
    assert!(!out.status.success());
    assert!(text(&out).contains("not verified"), "{}", text(&out));
    assert!(unverified.calls().is_empty());
}

// spec: server-deployment/scripted-tls-key-rotation
#[test]
fn a_rotation_swaps_the_key_when_every_device_is_ready() {
    let (sandbox, key_dir) = rotation_sandbox(&[]);
    let before = server::runtime::ServerKeys::load_or_create(&key_dir)
        .check("keys")
        .tls_spki_sha256();
    let out = rotate(&sandbox, "");
    assert!(out.status.success(), "{}", text(&out));
    let after = server::runtime::ServerKeys::load_or_create(&key_dir).check("keys");
    assert_ne!(after.tls_spki_sha256(), before);
    assert_eq!(after.rotation().check("rotation").last_seq(), 1);
    let calls = sandbox.calls();
    let order: Vec<&str> = [
        "backup",
        "rotate-tls status",
        "rotate-tls prepare",
        "rotate-tls commit",
        "systemctl restart vyajena.service",
    ]
    .into_iter()
    .collect();
    let mut at = 0;
    for step in order {
        let found = calls[at..]
            .find(step)
            .unwrap_or_else(|| panic!("{step} after {at}: {calls}"));
        at += found;
    }
    assert!(
        text(&out).contains("the relay presents the new key"),
        "{}",
        text(&out)
    );
}

// spec: server-deployment/scripted-tls-key-rotation
#[test]
fn a_device_that_is_not_ready_stops_the_rotation_unless_its_user_is_named() {
    let (sandbox, key_dir) = rotation_sandbox(&["dave@chat", "erin@chat"]);
    let before = server::runtime::ServerKeys::load_or_create(&key_dir)
        .check("keys")
        .tls_spki_sha256();
    let unchanged = || {
        server::runtime::ServerKeys::load_or_create(&key_dir)
            .check("keys")
            .tls_spki_sha256()
            == before
    };

    let out = rotate(&sandbox, "");
    assert!(!out.status.success());
    assert!(
        text(&out).contains("not ready: device 01 of dave@chat"),
        "{}",
        text(&out)
    );
    assert!(!sandbox.calls().contains("prepare"));
    assert!(unchanged());

    // Only Dave named: Erin's phone still stops it.
    let out = rotate(&sandbox, "dave@chat");
    assert!(!out.status.success());
    assert!(
        text(&out).contains("not ready: device 01 of erin@chat"),
        "{}",
        text(&out)
    );
    assert!(unchanged());

    // Both named: the rotation goes ahead and names both phones.
    let out = rotate(&sandbox, "dave@chat,erin@chat");
    assert!(out.status.success(), "{}", text(&out));
    let shown = text(&out);
    assert!(
        shown.contains("stranded (needs a new invite): device 01 of dave@chat"),
        "{shown}"
    );
    assert!(
        shown.contains("stranded (needs a new invite): device 01 of erin@chat"),
        "{shown}"
    );
    assert!(!unchanged());
}
