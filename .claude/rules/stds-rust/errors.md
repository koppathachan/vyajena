---
paths:
  - "**/*.rs"
  - "**/Cargo.toml"
---
# Rust errors and safety

- MUST use `thiserror` error enums in library crates; one error type per domain module.
- MUST use `anyhow` only in binary crates (`main.rs`, `src/bin/`); NEVER return `anyhow::Error` from a library API.
- NEVER call `.unwrap()` or `.expect()` outside tests; `clippy::unwrap_used` and `clippy::expect_used` are denied workspace-wide.
- NEVER index or slice untrusted input (network, database, user files) with unchecked bounds: use `get`, `split_at_checked`, `try_into`, and return an error.
- NEVER `panic!`, `unreachable!` or `todo!` on a path reachable from untrusted input.
- MUST keep `unsafe_code = "forbid"`; only a dedicated FFI crate overrides it, and that crate holds glue only, no logic.
- NEVER silence a lint with `#[allow]` to pass clippy; fix the code. Exceptions carry a reason: `#[expect(lint, reason = "...")]`, or `#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, reason = "shared test helpers")]` atop `tests/support/mod.rs`.
- MUST convert with `?` and `#[from]`; add context with a variant field, not a formatted string.
