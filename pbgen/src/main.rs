//! Regenerates the committed gRPC code for the `vyajena.v1` contract
//! (server-core design D2).
//!
//! Run from anywhere in the workspace, after changing a file under `proto/`:
//!
//! ```text
//! cargo run -p pbgen
//! ```
//!
//! It writes one file per side, messages and stubs together:
//!
//! - `server/src/pb.rs`: messages plus server stubs and client stubs (the
//!   server; it serves its own clients and, for federation, dials peer servers).
//! - `server/tests/support/pb.rs`: messages plus client stubs (the server's tests).
//! - `client/src/pb.rs`: messages plus client stubs (the device core,
//!   client-core design D1).
//! - `notifier/src/pb.rs`: the host-internal `notify.proto` and what it imports,
//!   messages plus server stubs (the `vyajena-notify` daemon).
//! - `push/src/pb.rs`: the same, messages plus client stubs (the callers: the
//!   chat server and the referee).
//!
//! - `push-open/src/pb.rs`: `game_push.proto` and what it imports, messages
//!   only (the device's game push open path, referee-game-push design D11).
//!
//! `notify.proto` is host-internal: it is left out of the server's and the
//! device core's files, and only it and its imports go into the notifier's and
//! `push`'s (notifier-service design D3).
//!
//! The output is committed. CI never runs this; it only builds the committed
//! files.

#![forbid(unsafe_code)]

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use prost_types::FileDescriptorSet;

/// The one host-internal proto file (notifier-service design D3).
const NOTIFY_PROTO: &str = "vyajena/v1/notify.proto";

/// Which proto files one generated file covers.
#[derive(Clone, Copy)]
enum Scope {
    /// Every file but [`NOTIFY_PROTO`].
    Wire,
    /// [`NOTIFY_PROTO`] and the files it imports, with only its service.
    Notify,
    /// [`GAME_PUSH_PROTO`] and the files it imports, with no service.
    GamePush,
}

/// The sealed game push's messages (referee-game-push design D9, D11).
const GAME_PUSH_PROTO: &str = "vyajena/v1/game_push.proto";

/// One generated file: where it goes and which stubs it holds.
struct Target {
    path: &'static str,
    server: bool,
    client: bool,
    scope: Scope,
}

const TARGETS: &[Target] = &[
    Target {
        path: "server/src/pb.rs",
        server: true,
        client: true,
        scope: Scope::Wire,
    },
    Target {
        path: "server/tests/support/pb.rs",
        server: false,
        client: true,
        scope: Scope::Wire,
    },
    Target {
        path: "client/src/pb.rs",
        server: false,
        client: true,
        scope: Scope::Wire,
    },
    Target {
        path: "notifier/src/pb.rs",
        server: true,
        client: false,
        scope: Scope::Notify,
    },
    Target {
        path: "push/src/pb.rs",
        server: false,
        client: true,
        scope: Scope::Notify,
    },
    Target {
        path: "push-open/src/pb.rs",
        server: false,
        client: false,
        scope: Scope::GamePush,
    },
];

/// The protobuf package; prost names its output file after it.
const PACKAGE: &str = "vyajena.v1";

fn main() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .context("pbgen has no parent directory")?
        .to_path_buf();
    let proto_root = root.join("proto");

    let mut files = Vec::new();
    collect_protos(&proto_root, &mut files)?;
    files.sort();
    if files.is_empty() {
        bail!("no .proto files under {}", proto_root.display());
    }
    let fds = protox::compile(&files, [&proto_root]).context("parsing the .proto files")?;

    for target in TARGETS {
        let scratch = tempdir(&root, target.path)?;
        tonic_prost_build::configure()
            .build_server(target.server)
            .build_client(target.client)
            // Callers build their own channel (pinned TLS), so no `connect()`.
            .build_transport(false)
            .emit_rerun_if_changed(false)
            .out_dir(&scratch)
            .compile_fds(scoped(&fds, target.scope))
            .with_context(|| format!("generating {}", target.path))?;

        let generated = scratch.join(format!("{PACKAGE}.rs"));
        let body = fs::read_to_string(&generated)
            .with_context(|| format!("reading {}", generated.display()))?;
        fs::remove_dir_all(&scratch).ok();

        let out = root.join(target.path);
        if let Some(dir) = out.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::write(&out, format!("{}{body}", header(target)))
            .with_context(|| format!("writing {}", out.display()))?;
        println!("wrote {}", target.path);
    }
    Ok(())
}

/// The part of `fds` that `scope` covers.
fn scoped(fds: &FileDescriptorSet, scope: Scope) -> FileDescriptorSet {
    let file = match scope {
        Scope::Wire => fds
            .file
            .iter()
            .filter(|f| f.name() != NOTIFY_PROTO)
            .cloned()
            .collect(),
        Scope::Notify | Scope::GamePush => {
            let root = match scope {
                Scope::GamePush => GAME_PUSH_PROTO,
                _ => NOTIFY_PROTO,
            };
            let mut wanted = vec![root.to_owned()];
            let mut i = 0;
            while i < wanted.len() {
                if let Some(f) = fds.file.iter().find(|f| f.name() == wanted[i]) {
                    for dep in &f.dependency {
                        if !wanted.contains(dep) {
                            wanted.push(dep.clone());
                        }
                    }
                }
                i += 1;
            }
            fds.file
                .iter()
                .filter(|f| wanted.iter().any(|w| w == f.name()))
                .map(|f| {
                    let mut f = f.clone();
                    if f.name() != NOTIFY_PROTO || matches!(scope, Scope::GamePush) {
                        f.service.clear();
                    }
                    f
                })
                .collect()
        }
    };
    FileDescriptorSet { file }
}

fn header(target: &Target) -> String {
    let side = match (target.server, target.client) {
        (true, true) => "messages, server stubs and client stubs",
        (true, false) => "messages and server stubs",
        (false, true) => "messages and client stubs",
        (false, false) => "messages only",
    };
    format!(
        "// @generated by `cargo run -p pbgen` from proto/vyajena/v1 ({side}).\n\
         // Do not edit: change the .proto files and regenerate (server-core D2).\n\
         #![allow(clippy::all, clippy::pedantic, missing_docs)]\n\n"
    )
}

/// A fresh scratch directory under `target/`, so nothing lands in the tree.
fn tempdir(root: &Path, name: &str) -> Result<PathBuf> {
    let dir = root
        .join("target")
        .join("pbgen")
        .join(name.replace('/', "_"));
    if dir.exists() {
        fs::remove_dir_all(&dir)?;
    }
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn collect_protos(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    for entry in fs::read_dir(dir).with_context(|| format!("reading {}", dir.display()))? {
        let path = entry?.path();
        if path.is_dir() {
            collect_protos(&path, out)?;
        } else if path.extension().is_some_and(|ext| ext == "proto") {
            out.push(path);
        }
    }
    Ok(())
}
