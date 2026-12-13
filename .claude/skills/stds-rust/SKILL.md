---
name: stds-rust
description: Rust standards reference — workspace layout, Cargo/clippy templates, test plan, build/CI plan. Use when creating or restructuring a Rust crate/workspace, adding tests, or setting up CI.
---
# Rust standard

One Cargo workspace per repo, crates under `crates/`, code organised by domain, safety enforced by workspace lints, tests only in `tests/`, CI running exactly the local definition of done.

The must-follow rules load automatically from `.claude/rules/stds-rust/` when a `.rs` or `Cargo.toml` file is touched. This skill holds the reference material behind them.

## Reference files

| File | Use when |
|---|---|
| [layout.md](layout.md) | Starting a repo, adding a crate or module, deciding where code goes, extracting a module into a crate |
| [templates.md](templates.md) | Writing a root or member `Cargo.toml`, `clippy.toml`, `rustfmt.toml`, an FFI crate, or a new error type |
| [testing.md](testing.md) | Adding tests, test helpers, or naming test files |
| [build-ci.md](build-ci.md) | Checking work is done, CI workflow, per-worktree build dirs for parallel sessions |

## Principles

- **Organise by domain.** A domain is a module (`src/blobs/`) with one public surface (its `mod.rs` `pub` items). Domains never import each other's internals. When a second crate needs a domain, the module becomes a crate with the same API.
- **One version per dependency.** Versions live in `[workspace.dependencies]`; members only name them.
- **Lints are inherited, not repeated.** `[workspace.lints]` forbids `unsafe_code` and denies `unwrap_used`/`expect_used`; members set `lints.workspace = true`. Only an FFI glue crate overrides `unsafe_code`.
- **Errors are typed in libraries.** `thiserror` enums per domain; `anyhow` only at the binary edge.
- **Untrusted input never panics.** Bytes from the network, database or user files go through `get`/checked conversions and return errors.
- **Logs carry ids and sizes, never content.** `tracing` with structured fields; no payloads, no secrets.
- **Tests are external.** `<crate>/tests/<capability>.rs` against the public API; helpers in `tests/support/`; no `#[cfg(test)]` in `src/`.
- **CI equals local.** fmt, clippy `-D warnings` and test, all `--locked`.

## Definition of done

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

All three pass locally before a task is done; CI runs the same three (see [build-ci.md](build-ci.md)).

## New workspace checklist

1. Root `Cargo.toml`, `clippy.toml`, `rustfmt.toml` from [templates.md](templates.md).
2. First crate at `crates/<name>/` with the member template.
3. `.github/workflows/ci.yml` from [build-ci.md](build-ci.md).
4. `.gitignore` contains `/target`; `Cargo.lock` is committed.
5. Run the definition of done.

## New crate checklist

1. `crates/<name>/Cargo.toml` from the member template; add it to `members` (or rely on the `crates/*` glob).
2. Add any new dependency to root `[workspace.dependencies]` first.
3. `src/lib.rs` re-exports only the public surface; `src/main.rs` only for binaries.
4. `tests/<capability>.rs` for each behaviour added.
