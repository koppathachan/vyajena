---
paths:
  - "**/*.rs"
  - "**/Cargo.toml"
---
# Rust logging

- MUST log with `tracing` (`info!`, `warn!`, `#[instrument]`); NEVER `println!`/`eprintln!` in library code.
- MUST use structured fields: `info!(user_id = %id, bytes = payload.len(), "message received")`.
- MUST log identifiers, counts, sizes and durations only.
- NEVER log message content, payloads, request bodies, keys, tokens, passwords or secrets, at any level.
- MUST mark `#[instrument]` with `skip(...)` or `skip_all` for arguments carrying content or secrets.
- MUST install the subscriber (`tracing-subscriber` with `EnvFilter`) once, in the binary only.
