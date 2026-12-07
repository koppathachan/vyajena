# Design

## The gap

`welcome-recovery` lets a device the server counts as a member, but that never built
the group locally, ask to be added again (`Keys.RequestReadd`). It is lobby-only:

| Layer | Lobby-only fact |
|---|---|
| core scan | `engine/mod.rs` "no group at start" gates on `store.group()?.is_none()`; `check_wedged` is all `store.group()`/`MAIN_CHAT` |
| wire | `RequestReaddRequest` has no `group_id` |
| server | `readd::is_member` is `WHERE g.kind = 'system'`; `request_readd` targets `messaging::group_row` (the system group) |

Everything below the entry point is already group-generic: `pi_removes` is keyed by
`(device_id, group_id)`; `inactivity::active_members(group_id)` / `set_proposed(group_id)`;
`RejoinNotice` already carries `group_id`; and the server is the sole external sender of
every group, DMs included (`mls/group.rs::create_dm`), so it can propose the Remove that a
member then commits.

## Why re-add works in a DM

Re-add = the server proposes an external Remove of the stuck leaf, a helper device commits
that Remove together with a fresh Add (new KeyPackage) + Welcome. In a DM only the stuck
user's own devices may remove its leaf, or a server Remove may — and the stuck user's only
live device is the stuck one, so the server Remove is required and the mechanism is the one
that works. The helper (committer) may be either DM member: DM commit authority lets a
member Add either user's devices and commit a server Remove.

## Decisions

- **Scope:** DMs and named groups, same automatic + silent re-add as the lobby
  (welcome-recovery D6, owner 2026-11-16), same per-device daily limit
  (`MAX_READD_REQUESTS_PER_DAY`, counted per device across all groups — it only bounds a
  commit loop). No new policy: the peer re-adding a stuck DM device is already allowed by
  DM commit authority; this automates it.
- **Detecting a stuck DM/named group (core):** a chat row exists but `mls::group::load`
  returns `None` for its `group_id` — the core believes it is in the chat but holds no
  group state, so it cannot send. This is distinct from a DM that merely waits for the
  *peer*: there the core *has* the group and only the peer's leaf is missing
  (`sendable_group`/`dm_has_peer` already handle that, and must stay untouched). Asked once
  per start and once per refused Welcome per group; the server gates with the real answer
  (`NotAMember` / `WelcomeQueued` / `AlreadyWaiting` / `LimitReached` / `Asked`).
- **`group_id` on the wire:** empty = the lobby (back-compatible: an old core sends none and
  the server reads it as the system group; an old server answers `Unimplemented` and the
  core waits as before).
- **Authority:** `can_readd` and `on_rejoin_notice` use the DM rule (helper is either DM
  member, not the stuck device) for a DM, and keep the admin/own-user rule for the lobby and
  named groups. `Job::Readd` operates on the named group (`self.dms.get(group_id)`), not only
  `self.group`.

## Security

No new capability: the server could already propose Removes in a DM (external sender,
inactivity), and a DM member could already Add the peer's devices. The change only lets a
stuck DM device trigger that path for itself, rate-limited, with the same certificate check
against the pinned identity key the re-adding device already enforces. Keys never leave the
core; the Welcome rides in the same `COMMIT` envelope as today.

## Tests

- server (`server/tests`): a DM member that is stuck (a Welcome queued / unusable) asks with
  its DM `group_id` → `Asked`; a non-member of that DM → `NotAMember`; the per-device limit
  still bounds it; the peer (not an admin) receives the rejoin notice for the DM.
- client/bridge (`client/tests`): a device whose DM Welcome it could not use ends up re-added
  by the peer with no user action, and a message it was holding goes to accepted; a DM that
  only waits for the peer does NOT trigger a self re-add.
