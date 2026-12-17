//! test-pyramid: every repo path outside a crate that its tests read is
//! declared in `.github/scripts/ci-changes.sh`, so CI runs those tests when
//! the path changes. Which crates a change selects is tested with the script,
//! in `.github/scripts/release-scripts-test.sh`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use crate::support::Check;

const SCRIPT: &str = ".github/scripts/ci-changes.sh";

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .check("repo root")
        .to_path_buf()
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).check("read file")
}

/// The workspace members, from the root `Cargo.toml`.
fn members() -> Vec<String> {
    let manifest = read(&repo().join("Cargo.toml"));
    let line = manifest
        .lines()
        .find(|l| l.trim_start().starts_with("members"))
        .check("members line");
    line.split('"')
        .skip(1)
        .step_by(2)
        .map(str::to_owned)
        .collect()
}

/// The path dependencies of `crate_name`, dev ones included.
fn path_deps(crate_name: &str) -> Vec<String> {
    read(&repo().join(crate_name).join("Cargo.toml"))
        .lines()
        .filter_map(|l| l.split_once("path = \"../"))
        .filter_map(|(_, rest)| rest.split_once('"'))
        .map(|(name, _)| name.to_owned())
        .collect()
}

/// Every crate `crate_name` depends on, directly or not.
fn transitive_deps(crate_name: &str) -> BTreeSet<String> {
    let mut seen = BTreeSet::new();
    let mut todo = path_deps(crate_name);
    while let Some(dep) = todo.pop() {
        if seen.insert(dep.clone()) {
            todo.extend(path_deps(&dep));
        }
    }
    seen
}

/// The declared inputs per crate, from the script's `INPUTS` block.
fn declared() -> BTreeMap<String, Vec<String>> {
    let script = read(&repo().join(SCRIPT));
    let block = script
        .split("INPUTS='")
        .nth(1)
        .and_then(|rest| rest.split('\'').next())
        .check("INPUTS block");
    block
        .lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let crate_name = words.next()?;
            Some((crate_name.to_owned(), words.map(str::to_owned).collect()))
        })
        .collect()
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries {
        let path = entry.check("dir entry").path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs")
            && path.file_name().is_some_and(|n| n != "pb.rs")
        {
            out.push(path);
        }
    }
}

/// The string literals of a Rust source, roughly: enough to find paths.
fn literals(source: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in source.lines() {
        let code = line.trim_start();
        if code.starts_with("//") {
            continue;
        }
        let mut chars = line.chars();
        while let Some(c) = chars.next() {
            if c != '"' {
                continue;
            }
            let mut literal = String::new();
            let mut escaped = false;
            for c in chars.by_ref() {
                if escaped {
                    escaped = false;
                } else if c == '\\' {
                    escaped = true;
                } else if c == '"' {
                    break;
                }
                literal.push(c);
            }
            out.push(literal);
        }
    }
    out
}

/// `literal` as a repo path (leading `../` and `./` dropped) when its first
/// segment is a top-level entry of the repository. The caller keeps only
/// paths that exist, so names such as keychain labels are not reads.
fn repo_path(literal: &str, top: &BTreeSet<String>) -> Option<String> {
    let mut path = literal;
    while let Some(rest) = path.strip_prefix("../").or_else(|| path.strip_prefix("./")) {
        path = rest;
    }
    let first = path.split('/').next()?;
    let is_path = path.contains('/') || first.starts_with('.');
    (is_path && top.contains(first)).then(|| path.to_owned())
}

/// Every undeclared read as `file: path`.
fn undeclared_reads() -> Vec<String> {
    let root = repo();
    let top: BTreeSet<String> = std::fs::read_dir(&root)
        .check("read repo root")
        .map(|e| e.check("entry").file_name().to_string_lossy().into_owned())
        .filter(|name| name != "target" && name != ".git")
        .collect();
    let declared = declared();
    let mut found = Vec::new();
    for crate_name in members() {
        let deps = transitive_deps(&crate_name);
        let inputs = declared.get(&crate_name).cloned().unwrap_or_default();
        let mut files = Vec::new();
        rust_files(&root.join(&crate_name).join("tests"), &mut files);
        for file in files {
            if file.ends_with("server/test_inputs.rs") {
                continue;
            }
            for literal in literals(&read(&file)) {
                let Some(path) = repo_path(&literal, &top).filter(|p| root.join(p).exists()) else {
                    continue;
                };
                let first = path.split('/').next().unwrap_or_default();
                let allowed = first == crate_name
                    || deps.contains(first)
                    || inputs
                        .iter()
                        .any(|prefix| path.starts_with(prefix.as_str()));
                if !allowed {
                    let shown = file.strip_prefix(&root).unwrap_or(&file).display();
                    found.push(format!("{crate_name}: {shown}: {path}"));
                }
            }
        }
    }
    found
}

// spec: test-pyramid/test-inputs-outside-a-crate-are-declared
#[test]
fn every_repo_path_a_test_reads_is_declared() {
    let found = undeclared_reads();
    assert!(
        found.is_empty(),
        "tests read repo paths not declared in {SCRIPT} INPUTS:\n{}",
        found.join("\n")
    );
}

// spec: test-pyramid/test-inputs-outside-a-crate-are-declared
#[test]
fn a_new_read_would_be_caught() {
    let top: BTreeSet<String> = ["deploy", "client", ".gitignore"].map(str::to_owned).into();
    assert_eq!(
        repo_path("../deploy/relay/relay.conf", &top).as_deref(),
        Some("deploy/relay/relay.conf")
    );
    assert_eq!(repo_path(".gitignore", &top).as_deref(), Some(".gitignore"));
    assert_eq!(repo_path("client", &top), None, "a bare word is no path");
    assert_eq!(repo_path("akhil/x", &top), None);
}
