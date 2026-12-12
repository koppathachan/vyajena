# Layout

## Workspace tree

```
Cargo.toml              workspace root: [workspace], [workspace.package], [workspace.dependencies], [workspace.lints]
Cargo.lock              committed
clippy.toml             allow unwrap/expect in tests
rustfmt.toml            edition only
.github/workflows/ci.yml
crates/
  engine/               library: domain modules
    Cargo.toml
    src/
      lib.rs            pub mod per domain; re-exports
      blobs/
        mod.rs          the domain's public surface
        store.rs        private implementation
        error.rs        BlobError (thiserror)
      auth/
        mod.rs
        token.rs
    tests/
      support/mod.rs
      blob_upload.rs
      auth_tokens.rs
  server/               binary: wiring, config, tracing init, anyhow at the edge
    Cargo.toml
    src/
      main.rs
      lib.rs            optional: lets tests/ drive the server in-process
      config.rs
    tests/
  ffi/                  only if needed: unsafe glue over core, no logic
```

Binaries stay thin: parse config, init tracing, build domain objects, run. Logic lives in library crates or the binary's `lib.rs` so `tests/` can reach it.

## Organise by domain

- One module per domain or feature (`blobs`, `auth`, `invites`, `push`), each a folder with `mod.rs`.
- NEVER top-level layer modules: `models/`, `handlers/`, `services/`, `db/`, `utils/`, `helpers/`, `common/`.
- Inside a domain, split by concern freely (`store.rs`, `wire.rs`, `error.rs`); those files are private.
- A server with one service per domain has one module per service, owning its handler, storage and types.
- Shared types used by several domains go in their own small domain module (`ids`, `limits`), not a grab-bag.

Example: adding blob storage to a server crate.

```
Right                       Wrong
src/blobs/mod.rs            src/models/blob.rs
src/blobs/store.rs          src/handlers/blob.rs
src/blobs/error.rs          src/db/blobs.rs
```

## Public surface

```rust
// src/blobs/mod.rs
mod error;
mod store;

pub use error::BlobError;
pub use store::{BlobId, BlobStore};
```

- `lib.rs` lists `pub mod blobs;` and nothing from inside it.
- Items other domains need are `pub`; items only this crate needs are `pub(crate)`; the rest are private.
- Other domains `use crate::blobs::BlobStore`, never `crate::blobs::store::...`.

## Module to crate extraction

Extract when a second crate (another binary, an FFI crate, a CLI) needs the domain, or when compile time demands it.

1. `crates/<domain>/` with the member `Cargo.toml` template.
2. Move `src/<domain>/` to `crates/<domain>/src/`; `mod.rs` becomes `lib.rs`.
3. Move its tests from the old crate's `tests/<capability>.rs` into `crates/<domain>/tests/`.
4. Old crate: `<domain> = { path = "../<domain>" }` in `[dependencies]` (or via `[workspace.dependencies]`), then `use <domain>::...`.
5. The public API does not change; if it must, it was leaking internals.
6. Run the definition of done.
