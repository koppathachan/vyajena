# Test-suite speed investigation (2026-12-06)

Measured on current `origin/main` (`737cdb4`), this Mac, worktree
`vyajena2-wt/test-speed`, against the shared external-disk cargo target
`/Volumes/Crucial X9/cargo-target/vyajena2`. Numbers are wall-clock from
`/usr/bin/time`. **Measure, don't guess** — every figure below is from a real run.

> Status: Rust compile/link profiled, two root causes confirmed, and the R2
> debuginfo before/after measured (see R2). R1 (worktree config) and R2
> (line-tables-only) are implemented on this branch; R3 (consolidation) is drafted
> in OpenSpec `faster-tests`, pending owner sign-off.

## TL;DR — where the time goes

The test suite is **compile/link-bound, not run-bound**. Rebuilding the ~142
integration-test binaries after a workspace-lib edit is the dominant cost, and on
this Mac the limiting resource is **IO to the external SSD, not CPU** (a warm
relink spends ~85 s of CPU inside ~300 s of wall). Two root causes:

1. **New worktrees silently do a full cold build (~20 min, +20 GB local target).**
   `.cargo/config.toml` (which points builds at the shared target) is git-ignored,
   so `git worktree add` never copies it. A fresh worktree therefore ignores the
   54 GB shared cache and compiles everything from scratch into its own `./target`.
2. **Any workspace-lib edit re-links all 148 test binaries (~20–27 min).** Rust
   integration tests are each a separate crate/binary; changing `protocol`,
   `client`, `server`, or `bridge` forces every dependent test executable to be
   re-codegen'd and re-linked. Linking is serial-ish and IO-heavy on the external SSD.

## Measured numbers

