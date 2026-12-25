//! vyrds-games: where Vyrds code is named and what it may reach. A scan of the
//! workspace's sources and manifests: the Vyrds crates are used only in
//! `client/src/vyrds/` and `refereed/src/vyrds/`, and neither folder opens a
//! connection of its own.

use std::path::{Path, PathBuf};

/// The Vyrds crates, as Rust code names them.
const VYRDS_CRATES: [&str; 6] = [
    "vyrds_proto",
    "vyrds_table",
    "vyrds_referee",
    "vyrds_lexicon",
    "vyrds_rules",
    "vyrds_ruleset_file",
];

/// The only folders that may name one.
const VYRDS_FOLDERS: [&str; 2] = ["client/src/vyrds", "refereed/src/vyrds"];

/// The only manifests that may depend on one, beside the workspace's own.
const VYRDS_MANIFESTS: [&str; 2] = ["client/Cargo.toml", "refereed/Cargo.toml"];

/// What a folder that opens its own connection would name.
const CONNECTION_WORDS: [&str; 9] = [
    "tonic",
    "hyper",
    "reqwest",
    "TcpStream",
    "TcpListener",
    "UnixStream",
    "UdpSocket",
    "Endpoint",
    "std::net",
];

fn workspace() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("the crate sits in the workspace")
        .to_path_buf()
}

fn members() -> Vec<String> {
    let manifest = std::fs::read_to_string(workspace().join("Cargo.toml")).expect("the manifest");
    let list = manifest
        .split_once("members = [")
        .and_then(|(_, rest)| rest.split_once(']'))
        .expect("the workspace lists its members")
        .0;
    list.split(',')
        .map(|name| name.trim().trim_matches('"').to_owned())
        .filter(|name| !name.is_empty())
        .collect()
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
}

/// Every source file of every workspace member, with its path from the
/// workspace root.
fn sources() -> Vec<(String, String)> {
    let root = workspace();
    let mut files = Vec::new();
    for member in members() {
        rust_files(&root.join(&member).join("src"), &mut files);
    }
    files
        .into_iter()
        .map(|path| {
            let name = path
                .strip_prefix(&root)
                .expect("under the workspace")
                .to_string_lossy()
                .replace('\\', "/");
            (name, std::fs::read_to_string(&path).expect("a source file"))
        })
        .collect()
}

fn is_ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Whether `text` names `word` as a whole identifier.
fn names(text: &str, word: &str) -> bool {
    text.match_indices(word).any(|(at, _)| {
        !text[..at].chars().next_back().is_some_and(is_ident)
            && !text[at + word.len()..].chars().next().is_some_and(is_ident)
    })
}

/// Whether `text` reaches into the crate `name`: a path that starts with it
/// (`name::…`), which a function or a field of the same name never is.
fn uses_crate(text: &str, name: &str) -> bool {
    text.match_indices(name).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        !before.is_some_and(|c| is_ident(c) || c == ':' || c == '.')
            && text[at + name.len()..].starts_with("::")
    })
}

// spec: vyrds-games/vyrds-payloads-are-bytes-to-vyajena
#[test]
fn the_vyrds_crates_are_named_only_in_the_two_vyrds_folders() {
    let sources = sources();
    assert!(sources.len() > 100, "the scan found the workspace");
    let mut named_inside = 0;
    for (path, text) in &sources {
        let inside = VYRDS_FOLDERS.iter().any(|folder| path.starts_with(folder));
        for name in VYRDS_CRATES {
            if uses_crate(text, name) {
                assert!(inside, "{path} names the Vyrds crate {name}");
                named_inside += 1;
            }
        }
    }
    assert!(named_inside > 0, "the scan sees the uses it allows");

    let root = workspace();
    for member in members() {
        let manifest = format!("{member}/Cargo.toml");
        let text = std::fs::read_to_string(root.join(&manifest)).expect("a manifest");
        if text.contains("vyrds-") {
            assert!(
                VYRDS_MANIFESTS.contains(&manifest.as_str()),
                "{manifest} depends on a Vyrds crate"
            );
        }
    }
}

// spec: vyrds-games/vyrds-is-a-chat-carried-game
#[test]
fn the_vyrds_folders_open_no_connection() {
    let mut scanned = 0;
    for (path, text) in sources() {
        if !VYRDS_FOLDERS.iter().any(|folder| path.starts_with(folder)) {
            continue;
        }
        scanned += 1;
        for word in CONNECTION_WORDS {
            assert!(!names(&text, word), "{path} names {word}");
        }
    }
    assert!(scanned >= 8, "both folders were scanned");
}
