# Tasks: quiet-devices-self-rejoin

Three deliveries: server release (1–4), app release (5–8), then each group switches over
by itself. Needs `co-admins`, `undeliverable-handshakes`, `readd-prompt-once`, `cross-device-read-state` and `daily-use-fixes` archived
before this change is archived. No deploy step: the owner decides that.

## 1. Spikes (`spikes/`, results into design.md, then deleted)
- [x] 1.1 S1: OpenMLS 0.9.2 external commit: return after a pause, resync with an old leaf,
  two in a row, GroupInfo with `external_pub` from normal and external commits; measure
  the size a GroupInfo adds to a commit
- [x] 1.2 S2: Remove + GroupContextExtensions in one commit by a non-admin, through
  `PublicGroup` and a member; an extension carried through an admin-set change
- [x] 1.3 S3: what an app without `0xF0AA` does with an external commit
- [x] 1.4 S4: 20,000 queued messages on a Mac (not the Pi): count, deliver, expire

## 2. Proto and shared rules
- [x] 2.1 `.proto` changes named in the proposal; `buf lint`, `buf breaking`; `cargo run -p
  pbgen`; `PROTOCOL_VERSION` 7, new frames sent only to version 7 streams
- [x] 2.2 `protocol/`: `0xF0AA`, `PausedSet` encoding and parsing, `MAX_PAUSED_DEVICES`,
  `MAX_REJOIN_ATTEMPTS`, `MAX_DEVICE_NAME_BYTES`; fast tests for malformed, unsorted,
  duplicate and oversized sets (`device-pause/paused-list-in-the-group-context`)
- [x] 2.3 `protocol/`: one rule for changes of the paused list and one for external
  commits (design D3, D4), with a fast test per refusal (`self-rejoin/who-may-rejoin`,
  `self-rejoin/return-limit`, `group-membership/commit-authority`)

## 3. Server: no false prompts, longer limits
- [x] 3.1 `mark_undeliverable` raises no prompt and keeps the queued messages; a test that
  fails on today's code: the second device's queue fills while the admin and the first
  device are connected (`group-membership/inactive-devices-are-kept-out`)
- [x] 3.2 A stored queue length per device in place of counting on every send; defaults of
  design D10, the `commit_log_ttl` warning, `server/local.toml`
  comments (`server-runtime/effective-configuration-is-logged-at-startup`,
  `message-delivery/per-device-queues`, `message-delivery/expiry-and-gap-notice`)
- [x] 3.3 A backlog that spans a pause is delivered in order up to the pause
  (`message-delivery/commit-log`)

## 4. Server: pause, rejoin, quiet devices
- [x] 4.1 `MembershipUpkeep` from the sweep and on connect: quiet devices, revoked entries
  and entries past `pause_return_limit`, only in groups past the gate; `pause_enabled`;
  never the referee
- [x] 4.2 Accept or refuse pause commits; keep paused devices in the stored membership,
  presence, DM lookup and roster drift (`device-pause/a-paused-device-stays-a-member`)
- [x] 4.3 Accept external commits by the shared rule, with the authenticated device and
  revocation checks; Welcome, queue and cursor handling for a returned device
- [x] 4.4 Check and store `Envelope.group_info`; `Keys.GetRejoinInfo`
  (`self-rejoin/fresh-group-state-for-a-returning-device`)
- [x] 4.5 `RequestReadd` accepts a paused device, and past the limit sends the notice only
  once the entry is marked; hidden game group follows its parent
- [x] 4.6 `Devices.ListMyDevices`, `Admin.ListQuietDevices`, `Admin.NudgeDevice`,
  `Admin.EvictDevice`, each with its permission and limit tests
- [x] 4.7 One full-path test: pause, return while everyone else is offline, send

## 5. Core
- [x] 5.1 List `0xF0AA` in every KeyPackage and leaf; send the GroupInfo with each commit
  after which every leaf lists it, the last upgrade included
- [x] 5.2 Commit pauses, approval marks and entry drops on `MembershipUpkeep`; add the
  entry drop to every eviction, for a removed person all their entries; a lost race commits nothing twice
- [x] 5.3 Self-rejoin step: backlog first, checks on the GroupInfo and every certificate,
  retry, fallback, held messages, history request
  (`self-rejoin/a-device-returns-without-help`)
- [x] 5.4 Helper re-add without a tap, only for a device in the core's own copy
  (`group-membership/approved-devices-return-without-a-person`)
- [x] 5.5 Paused devices in member lists, pickers and game group sync
- [x] 5.6 Device names: guess, share between own devices only, rename; a test that no
  `Profile` carries one
  (`read-state-sync/device-names-stay-between-a-users-own-devices`)
- [x] 5.7 Logout record and the later revoke
  (`client-runtime/logout-clears-local-state-and-returns-to-first-run`)
- [x] 5.8 `BLOB_TTL` 30 days, with the media cache and upload retry checked against it
- [x] 5.9 Full-path tests against the real server: return alone; resync after a missed
  commit; two returns racing; evicted device refused; return past
  the limit agreed by an own device; two-person group stays whole

## 6. Referee
- [x] 6.1 `refereed` lists `0xF0AA`, follows pauses and self-rejoins in a game group, and
  keeps the game's players (Pipopipette and Vyrds)

## 7. Bridge and app
- [x] 7.1 Bridge calls and events; `flutter_rust_bridge_codegen generate`
- [x] 7.2 Remove the re-add dialog; the remaining question is a notification and an entry
- [x] 7.3 Your devices: names, last seen, paused, rename (`app-ui/your-devices`)
- [x] 7.4 Quiet devices list with Nudge, Evict and offline dismiss
  (`device-pause/quiet-devices-list`)
- [x] 7.5 Return setting in group info; coming-back banner; offline logout text
  (`app-ui/return-setting-in-group-info`,
  `self-rejoin/a-waiting-return-never-blocks-the-user`)
- [x] 7.6 Nudge text built on the phone, iOS extension and Android
- [x] 7.7 Simulator run with two devices: pause, return, rename, evict

## 8. Rules and docs
- [x] 8.1 `openspec/config.yaml`: state both new rules in the invariants;
  `docs/architecture-decisions.md`: "Membership, deliverability and validity", the commit
  rule, D4 of `membership-liveness-split`, the limits table
- [x] 8.2 Replace the two renamed requirement titles in code comments, `// spec:` tags and
  open changes; correct "7-day" in `activity-pet: The pet can die and be chosen again`
- [ ] 8.3 (text written, waits for the owner) `docs/privacy-policy.md` and
  `app/store/privacy.md`: undelivered messages and pictures are kept at most 30
  days, not 7; the owner approves the text before the server release
- [x] 8.4 `cargo nextest run --workspace`, clippy, fmt, `flutter analyze`, `flutter test`,
  `openspec validate quiet-devices-self-rejoin --strict`