| Scenario | Command | Wall | What happened |
|---|---|---|---|
| Fresh worktree, **no** shared-target config (today's default) | `cargo test --workspace --no-run` | **1223 s (20m23s)** | 366 crates compiled cold into a local 20 GB `./target`; shared cache unused |
| Fresh worktree, **with** config (cache reused) | `cargo test --workspace --no-run` | **1613 s (26m52s)** | only 5 workspace libs recompiled (path changed); **148 test executables re-linked**; all third-party deps reused from shared cache |
| Warm incremental, with sibling thrash | `cargo test -p client --no-run` | **353 s (5m52s)** | 3 libs recompiled (client + protocol/server — sibling worktree thrash, see note) + 51 client test bins re-linked |
| **Clean relink, `debug = 2`** (disk quiet, no thrash) | `touch client/src/lib.rs && cargo test -p client --no-run` | **302 s (5m02s)** | only `client` recompiled + 50 test bins re-linked; **user+sys CPU = 85 s** → ~217 s is external-SSD IO wait |
| **Clean relink, `debug = "line-tables-only"` (R2)** (disk quiet) | same | **263 s (4m22s)** | **~13 % / 39 s faster**; CPU unchanged (54.7 s user), so the saving is less debug data written to `.o` files on the external SSD |
| Run phase, client crate (partial) | `cargo test -p client` | **~5 min projected** | measured 22/50 bins in 131 s wall = 73 s pure test + ~57 s overhead (process spawn + in-process server spin per bin); extrapolates to ~300 s for all 50 |
| Full run phase | `cargo test --workspace` | not separately measured | run phase is minutes, an order of magnitude under the 20–27 min compile/link — so **compile/link is the target, run phase is secondary** |
| Flutter widget tests | `flutter test` | **~103 s** | 400 tests over a fake core (no Rust); fast, not a bottleneck |

**Cross-worktree thrash (observed live).** Workspace-crate artifacts are keyed by their
absolute source path, so when two worktrees build into the one shared target they
invalidate each other's `protocol`/`client`/`server`/`bridge`/`pbgen` artifacts. During the
`cargo test -p client` relink above, `protocol` and `server` were rebuilt even though only
`client` was touched — a sibling session's build had re-stamped them from its own worktree
path moments earlier. Net effect for this worktree-heavy team: workspace libs rarely stay
warm across sessions; third-party deps do. (A per-worktree target-dir — see R1 — removes the
thrash entirely, at the cost of not sharing third-party builds. A middle path: one shared
target used by one builder at a time, which is already the team's "serialize builds" rule.)

Note the counter-intuitive result: the *warm* build (1613 s) was **longer** than the
*cold* build (1223 s). The cold build parallelizes compilation across cores; the warm
build does almost no compilation and is a near-serial wall of 148 links + external-disk
IO. And the clean relink above spends only 85 s of CPU in 302 s of wall — so the real
limiter is **writing/reading build artifacts on the external SSD**, with link codegen on
top, not CPU-bound compilation. Both the per-binary fan-out (R3) and anything that
shrinks what is written (R2 on CI, where debuginfo is embedded) attack this.

### Suite shape (current main)

- Integration-test **binaries**: client 50, server 52, bridge 25, protocol 15 = **~142**
  (148 executables incl. lib unittests).
- Test **functions**: ~853 Rust (321 `#[tokio::test]`, 232 multi-thread) + 396 Flutter.
- Test executables vary widely by how much code each links: **client test bins span
  ~1–57 MB, mean ~30 MB** (43 ≈ 1.28 GB total); the size is monomorphized generics +
  statically-linked openmls/tonic/prost/rusqlite/image/rsa/opus, **not** debug info.
  (An earlier "~56 MB each" figure measured only the largest binaries — misleading.)
- **macOS keeps debug info *out* of the executable** (`split-debuginfo = "unpacked"`,
  the dev default): the test bins have no `__DWARF` segment, just `OSO` references to
  `.o` files. So on macOS trimming `debug` shrinks the `.o` files (less SSD IO), not
  the linked executable — the modest 13 % R2 win above. On Linux/CI debuginfo *is*
  embedded, so R2 shrinks the binaries and helps more there (see CI section).
- `Cargo.toml` already sets `opt-level = 3` for the slow crypto/codec crates
  (rsa, num-bigint-dig, image*, opus-pure) — good, keep.
- Cold per-binary cost (from `cargo --timings`): server test units ~110–145 s each;
  `bridge` lib 330 s (its generated `frb_generated.rs` is huge).

## Recommendations (ranked by win ÷ effort)

### R1 — Give worktrees the shared-target config. **IMPLEMENTED. ~20 min + 20 GB saved per worktree.**
Today every new worktree that forgets to copy `.cargo/config.toml` eats a 20-min cold
build and 20 GB. **Done on this branch:** a `make worktree NAME=<name>` target that runs
`git worktree add … origin/main && cp .cargo/config.toml …`, plus a "Working with
worktrees" note in `README.md` and `CLAUDE.md`. Verified: `make -n worktree` expands
correctly and `cargo metadata` in a config-equipped worktree reports the shared
`target_directory`. (Rejected the committed-relative-`target-dir` alternative — it would
change the shared-target layout for everyone and needs its own owner decision.)
Risk: none (config-only). Win: removes the single biggest surprise cost for this team's
worktree-heavy workflow.

### R2 — Trim dev debuginfo. **IMPLEMENTED + measured. Modest local win, bigger on CI.**
Added to `Cargo.toml`:
```toml
[profile.dev]
debug = "line-tables-only"   # keep file:line in panics/backtraces, drop full debug info
```
**Measured before/after** (clean relink, disk quiet, `touch client/src/lib.rs &&
cargo test -p client --no-run`): **302 s → 263 s, ~13 % / 39 s** faster. CPU was
unchanged, so the gain is less debug data written to `.o` files on the external SSD.
The **executables did not shrink** — macOS `split-debuginfo = "unpacked"` never put
debug info in them. So this is a **modest local win**; the larger payoff is on
**Linux/CI**, where debuginfo is embedded and `line-tables-only` shrinks the binaries
and the link itself (see CI section). Verified task 1.3: panics still print `file:line`
and `RUST_BACKTRACE=1` shows file:line in frames under `line-tables-only`. Risk: low
(full `lldb` variable inspection reduced; rarely used in this test-driven workflow).

### R3 — Consolidate test binaries per crate. **IMPLEMENTED + measured. The decisive win.**
Each crate's `tests/*.rs` moved into `tests/<crate>/<area>.rs` modules under one
`tests/<crate>.rs` harness (`#[path]` because a crate-root file resolves `mod x` in its
own dir, not a subdir). Integration binaries went from **~142 → 11** (four crate harnesses, three bridge host peers
`app_peer` / `app_peer_images` / `app_peer_closed_dm` which stay separate because `run.sh`
builds them by `--test <name>`, and four `server` log-capture tests — `invite_logs`,
`private_logs`, `push_end_to_end`, `push_provider` — kept separate because they call
`tracing::subscriber::set_global_default`, which may run only once per process and clashed
when co-resident). **Measured**: a client core edit
(`touch client/src/lib.rs && cargo test -p client --no-run`) dropped from **263 s / 50
binaries → 42 s / 1 binary (~6.2×)**. The `// spec:` tags stay on the functions (moved into
modules); shared `tests/support/` (+ server's `push_support/`) is declared once per harness
and referenced as `crate::support`. Two breakages the apply caught and fixed: rustfmt import
ordering after the `support::` → `crate::support::` rewrite, and a relative
`include_str!("../src/…")` in a moved server test needing an extra `../`.
Spec: OpenSpec change `faster-tests` (D2). The static isolation scan (`set_var`,
`process::exit`, `static mut`, fixed-port binds) was clean, but the full `cargo test
--workspace` run caught a case it missed: four `server` tests call
`set_global_default`, which panics on the second call per process — hence keeping them
as separate binaries. Lesson: run the whole suite, not just a static scan, to find
process-isolation assumptions.

### R4 — `cargo-nextest` for the run phase. **Easy, low risk; size the win after run-phase timing.**
nextest runs tests process-per-test across all binaries in parallel (cargo test runs binaries
mostly sequentially). Helps the *run* phase, not compile/link. Adopt once run-phase timing
[PENDING] shows it's worth it. Also nicer CI output and per-test timing.

### R5 — Faster linker (lld). **Moderate win, moderate setup.**
No `lld`/`mold`/`sccache` installed; macOS default `ld` is the linker. Installing LLVM `lld`
and setting `-C link-arg=-fuse-ld=lld` (dev profile only) typically cuts link time 2–4× —
directly attacks the bottleneck. Risk: toolchain dependency; must stay local-only (not CI
/Linux/host). Worth a spike if R2+R3 aren't enough.

## CI (GitHub Actions) impact

`.github/workflows/ci.yml` pays the same link-bound cost as local, in **two** jobs,
both on `ubuntu-latest` with `Swatinem/rust-cache@v2` and per-path change gating:
- **`rust`**: `cargo build --workspace --locked` then `cargo test --workspace --locked`
- **`lint`**: `cargo clippy --workspace --all-targets --locked -- -D warnings`

Both compile and link the full ~142-binary test set (`cargo test` and `--all-targets`
each build every test target), so CI pays the link tax twice per run. Neither uses
`--release`, so both inherit the **dev** profile.

| Rec | CI effect | Why |
|---|---|---|
| **R1** worktree config | **None** | CI does a fresh `actions/checkout` and relies on `rust-cache`; no worktrees, so the git-ignored-config / cross-worktree-thrash problem can't occur. Purely local. |
| **R2** `debug = "line-tables-only"` | **Helps, free (more than locally)** | Committed in `Cargo.toml` and CI builds dev → inherited with no workflow change. On Linux CI debuginfo is **embedded** in the objects/executables (unlike macOS's unpacked default, where the local win was only ~13 %), so trimming it shrinks the binaries → faster links in both jobs **and** a smaller `target/`, so `rust-cache` save/restore is faster and the cache stays under GitHub's 10 GB repo-cache ceiling longer. No deploy risk: `[profile.dev]` only — the server and app-store builds use release, untouched. |
| **R3** one binary per crate | **Biggest CI win, free** | Same committed change applies in CI; ~142 → ~6 binaries cuts linking and generic monomorphization in both the `rust` and `lint` jobs, and shrinks the cache. One-time cost: the first run after the change rebuilds, since `rust-cache` keys on `Cargo.lock`+toolchain (not file layout) so it restores but recompiles the restructured crates. |
| **R4** cargo-nextest | **Needs wiring, minor** | CI-specific: add `taiki-e/install-action` + swap `cargo test` → `cargo nextest run`, and keep a `cargo test --doc` step (nextest skips doctests). Run-phase only. |
| **R5** faster linker | **CI-specific extra lever** | On the ubuntu runners, install `mold` (e.g. `rui314/setup-mold`) + set `RUSTFLAGS` in the workflow env for a 2–4× link speedup, independent of local and of the server. Separate spike. |

Net: the two committed changes (R2, R3) pay off in CI with no workflow edits and no
risk to the release/deploy profiles; R1 is local-only.

## Notes / open items
- `integration_test/run.sh` builds `-p server` + one bridge peer test, then runs
  `flutter test integration_test` on-device. Its Rust side benefits from R1/R2 like the rest.
- `flutter test` (400 widget tests, fake core) ≈ 103 s — fast; the Flutter side is not a
  bottleneck. The whole speed problem is the Rust compile/link.
- The orphaned 20 GB local `./target` (from the no-config cold build) has been removed.
- R2's profile change invalidates the dev cache on the shared target (a one-time full
  rebuild for the next builder who has the edit). The before/after above was taken with
  the target held exclusively; sibling release builds (different profile hash) are
  unaffected.
- Not done here: R3 (one binary per crate) — the biggest structural win, drafted in
  OpenSpec `faster-tests`, pending owner sign-off (Q1). R4 (nextest, Q2) and R5 (linker)
  likewise deferred. Before/after numbers are single runs (n=1); treat as directional.

---
Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
