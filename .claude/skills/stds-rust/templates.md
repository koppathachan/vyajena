# Templates

## Root `Cargo.toml`

```toml
[workspace]
resolver = "3"
members = ["crates/*"]

[workspace.package]
edition = "2024"
rust-version = "1.88"
publish = false
license = "UNLICENSED"

[workspace.dependencies]
anyhow = "1"
thiserror = "2"
tracing = "0.1"
tracing-subscriber = { version = "0.3", features = ["env-filter"] }
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
tempfile = "3"

[workspace.lints.rust]
unsafe_code = "forbid"

[workspace.lints.clippy]
unwrap_used = "deny"
expect_used = "deny"
```

- Every third-party dependency is declared here once, with the minimal feature set all members share. Remove entries no member uses (Cargo warns `unused_workspace_dependencies`).
- Internal crates may be listed too: `engine = { path = "crates/engine" }`.
- No `clippy::pedantic` group.
- Per-package dev optimisation for slow test dependencies goes here: `[profile.dev.package.<dep>] opt-level = 3`.

## Member `Cargo.toml`

```toml
[package]
name = "engine"
version = "0.1.0"
edition.workspace = true
rust-version.workspace = true
publish.workspace = true
license.workspace = true

[dependencies]
thiserror = { workspace = true }
tracing = { workspace = true }
tokio = { workspace = true, features = ["fs"] }

[dev-dependencies]
tempfile = { workspace = true }

[lints]
workspace = true
```

- `features` added locally are unioned with the workspace's.
- Binary crate: add `anyhow` and `tracing-subscriber`; library crates never depend on `anyhow`.
- `[lints] workspace = true` is equivalent to `lints.workspace = true`; it is mandatory.

## `clippy.toml`

<!-- scaffold: base/clippy.toml -->
```toml
allow-unwrap-in-tests = true
allow-expect-in-tests = true
```

## `rustfmt.toml`

<!-- scaffold: base/rustfmt.toml -->
```toml
edition = "2024"
```

Default style otherwise; no unstable options.

## FFI crate override

Only a crate whose whole job is FFI glue may allow `unsafe`. Lint tables cannot be partially inherited, so it restates them:

```toml
[package]
name = "ffi"
version = "0.1.0"
edition.workspace = true
publish.workspace = true

[lib]
crate-type = ["cdylib", "staticlib"]

[dependencies]
engine = { path = "../engine" }

[lints.rust]
unsafe_code = "allow"

[lints.clippy]
unwrap_used = "deny"
expect_used = "deny"
undocumented_unsafe_blocks = "deny"
```

- Every `unsafe` block carries a `// SAFETY:` comment.
- No logic: convert types, call `engine`, map errors.

## Library error type

```rust
// src/blobs/error.rs
use thiserror::Error;

#[derive(Debug, Error)]
pub enum BlobError {
    #[error("blob is {size} bytes, limit is {limit}")]
    TooLarge { size: usize, limit: usize },
    #[error("frame truncated: need {need} bytes, have {have}")]
    Truncated { need: usize, have: usize },
    #[error("blob store I/O")]
    Io(#[from] std::io::Error),
}
```

## Checked parsing of untrusted bytes

```rust
pub fn read_frame(buf: &[u8]) -> Result<&[u8], BlobError> {
    let (len, rest) = buf.split_first_chunk::<4>().ok_or(BlobError::Truncated {
        need: 4,
        have: buf.len(),
    })?;
    let n = u32::from_be_bytes(*len) as usize;
    rest.get(..n).ok_or(BlobError::Truncated {
        need: n,
        have: rest.len(),
    })
}
```

Never `&buf[4..4 + n]` on an `n` read from the input.

## Binary entry point

```rust
// src/main.rs
use anyhow::Context;
use tracing_subscriber::EnvFilter;

fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env())
        .init();
    let config = server::Config::load().context("load config")?;
    server::run(config).context("run server")
}
```

## Structured logging

```rust
use tracing::{info, instrument};

#[instrument(skip_all, fields(blob_id = %id, bytes = data.len()))]
pub fn put(&self, id: BlobId, data: &[u8]) -> Result<(), BlobError> {
    info!("blob stored");
    Ok(())
}
```
