//! vyrds-games: the Vyrds crates and the game widget come from one revision.
//! Reads the workspace `Cargo.toml`, every member's manifest and
//! `app/pubspec.yaml` as text.

use std::path::{Path, PathBuf};

const VYRDS_REPOSITORY: &str = "github.com/koppathachan/vyrds";

fn workspace() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("the crate sits in the workspace")
        .to_path_buf()
}

fn read(path: &str) -> String {
    std::fs::read_to_string(workspace().join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// The value of `key = "…"` in a one-line TOML table.
fn toml_value<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let rest = &line[line.find(&format!("{key} = \""))? + key.len() + 4..];
    rest.split('"').next()
}

/// Whether `revision` is a full commit id or a version tag, which never move
/// the way a branch does.
fn is_fixed(revision: &str) -> bool {
    let commit = revision.len() == 40 && revision.chars().all(|c| c.is_ascii_hexdigit());
    let tag = revision.starts_with('v')
        && revision[1..].split('.').count() == 3
        && revision[1..]
            .split('.')
            .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()));
    commit || tag
}

/// The revision each Vyrds crate of the workspace is taken from.
fn crate_revisions() -> Vec<(String, String)> {
    read("Cargo.toml")
        .lines()
        .filter(|line| line.starts_with("vyrds-"))
        .map(|line| {
            let name = line.split_whitespace().next().expect("a name").to_owned();
            assert!(
                toml_value(line, "git").is_some_and(|url| url.contains(VYRDS_REPOSITORY)),
                "{name} does not come from the Vyrds repository"
            );
            assert!(
                toml_value(line, "branch").is_none(),
                "{name} names a branch"
            );
            let revision = toml_value(line, "rev")
                .or_else(|| toml_value(line, "tag"))
                .unwrap_or_else(|| panic!("{name} names no revision"));
            (name, revision.to_owned())
        })
        .collect()
}

/// The revision `app/pubspec.yaml` takes `vyrds_ui` from.
fn widget_revision() -> String {
    let pubspec = read("app/pubspec.yaml");
    let block: Vec<&str> = pubspec
        .lines()
        .skip_while(|line| line.trim_end() != "  vyrds_ui:")
        .skip(1)
        .take_while(|line| line.starts_with("    "))
        .collect();
    let field = |name: &str| {
        block
            .iter()
            .find_map(|line| line.trim().strip_prefix(&format!("{name}: ")))
            .unwrap_or_else(|| panic!("vyrds_ui names no {name}"))
            .trim()
            .to_owned()
    };
    assert!(field("url").contains(VYRDS_REPOSITORY));
    assert_eq!(field("path"), "flutter/vyrds_ui");
    field("ref")
}

// spec: vyrds-games/the-vyrds-crates-and-the-game-widget-come-from-one-revision
#[test]
fn every_vyrds_dependency_names_the_same_fixed_revision() {
    let crates = crate_revisions();
    assert!(crates.len() >= 4, "the workspace names the Vyrds crates");
    let revision = &crates[0].1;
    assert!(
        is_fixed(revision),
        "{revision} is a branch, not a tag or a commit"
    );
    for (name, other) in &crates {
        assert_eq!(
            other, revision,
            "{name} drifted from the other Vyrds crates"
        );
    }
    assert_eq!(
        &widget_revision(),
        revision,
        "the app's vyrds_ui drifted from the Vyrds crates"
    );
}

// spec: vyrds-games/the-vyrds-crates-and-the-game-widget-come-from-one-revision
#[test]
fn a_member_takes_a_vyrds_crate_only_from_the_workspace() {
    let manifest = read("Cargo.toml");
    let members = manifest
        .split_once("members = [")
        .and_then(|(_, rest)| rest.split_once(']'))
        .expect("the workspace lists its members")
        .0;
    let mut used = 0;
    for member in members.split(',').map(|name| name.trim().trim_matches('"')) {
        for line in read(&format!("{member}/Cargo.toml")).lines() {
            if line.starts_with("vyrds-") {
                used += 1;
                assert!(
                    line.contains("workspace = true"),
                    "{member} names its own source for a Vyrds crate: {line}"
                );
            }
        }
    }
    assert!(used > 0, "some member uses a Vyrds crate");
}

// spec: vyrds-games/the-vyrds-crates-and-the-game-widget-come-from-one-revision
#[test]
fn a_branch_name_is_not_a_fixed_revision() {
    assert!(is_fixed("8ae82d32dc24af909222f814be0165eaf1c14504"));
    assert!(is_fixed("v0.3.0"));
    for branch in ["main", "vyrds-embeddable", "8ae82d3", "v1", "release/1.0"] {
        assert!(!is_fixed(branch), "{branch}");
    }
}
