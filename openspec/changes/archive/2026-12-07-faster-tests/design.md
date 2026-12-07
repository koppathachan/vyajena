# Design

## Context

Evidence: `docs/test-speed-investigation-2026-12-06.md`. The build is
link-bound: ~142 test binaries, ~56 MB each, re-linked on every workspace-lib
change; `cargo test --workspace --no-run` ≈ 27 min, a one-crate relink ≈ 6 min.
Run phase is minutes. So every decision below targets link cost and cache reuse.

## Decisions

### D1 — `debug = "line-tables-only"` for the dev profile
Full `debug = 2` is the dev default and is why each test binary is ~56 MB; the
linker processes all of it. `line-tables-only` keeps `file:line` in panics and
backtraces (what this test-driven workflow actually reads) and drops the rest,
shrinking binaries and link time. Rejected: `debug = 0` (loses panic line
numbers), `split-debuginfo = "unpacked"` alone (already the macOS dev default;
does not remove the debug *data* the linker must emit). Keep the per-package
`opt-level = 3` overrides — they fix slow crypto/codec *runtime*, an orthogonal
concern.

### D2 — One test binary per crate (biggest structural win)
Rust compiles each `tests/*.rs` as its own crate, so the lib's generics
(tonic/prost/openmls) are monomorphized and linked once per file. Collapsing a
crate's files into modules of one `tests/<crate>.rs` makes that cost once per
crate. Blast radius of a lib edit drops from ~142 relinks to ~11 (four crate
harnesses + three bridge host peers + four isolated `server` log-capture tests);
measured, a `client` core edit went from a 263 s / 50-binary relink to 42 s / 1 binary. The `// spec:` tags stay on the
functions, and the harness uses `#[path = "<crate>/<area>.rs"]` because a
crate-root file resolves `mod x` in its own directory, not a subdir. Exception:
`bridge`'s `app_peer`, `app_peer_images` and `app_peer_closed_dm` are the
integration-test hosts driven by `run.sh` `--test <name>`, so they stay separate
`#[ignore]`d binaries. Risk: a test that depended on process isolation
(process-global state, a `set_var`, a `std::process::exit`) could interact with
siblings once co-resident; the apply step checks for these (most tests here
already run many per binary). Two breakages the apply caught: a relative
`include_str!("../src/…")` in a moved server test needed an extra `../`; and four
`server` tests call `tracing::subscriber::set_global_default` (once-per-process),
which the full test run exposed — they are kept as separate binaries. The static
grep did not find the latter, so the full `cargo test --workspace` is the real check.

### D3 — Worktrees share the cargo target
`.cargo/config.toml` holds an absolute mac path and is git-ignored on purpose
(committing it would break Linux/Pi/CI). So `git worktree add` yields a worktree
with no config → cold build into a local 20 GB `./target`. A `make worktree`
target copies the config in; the worktree note makes it the standard step.
Rejected: committing a relative `target-dir` (changes the shared-target layout
for everyone, needs its own owner decision); an env var in CI (CI uses its own
cache and is unaffected).

```mermaid
flowchart TD
  A[git worktree add] --> B{.cargo/config.toml present?}
  B -- no (today) --> C[cold build into local ./target<br/>~20 min, +20 GB internal]
  B -- yes (make worktree copies it) --> D[build into shared external target<br/>reuses cached deps]
```

### D4 — Not adopting cargo-nextest here (deferred)
nextest speeds the *run* phase (process-per-test, parallel across binaries), but
run phase is already minor versus link. Adopting it adds a toolchain dependency
and CI wiring. Deferred to a later change once D1–D3 land; see Q2.

### CI impact (GitHub Actions)
`ci.yml` runs the dev profile in two jobs (`rust`: build + test; `lint`:
clippy `--all-targets`), both with `Swatinem/rust-cache`, both linking the full
test-binary set. D1 and D2 are committed in `Cargo.toml` / the crate layout, so
CI inherits them with no workflow change: smaller, fewer binaries → faster links
in both jobs and a smaller cache (faster save/restore, less eviction under
GitHub's 10 GB cache ceiling). No release-profile or deploy change (the Pi server
and app-store builds use release). D3 is local-only (CI uses its own cache, no
worktrees). D4 (nextest) would need CI wiring and is deferred. A faster linker
(mold via `RUSTFLAGS` on the ubuntu runners) is a separate CI-only lever, not in
scope here.

## Questions for the owner
- **Q1 (D2):** OK to collapse the per-file `tests/` layout into one harness per
  crate? It trades the current one-file-per-area convention (and
  `CLAUDE.md`/`config.yaml` wording "tests live in each crate's tests/ folder")
  for a ~5–10× smaller relink blast radius. Tags and public-API-only testing
  are preserved; only the file granularity changes.
- **Q2 (D4):** Adopt `cargo-nextest` as the local/CI runner in a follow-up
  change, or leave `cargo test` as is?

## Verification note
These requirements are build-configuration, not product behavior, so like the
`ci-release` change they are verified by the build setup and a check rather than
a `// spec:`-tagged product test: D1 by `cargo test` still printing `file:line`
on panic and by measured binary size; D2 by `cargo test -p <crate> --no-run`
listing one executable per crate (plus the host peers) and by `run.sh` still
resolving `app_peer`; D3 by `cargo metadata` in a `make worktree` worktree
reporting the shared `target_directory`.
