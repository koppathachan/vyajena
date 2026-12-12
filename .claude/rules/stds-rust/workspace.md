---
paths:
  - "**/*.rs"
  - "**/Cargo.toml"
---
# Rust workspace and layout

- MUST keep one Cargo workspace at the repo root: `resolver = "3"`, members under `crates/`.
- MUST set `edition = "2024"` and `publish = false` in `[workspace.package]`; members inherit with `edition.workspace = true` and `publish.workspace = true`.
- MUST declare every third-party version once in `[workspace.dependencies]`; members use `dep = { workspace = true }`, adding `features` locally if needed.
- MUST set `lints.workspace = true` in every member `Cargo.toml`.
- MUST organise code by domain: one module per domain (`blobs`, `auth`), never top-level layer modules (`models/`, `handlers/`, `db/`, `utils/`).
- MUST expose a domain only through the `pub` items of its module root; keep internals `pub(crate)` or private.
- NEVER reach into another domain's private submodules; go through its public surface.
- Extract a domain to its own crate under `crates/` when a second crate needs it; its `pub` API moves unchanged.
- MUST commit `Cargo.lock`.
- Full templates and layout: the `stds-rust` skill.
