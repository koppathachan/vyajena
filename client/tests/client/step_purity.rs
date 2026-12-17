//! test-pyramid: The engine decides in a pure step. Scans the sources of
//! `client::engine::step` (`client/src/engine/step*`) for I/O: the async
//! runtime, the network, the store or a clock read.

use std::path::{Path, PathBuf};

const FORBIDDEN: [&str; 7] = [
    "tokio",
    "crate::net",
    "crate::store",
    "crate::engine",
    "super::super",
    "SystemTime::now",
    "Instant::now",
];

fn engine_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src/engine")
}

fn rust_files(path: &Path, out: &mut Vec<PathBuf>) {
    if path.is_dir() {
        for entry in std::fs::read_dir(path).expect("read dir") {
            rust_files(&entry.expect("dir entry").path(), out);
        }
    } else if path.extension().is_some_and(|e| e == "rs") {
        out.push(path.to_path_buf());
    }
}

/// Every source file of the step: `step.rs`, `step/**`, `step_*.rs`.
fn step_sources() -> Vec<PathBuf> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(engine_dir()).expect("read the engine dir") {
        let path = entry.expect("dir entry").path();
        let is_step = path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with("step"));
        if is_step {
            rust_files(&path, &mut out);
        }
    }
    out
}

/// `file:line: token` for each forbidden token in `source`.
fn violations(name: &str, source: &str) -> Vec<String> {
    source
        .lines()
        .enumerate()
        .flat_map(|(i, line)| {
            FORBIDDEN
                .iter()
                .filter(move |token| line.contains(*token))
                .map(move |token| format!("{name}:{}: {token}", i + 1))
        })
        .collect()
}

// spec: test-pyramid/the-engine-decides-in-a-pure-step
#[test]
fn the_step_imports_no_runtime_network_store_or_clock() {
    let sources = step_sources();
    assert!(
        sources.iter().any(|p| p.ends_with("step/mod.rs")),
        "the step module was not found: {sources:?}"
    );
    let found: Vec<String> = sources
        .iter()
        .flat_map(|path| {
            let source = std::fs::read_to_string(path).expect("read a step source");
            violations(&path.display().to_string(), &source)
        })
        .collect();
    assert!(found.is_empty(), "the step does I/O: {found:#?}");
}

// spec: test-pyramid/the-engine-decides-in-a-pure-step
#[test]
fn the_import_check_catches_a_store_import() {
    let found = violations("step/mod.rs", "use std::fmt;\nuse crate::store::Store;\n");
    assert_eq!(found, vec!["step/mod.rs:2: crate::store".to_owned()]);
    assert_eq!(
        violations("step/tick.rs", "let now = Instant::now();").len(),
        1
    );
}
