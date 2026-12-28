//! server-runtime: Configuration.

use std::net::{SocketAddr, TcpStream, UdpSocket};
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use crate::support::Check;
use crate::support::binary::{Home, admin_on, logged};
use server::runtime::config::BlobStoreConfig;
use server::runtime::{Config, ConfigError};

fn parse(text: &str) -> Result<Config, ConfigError> {
    Config::from_toml(text, Path::new("/srv/server"))
}

/// The test config with one line removed or replaced.
fn without(field: &str) -> String {
    crate::support::config_text()
        .lines()
        .filter(|line| !line.starts_with(&format!("{field} ")))
        .collect::<Vec<_>>()
        .join("\n")
}

fn with(field: &str, value: &str) -> String {
    format!("{}\n{field} = {value}\n", without(field))
}

// spec: server-runtime/configuration
#[test]
fn reads_every_setting() {
    let config = match parse(&crate::support::config_text()) {
        Ok(config) => config,
        Err(error) => panic!("valid config refused: {error}"),
    };
    assert_eq!(config.server_id, "chat");
    assert_eq!(config.admin_username, "akira");
    assert_eq!(config.admin_user_id(), "akira@chat");
    assert_eq!(config.listen_address.to_string(), "127.0.0.1:0");
    assert_eq!(config.public_address, "relay.example:443");
    // Relative paths are resolved from the config file's folder.
    assert_eq!(config.database_path, Path::new("/srv/server/server.sqlite"));
    assert_eq!(config.key_dir, Path::new("/srv/server/keys"));
}

// spec: server-runtime/configuration
#[test]
fn missing_admin_username_names_the_field() {
    let error = parse(&without("admin_username")).err();
    assert!(
        matches!(
            error,
            Some(ConfigError::Missing {
                field: "admin_username"
            })
        ),
        "{error:?}"
    );
    let message = error.map(|e| e.to_string()).unwrap_or_default();
    assert!(message.contains("admin_username"), "{message}");
}

// spec: server-runtime/configuration
#[test]
fn every_required_field_is_named_when_missing() {
    for field in [
        "server_id",
        "admin_username",
        "listen_address",
        "database_path",
        "key_dir",
    ] {
        let error = parse(&without(field)).err();
        assert_eq!(error.as_ref().and_then(ConfigError::field), Some(field));
        assert!(
            matches!(error, Some(ConfigError::Missing { .. })),
            "{field}"
        );
    }
}

// spec: server-runtime/configuration
#[test]
fn public_address_defaults_to_the_listen_address() {
    let text = without("public_address");
    let config = parse(&text).ok();
    assert_eq!(
        config.map(|c| c.public_address),
        Some("127.0.0.1:0".to_owned())
    );
}

