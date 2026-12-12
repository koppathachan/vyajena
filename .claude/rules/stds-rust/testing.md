---
paths:
  - "**/*.rs"
  - "**/Cargo.toml"
---
# Rust testing

- MUST put tests only in `<crate>/tests/`; they exercise the crate's public API.
- NEVER write `#[cfg(test)]` or `mod tests` in source files.
- MUST name each test file after the capability it covers: `tests/<capability>.rs` (e.g. `tests/blob_upload.rs`).
- MUST put shared helpers in `tests/support/mod.rs`, pulled in with `mod support;`, starting with `#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, reason = "shared test helpers")]`.
- MUST test behaviour through public items; if a test needs a private item, the API is wrong.
- `.unwrap()`/`.expect()` are allowed in `#[test]` fns (`clippy.toml`) and `tests/support/`; prefer `expect("what failed")`.
- Tests MUST create their own temp dirs, ports and data; NEVER touch real servers or user data.
- Definition of done, all passing:
  - `cargo fmt --all --check`
  - `cargo clippy --workspace --all-targets --locked -- -D warnings`
  - `cargo test --workspace --locked`
