---
paths:
  - "**/*.rs"
  - "**/Cargo.toml"
---
# Cargo build dirs: one per worktree

Parallel sessions that share one target dir block on its lock and rebuild each other's artifacts.

- MUST give every checkout and worktree its own target dir. Default `target/` already is.
- NEVER export `CARGO_TARGET_DIR` in a shell profile: env beats config and forces one shared dir.
- To build elsewhere (another disk), set `[build] target-dir` in an uncommitted per-worktree `.cargo/config.toml` with a unique path. Setup: `stds-rust` skill, build-ci.md.
- A worktree nested inside another checkout (e.g. `.claude/worktrees/<name>/`) inherits the parent's `.cargo/config.toml`, so it shares that target unless it has its own.
- Before building in a new worktree, check `cargo metadata --format-version 1 --no-deps` → `target_directory` is not another worktree's.