// spec: server-runtime/configuration
#[test]
fn invalid_values_name_their_field() {
    let cases = [
        ("listen_address", r#""localhost""#),
        ("listen_address", r#""127.0.0.1""#),
        ("listen_address", "8443"),
        ("public_address", r#""relay.example""#),
        ("public_address", r#""relay.example:99999""#),
        ("public_address", r#"":443""#),
        ("admin_username", r#""akira@chat""#),
        ("admin_username", r#""ak hil""#),
        ("admin_username", r#""""#),
        ("server_id", r#""server@home""#),
        ("server_id", "42"),
        ("database_path", r#""   ""#),
        ("key_dir", "true"),
    ];
    for (field, value) in cases {
        let error = parse(&with(field, value)).err();
        assert!(
            matches!(&error, Some(ConfigError::Invalid { field: f, .. }) if *f == field),
            "{field} = {value}: {error:?}"
        );
    }
}

// spec: server-runtime/configuration
#[test]
fn unknown_fields_are_refused_by_name() {
    let error = parse(&format!(
        "{}\nadmin_user = \"akira\"\n",
        crate::support::config_text()
    ))
    .err();
    assert_eq!(
        error.as_ref().and_then(ConfigError::field),
        Some("admin_user")
    );
    assert!(matches!(error, Some(ConfigError::Unknown { .. })));
}

// spec: video-messages/config-driven-limit
#[test]
fn max_video_blob_bytes_is_clamped_into_the_protocol_bound() {
    let parse_cap = |value: u64| {
        parse(&format!(
            "{}\n[limits]\n{} = {value}\n",
            crate::support::config_text(),
            protocol::video::CONFIG_KEY
        ))
        .ok()
        .map(|c| c.limits.max_video_blob_bytes)
    };
    // In range: used as is.
    let in_range = 6 * 1024 * 1024;
    assert_eq!(parse_cap(in_range), Some(in_range));
    // Below the image cap: raised to it (the one cap also governs images).
    assert_eq!(
        parse_cap(1),
        Some(protocol::blob_store::MAX_BLOB_BYTES as u64)
    );
    // Above the ceiling: clamped down, not rejected (so a generous config starts).
    assert_eq!(
        parse_cap(protocol::video::MAX_VIDEO_BYTES as u64 + 1),
        Some(protocol::video::MAX_VIDEO_BYTES as u64)
    );
    // Absent: the default.
    assert_eq!(
        parse(&crate::support::config_text())
            .ok()
            .map(|c| c.limits.max_video_blob_bytes),
        Some(protocol::video::DEFAULT_MAX_VIDEO_BYTES as u64)
    );
}

// spec: server-runtime/configuration
#[test]
fn broken_toml_is_refused() {
    assert!(matches!(
        parse("server_id = \"server"),
        Err(ConfigError::Syntax(_))
    ));
}

// spec: server-runtime/configuration
#[test]
fn server_exits_naming_the_field_and_touches_nothing() {
    // Missing admin username: the binary exits with an error naming
    // `admin_username`, before creating keys or a database or opening a port.
    let dir = tempfile::tempdir().ok();
    let dir = dir.as_ref().map(|d| d.path()).unwrap_or(Path::new("."));
    let config_path = dir.join("server.toml");
    std::fs::write(&config_path, without("admin_username")).ok();

    let output = Command::new(env!("CARGO_BIN_EXE_server"))
        .arg("--config")
        .arg(&config_path)
        .output();
    let output = match output {
        Ok(output) => output,
        Err(error) => panic!("cannot run the server binary: {error}"),
    };
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("admin_username"), "{stderr}");
    assert!(!dir.join("keys").exists());
    assert!(!dir.join("server.sqlite").exists());
}

// spec: server-runtime/effective-configuration-is-logged-at-startup
#[test]
fn a_commit_log_shorter_than_an_absence_and_a_queue_is_warned_about() {
    let warned = |limits: &str| {
        let server = crate::support::binary::Home::with(limits).start();
        server
            .log
            .iter()
            .any(|line| line.contains("WARN") && line.contains("commit_log_ttl"))
    };
    // 45 days, below 30 + 30: it starts all the same.
    assert!(warned("[limits]\ncommit_log_ttl = 3888000"));
    assert!(!warned("[limits]\ncommit_log_ttl = 5184000"));
    assert!(!warned(""));
}

// spec: server-runtime/effective-configuration-is-logged-at-startup
#[test]
fn the_pause_settings_are_read_and_logged() {
    let limits = "[limits]\npause_enabled = false\npause_return_limit = 86400";
    let config = parse(&format!("{}\n{limits}\n", crate::support::config_text())).check("parse");
    assert!(!config.limits.pause_enabled);
    assert_eq!(
        config.limits.pause_return_limit,
        Duration::from_secs(86_400)
    );

    let server = crate::support::binary::Home::with(limits).start();
    let line = server
        .log
        .iter()
        .find(|line| line.contains("effective configuration"))
        .check("the effective configuration in the log");
    for setting in [
        "pause_enabled=false",
        "pause_return_limit_secs=86400",
        "queue_cap=20000",
        "commit_log_ttl_secs=5184000",
    ] {
        assert!(line.contains(setting), "{setting} not in {line}");
    }
}

/// This machine's address on its outbound interface (no packet is sent), if
/// it has one besides loopback.
fn lan_address() -> Option<std::net::IpAddr> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("192.0.2.1:9").ok()?;
    let ip = socket.local_addr().ok()?.ip();
    (!ip.is_loopback() && !ip.is_unspecified()).then_some(ip)
}

// spec: server-runtime/configuration
#[tokio::test]
async fn behind_the_relay_listens_on_loopback_and_invites_name_the_relay() {
    // Behind a relay: loopback only, the relay's static address in invites.
    let home = Home::new();
    let text = with("public_address", r#""203.0.113.10:443""#);
    std::fs::write(home.config(), text).check("write server.toml");
    let server = home.start();

    assert!(server.addr.ip().is_loopback(), "listens on {}", server.addr);
    assert_eq!(
        logged(&server.log, "relay_address").as_deref(),
        Some("203.0.113.10:443"),
        "the bootstrap invite names the relay"
    );
    if let Some(ip) = lan_address() {
        let lan = SocketAddr::new(ip, server.addr.port());
        assert!(
            TcpStream::connect_timeout(&lan, Duration::from_secs(2)).is_err(),
            "{lan} must not accept: the server is loopback-only"
        );
    }

    let (conn, _admin, device, _stream) = admin_on(&server).await;
    let response = crate::support::create_invite(&conn, &device, "bob").await;
    let payload = response.payload.check("payload");
    assert_eq!(payload.relay_address, "203.0.113.10:443");
    assert_eq!(payload.tls_spki_sha256, server.pin.to_vec());
}

fn blob_store(table: &str) -> String {
    format!("{}\n{table}\n", crate::support::config_text())
}

// spec: server-runtime/configuration
#[test]
fn the_blob_store_is_off_unless_configured() {
    let config = parse(&crate::support::config_text()).check("valid config");
    assert_eq!(config.blob_store, None);
}

// spec: server-runtime/configuration
#[test]
fn reads_a_filesystem_blob_store_and_resolves_its_path_like_the_others() {
    let config = parse(&blob_store(
        "[blob_store]\nbackend = \"filesystem\"\npath = \"/mnt/vyajena-blobs\"",
    ))
    .check("valid config");
    // An absolute path is the stable path, the same on every start.
    assert_eq!(
        config.blob_store,
        Some(BlobStoreConfig::Filesystem {
            path: "/mnt/vyajena-blobs".into()
        })
    );
    // A relative one is read from the config file's folder.
    let config = parse(&blob_store(
        "[blob_store]\nbackend = \"filesystem\"\npath = \"blobs\"",
    ))
    .check("valid config");
    assert_eq!(
        config.blob_store,
        Some(BlobStoreConfig::Filesystem {
            path: "/srv/server/blobs".into()
        })
    );
}

// spec: server-runtime/configuration
#[test]
fn a_bad_blob_store_names_the_field() {
    let cases = [
        ("[blob_store]\npath = \"/mnt/b\"", "blob_store.backend"),
        ("[blob_store]\nbackend = \"filesystem\"", "blob_store.path"),
        (
            "[blob_store]\nbackend = \"floppy\"\npath = \"/mnt/b\"",
            "blob_store.backend",
        ),
        (
            "[blob_store]\nbackend = \"filesystem\"\npath = \" \"",
            "blob_store.path",
        ),
        (
            "[blob_store]\nbackend = \"filesystem\"\npath = \"/b\"\nbucket = \"x\"",
            "blob_store.bucket",
        ),
        ("blob_store = \"/mnt/b\"", "blob_store"),
    ];
    for (table, field) in cases {
        match parse(&blob_store(table)) {
            Err(error) => assert_eq!(error.field(), Some(field), "for {table}: {error}"),
            Ok(_) => panic!("config accepted: {table}"),
        }
    }
}

// spec: server-runtime/configuration
#[test]
fn limits_default_to_the_built_in_values() {
    const DAY: Duration = Duration::from_secs(24 * 60 * 60);
    // No [limits] table: every limit is the built-in default.
    let config = parse(&crate::support::config_text()).check("parse");
    assert_eq!(
        config.limits,
        server::runtime::config::Limits::default(),
        "an absent [limits] table must keep the defaults"
    );
    assert_eq!(config.limits.inactivity_timeout, 30 * DAY);
    assert_eq!(config.limits.queue_entry_ttl, 30 * DAY);
    assert_eq!(config.limits.dedup_min_retention, 30 * DAY);
    assert_eq!(config.limits.blob_ttl, 30 * DAY);
    assert_eq!(config.limits.commit_log_ttl, 60 * DAY);
    assert_eq!(config.limits.queue_cap, 20_000);
    assert!(config.limits.pause_enabled);
    assert_eq!(config.limits.pause_return_limit, 180 * DAY);
}

// spec: server-runtime/configuration
#[test]
fn a_tuned_limit_is_applied_and_others_keep_defaults() {
    let text = format!(
        "{}\n[limits]\ninactivity_timeout = 1209600\n",
        crate::support::config_text()
    );
    let config = parse(&text).check("parse");
    // The set value takes effect (14 days)...
    assert_eq!(
        config.limits.inactivity_timeout,
        Duration::from_secs(1_209_600)
    );
    // ...and every unset limit keeps its default.
    let defaults = server::runtime::config::Limits::default();
    assert_eq!(config.limits.queue_entry_ttl, defaults.queue_entry_ttl);
    assert_eq!(config.limits.queue_cap, defaults.queue_cap);
}

// spec: server-runtime/configuration
#[test]
fn a_bad_limit_names_the_field() {
    let cases = [
        ("[limits]\nqueue_cap = 0", "queue_cap"),
        ("[limits]\npause_enabled = 1", "pause_enabled"),
        ("[limits]\npause_return_limit = 0", "pause_return_limit"),
        ("[limits]\ninactivity_timeout = -1", "inactivity_timeout"),
        (
            "[limits]\nwake_ping_min_interval = \"x\"",
            "wake_ping_min_interval",
        ),
        ("[limits]\nmax_blob_store_bytes = 1", "max_blob_store_bytes"),
        ("[limits]\nbogus = 1", "limits.bogus"),
        ("limits = 5", "limits"),
    ];
    for (table, field) in cases {
        let text = format!("{}\n{table}\n", crate::support::config_text());
        match parse(&text) {
            Err(error) => assert_eq!(error.field(), Some(field), "for {table}: {error}"),
            Ok(_) => panic!("config accepted: {table}"),
        }
    }
}

// spec: server-runtime/configuration
#[test]
fn app_versions_default_to_unset() {
    // No [app] table: both advisories are unset (advertised as the empty
    // string, so the client shows no nudge).
    let config = parse(&crate::support::config_text()).check("parse");
    assert_eq!(config.app.latest_version, None);
    assert_eq!(config.app.min_version, None);
}

// spec: server-runtime/configuration
#[test]
fn app_versions_are_read() {
    // "App versions configured": both dotted-numeric versions are parsed.
    let text = format!(
        "{}\n[app]\nlatest_version = \"1.6.0\"\nmin_version = \"1.4.0\"\n",
        crate::support::config_text()
    );
    let config = parse(&text).check("parse");
    assert_eq!(config.app.latest_version.as_deref(), Some("1.6.0"));
    assert_eq!(config.app.min_version.as_deref(), Some("1.4.0"));
}

// spec: server-runtime/configuration
#[test]
fn one_app_version_may_be_set_alone() {
    // Each field is independent: setting only latest_version leaves min unset.
    let text = format!(
        "{}\n[app]\nlatest_version = \"2.0\"\n",
        crate::support::config_text()
    );
    let config = parse(&text).check("parse");
    assert_eq!(config.app.latest_version.as_deref(), Some("2.0"));
    assert_eq!(config.app.min_version, None);
}

// spec: server-runtime/configuration
#[test]
fn a_bad_app_version_names_the_field() {
    // "Bad app version refused": a non-numeric version, an unknown key and a
    // non-table [app] each stop the server naming the exact field.
    let cases = [
        ("[app]\nmin_version = \"latest\"", "app.min_version"),
        (
            "[app]\nlatest_version = \"1.6.0-beta\"",
            "app.latest_version",
        ),
        ("[app]\nlatest_version = \"\"", "app.latest_version"),
        ("[app]\nmin_version = \"1..0\"", "app.min_version"),
        ("[app]\nmin_version = 140", "app.min_version"),
        ("[app]\nbogus = \"1.0.0\"", "app.bogus"),
        ("app = 5", "app"),
    ];
    for (table, field) in cases {
        let text = format!("{}\n{table}\n", crate::support::config_text());
        match parse(&text) {
            Err(error) => assert_eq!(error.field(), Some(field), "for {table}: {error}"),
            Ok(_) => panic!("config accepted: {table}"),
        }
    }
}

// spec: server-runtime/configuration
#[test]
fn a_display_name_is_trimmed_and_optional() {
    let config = parse(&crate::support::config_text()).check("parse");
    assert_eq!(config.display_name, None);
    let config = parse(&with("display_name", "\"  Family \"")).check("parse");
    assert_eq!(config.display_name.as_deref(), Some("Family"));
    let config = parse(&with("display_name", "\"   \"")).check("parse");
    assert_eq!(config.display_name, None);
    let forty = "é".repeat(40);
    let config = parse(&with("display_name", &format!("\"{forty}\""))).check("parse");
    assert_eq!(config.display_name.as_deref(), Some(forty.as_str()));
}

// spec: server-runtime/configuration
#[test]
fn a_bad_display_name_names_the_field() {
    let too_long = format!("\"{}\"", "x".repeat(41));
    for value in [too_long.as_str(), "\"Fam\\nily\"", "\"Fam\\u0007ily\"", "5"] {
        match parse(&with("display_name", value)) {
            Err(error) => assert_eq!(error.field(), Some("display_name"), "for {value}: {error}"),
            Ok(_) => panic!("config accepted display_name = {value}"),
        }
    }
}

// spec: server-runtime/configuration
#[test]
fn check_display_name_limits() {
    use server::runtime::config::{MAX_DISPLAY_NAME_CHARS, check_display_name};
    assert_eq!(check_display_name(""), Ok(None));
    assert_eq!(check_display_name(" Family "), Ok(Some("Family".into())));
    assert!(check_display_name(&"x".repeat(MAX_DISPLAY_NAME_CHARS)).is_ok());
    assert!(check_display_name(&"x".repeat(MAX_DISPLAY_NAME_CHARS + 1)).is_err());
    assert!(check_display_name("a\tb").is_err());
}

/// A base64url (no padding) pin of 32 bytes, the shape a federation link needs.
fn pin_b64(byte: u8) -> String {
    use base64::Engine as _;
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode([byte; 32])
}

/// The valid test config with one `[[federation_link]]` appended.
fn with_federation_link(body: &str) -> String {
    format!(
        "{}\n[[federation_link]]\n{body}\n",
        crate::support::config_text()
    )
}

// spec: server-federation/admin-to-admin-federation-link
#[test]
fn no_federation_link_means_no_peers() {
    let config = parse(&crate::support::config_text()).expect("valid config");
    assert!(config.federation_links.is_empty());
}

// spec: server-federation/admin-to-admin-federation-link
#[test]
fn a_federation_link_is_read_with_its_relay_pin_and_scope() {
    let text = with_federation_link(&format!(
        "peer_server_id = \"games\"\npeer_relay_address = \"peer.example:443\"\npeer_tls_spki_sha256 = \"{}\"\nscope = \"games\"",
        pin_b64(0xAB)
    ));
    let config = parse(&text).expect("valid config with a federation link");
    assert_eq!(config.federation_links.len(), 1);
    let configured = &config.federation_links[0];
    assert_eq!(configured.link.peer_server_id, "games");
    assert_eq!(configured.link.peer_relay_address, "peer.example:443");
    assert_eq!(configured.link.peer_tls_spki_sha256, [0xABu8; 32]);
    assert_eq!(configured.link.scope, "games");
    assert_eq!(configured.link.problem(), None);
    // `dial` defaults to true when absent.
    assert!(configured.dial);
}

// spec: server-federation/one-bidirectional-link-reusing-existing-relays
#[test]
fn a_federation_link_dial_flag_is_read() {
    let text = with_federation_link(&format!(
        "peer_server_id = \"games\"\npeer_relay_address = \"peer.example:443\"\npeer_tls_spki_sha256 = \"{}\"\ndial = false",
        pin_b64(0xAB)
    ));
    let config = parse(&text).expect("valid config with dial = false");
    assert!(!config.federation_links[0].dial);
}

// spec: server-federation/admin-to-admin-federation-link
#[test]
fn several_federation_links_are_all_read() {
    let text = format!(
        "{}\n[[federation_link]]\npeer_server_id = \"a\"\npeer_relay_address = \"a.example:443\"\npeer_tls_spki_sha256 = \"{}\"\n\
         [[federation_link]]\npeer_server_id = \"b\"\npeer_relay_address = \"b.example:443\"\npeer_tls_spki_sha256 = \"{}\"\n",
        crate::support::config_text(),
        pin_b64(1),
        pin_b64(2),
    );
    let config = parse(&text).expect("valid config with two federation links");
    assert_eq!(config.federation_links.len(), 2);
    assert_eq!(
        config.federation_links[0].link.peer_tls_spki_sha256,
        [1u8; 32]
    );
    assert_eq!(
        config.federation_links[1].link.peer_tls_spki_sha256,
        [2u8; 32]
    );
    // scope defaults to unrestricted (empty) when absent.
    assert!(config.federation_links[0].link.scope.is_empty());
}

// spec: server-federation/admin-to-admin-federation-link
#[test]
fn a_bad_federation_link_names_its_field() {
    let valid_pin = pin_b64(0);
    let id = "peer_server_id = \"games\"\n";
    let cases = [
        (
            // peer_server_id is required (H1, fail-closed).
            format!(
                "peer_relay_address = \"peer.example:443\"\npeer_tls_spki_sha256 = \"{valid_pin}\""
            ),
            "federation_link.peer_server_id",
        ),
        (
            id.to_owned() + "peer_tls_spki_sha256 = \"AAAA\"",
            "federation_link.peer_relay_address",
        ),
        (
            id.to_owned()
                + "peer_relay_address = \"not-host-port\"\npeer_tls_spki_sha256 = \""
                + &valid_pin
                + "\"",
            "federation_link.peer_relay_address",
        ),
        (
            id.to_owned() + "peer_relay_address = \"peer.example:443\"",
            "federation_link.peer_tls_spki_sha256",
        ),
        (
            id.to_owned()
                + "peer_relay_address = \"peer.example:443\"\npeer_tls_spki_sha256 = \"not!base64\"",
            "federation_link.peer_tls_spki_sha256",
        ),
        (
            id.to_owned()
                + "peer_relay_address = \"peer.example:443\"\npeer_tls_spki_sha256 = \"AAAA\"",
            "federation_link.peer_tls_spki_sha256",
        ),
        (
            format!(
                "{id}peer_relay_address = \"peer.example:443\"\npeer_tls_spki_sha256 = \"{valid_pin}\"\nbogus = \"x\""
            ),
            "federation_link.bogus",
        ),
    ];
    for (body, field) in cases {
        let text = with_federation_link(&body);
        match parse(&text) {
            Err(error) => assert_eq!(error.field(), Some(field), "for {body:?}: {error}"),
            Ok(_) => panic!("config accepted a bad federation link: {body:?}"),
        }
    }
}
