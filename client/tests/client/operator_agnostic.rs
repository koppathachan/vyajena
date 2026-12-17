//! client-runtime: Published build is operator-agnostic (change `self-hostable`).
//! Scans the device core, the bridge API and the shared protocol rules for a
//! baked server: an IP or `host:port` address, a 32-byte pin (hex or base64url),
//! an embedded invite payload, or a `server_id` constant. All server identity
//! must come from the invite at runtime.

use std::path::{Path, PathBuf};

const ROOTS: [&str; 3] = ["client/src", "bridge/src/api", "protocol/src"];
const GENERATED: [&str; 2] = ["pb.rs", "frb_generated.rs"];

fn workspace() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("workspace root")
        .to_path_buf()
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("read dir") {
        let path = entry.expect("dir entry").path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs")
            && !GENERATED.iter().any(|g| path.ends_with(g))
        {
            out.push(path);
        }
    }
}

/// The double-quoted string literals on one line (escapes kept as written).
fn literals(line: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = None;
    let mut escaped = false;
    for (i, c) in line.char_indices() {
        match (start, c) {
            (Some(_), '\\') if !escaped => escaped = true,
            (Some(s), '"') if !escaped => {
                out.push(&line[s..i]);
                start = None;
            }
            (None, '"') => start = Some(i + 1),
            _ => escaped = false,
        }
    }
    out
}

/// Maximal runs of characters that satisfy `keep`.
fn runs(text: &str, keep: impl Fn(char) -> bool) -> Vec<&str> {
    text.split(|c: char| !keep(c))
        .filter(|r| !r.is_empty())
        .collect()
}

fn is_ipv4(token: &str) -> bool {
    let parts: Vec<&str> = token.split('.').collect();
    parts.len() == 4
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.len() <= 3 && p.chars().all(|c| c.is_ascii_digit()))
}

/// `host:port` where host is `localhost` or a dotted name ending in letters.
fn is_host_port(token: &str) -> bool {
    let Some((host, port)) = token.rsplit_once(':') else {
        return false;
    };
    let port_ok = (2..=5).contains(&port.len()) && port.chars().all(|c| c.is_ascii_digit());
    let tld_ok = host
        .rsplit_once('.')
        .is_some_and(|(_, tld)| tld.len() >= 2 && tld.chars().all(|c| c.is_ascii_lowercase()));
    port_ok && (host == "localhost" || tld_ok)
}

/// Why `literal` looks like baked server identity, if it does.
fn baked(literal: &str) -> Option<&'static str> {
    let address = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | ':' | '-');
    for token in runs(literal, address) {
        if token.split(':').any(is_ipv4) {
            return Some("an IP address");
        }
        if is_host_port(token) {
            return Some("a host:port address");
        }
    }
    if runs(literal, |c| c.is_ascii_hexdigit())
        .iter()
        .any(|r| r.len() >= 64)
    {
        return Some("a 32-byte hex pin");
    }
    let b64 = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_');
    if runs(literal, b64)
        .iter()
        .any(|r| r.len() >= 43 && r.chars().filter(char::is_ascii_lowercase).count() >= 8)
    {
        return Some("a base64url pin or invite payload");
    }
    None
}

fn server_id_constant(line: &str) -> bool {
    let compact: String = line.chars().filter(|c| !c.is_whitespace()).collect();
    [
        "server_id:\"",
        "ServerId(\"",
        "ServerId::new(\"",
        "SERVER_ID:&str=",
    ]
    .iter()
    .any(|p| compact.contains(p))
}

/// Every baked-identity finding under [`ROOTS`] as `path:line: why`.
fn findings() -> Vec<String> {
    let root = workspace();
    let mut files = Vec::new();
    for dir in ROOTS {
        rust_files(&root.join(dir), &mut files);
    }
    assert!(!files.is_empty(), "no sources found under {root:?}");
    let mut found = Vec::new();
    for file in files {
        let text = std::fs::read_to_string(&file).expect("read source");
        for (n, line) in text.lines().enumerate() {
            if line.trim_start().starts_with("//") {
                continue;
            }
            let at = format!("{}:{}", file.display(), n + 1);
            if server_id_constant(line) {
                found.push(format!("{at}: a server_id constant"));
            }
            for literal in literals(line) {
                if let Some(why) = baked(literal) {
                    found.push(format!("{at}: {why}"));
                }
            }
        }
    }
    found
}

// spec: client-runtime/published-build-is-operator-agnostic
#[test]
fn the_core_embeds_no_server_identity() {
    let found = findings();
    assert!(
        found.is_empty(),
        "baked server identity:\n{}",
        found.join("\n")
    );
}

// spec: client-runtime/published-build-is-operator-agnostic
#[test]
fn the_guard_catches_each_kind_of_baked_server() {
    assert_eq!(baked("10.0.0.7:8443"), Some("an IP address"));
    assert_eq!(baked("relay.example.org:443"), Some("a host:port address"));
    assert_eq!(baked(&"ab".repeat(32)), Some("a 32-byte hex pin"));
    assert_eq!(
        baked("Cg8xMjcuMC4wLjE6NTAwMjASIHv1IbaMdQ7RLRDsDXbdCjpbFY2nkSkPYawDhPSD"),
        Some("a base64url pin or invite payload")
    );
    assert!(server_id_constant(
        r#"let id = UserId { server_id: "chat".into() };"#
    ));
    assert_eq!(baked("MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519"), None);
    assert_eq!(baked("vyajena2-device-cert-v1"), None);
    assert_eq!(baked("a.b"), None);
}
