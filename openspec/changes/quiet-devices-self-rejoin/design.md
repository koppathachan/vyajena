## Context

Three facts about a device are kept apart since `membership-liveness-split`
(2026-12-12): membership, deliverability and validity. That stopped small groups from
collapsing when a phone went offline. It also left two costs, both accepted then:

- a quiet device's leaf stays, so every new epoch is still encrypted to it (D4 there);
- a device that falls behind needs another person's device, and a tap, to get back.

On 2026-12-28 the owner's phone showed three re-add dialogs. The server log and database
show that no device had fallen out. A linked device was marked undeliverable, by
elimination because its queue filled, and `mark_undeliverable` in
`server/src/messaging/write.rs` then calls `readd_prompts` for every open group that is
not a DM. The specs disagree about it:
`direct-messages: Inactivity across groups` forbids a prompt for a quiet device, while
`group-membership: Admin is told when a member goes inactive` asks for one. This change
settles it: no prompt.

MLS has a standard way for a device to add itself: the external commit (RFC 9420,
section 12.4.3.2). RFC 9420 section 16.6 also advises evicting members that are offline
too long, because they weaken forward secrecy.

## Goals / Non-Goals

**Goals**
- No dialog because a device went quiet, filled its queue or came back.
- A quiet device cannot read messages sent after its pause.
- A device that was never evicted or revoked returns alone.
- A paused device still counts as a member everywhere a person looks.
- The server alone cannot let a stranger in.

**Non-Goals**
- Replacing Revoke for a lost or stolen phone.
- Giving a returning device the messages sent during its pause. `device-history-sync`
  may do that from the user's own other device.
- Erasing messages already stored on a quiet device (`remote-wipe-on-revoke`).
- Hiding membership from the server (`roster-of-record`).

## Decisions

### D1. A pause is a member's commit, never a server Remove
The server knows who is quiet, so it asks: `MembershipUpkeep` to connected members. A
member's device commits a Remove of the leaf and, in the same commit, records the device
as paused.

- Why not the server's external Remove: a client cannot tell "quiet" from "revoked", and
  it would let a hacked server evict people under the name of inactivity. With D1 the
  worst it can cause this way is a pause, which the device undoes itself.
- The server accepts the commit only for a device that is quiet at that moment. A device
  that connects in between is not paused.

### D2. The paused list lives in the group context (`0xF0AA`)
Every client must reach the same answer to "may this device come back?", or the group
forks. A list held by the server, or sent as a chat message, can differ between phones.
The group context is agreed by MLS itself.

- Extension type `0xF0AA`, holding a `PausedSet`: `auto_return`, and one entry per paused
  device with its serialized device certificate and `needs_approval` (D15), sorted by
  device id, no duplicates.
- Absent means: nobody paused, `auto_return` on.
- At most `MAX_PAUSED_DEVICES` (256) entries; past that no further device is paused.
- **S2 result:** a non-admin's single commit with the Remove and the new context is
  accepted by `PublicGroup` and by members, and survives a later admin-set change. OpenMLS
  demands that the context also carries `RequiredCapabilities` naming every private
  extension in it, as `with_admin_set` already does for `0xF0A1`.
- The server can read it. It learns nothing new: it already knows every device's groups.

### D3. Who may change the paused list
| Change | Who | Checked by |
|---|---|---|
| Add an entry, with the Remove of that leaf in the same commit | any member | shape: all; "is quiet": server |
| Drop an entry | an admin; the device's own user; any member for a device that has a leaf again or that the server reports revoked | the server; clients check the shape |
| Set `needs_approval`; never clear it | any member | shape: all; "past the limit": server |
| Change `auto_return` | an admin of the group; nobody in a DM | server and clients |

**An eviction must also drop the entry.** A commit that removes the leaf of a device with
an entry, and is neither a pause nor that device's own rejoin, is refused unless it drops
the entry. Otherwise a device that returned and was then evicted could use the old entry
to come back. Removing a person must drop the entries of all their paused devices for the
same reason. Only the server enforces that part: a revoked device's leaf may go while the
user's other devices stay paused, and a client cannot tell that case apart.

### D4. Return by external commit
```mermaid
sequenceDiagram
  participant P as Returning device
  participant S as Server
  participant M as Members
  P->>S: Connect
  S->>P: messages and commits still held
  P->>S: Keys.GetRejoinInfo(group_id)
  S->>S: not revoked, and has an entry or a leaf?
  S->>P: GroupInfo + ratchet tree of the current epoch
  P->>P: check group id, epoch, signer, every certificate
  P->>S: COMMIT (external commit)
  S->>S: check the same rule, sequence it
  S->>P: Accepted
  S->>M: COMMIT
  M->>M: check the same rule, merge
```

The rule, in `protocol/` and applied by the server and by every client:

1. every leaf of the group lists `0xF0AA` (D6);
2. the commit holds one ExternalInit and at most one Remove, nothing else;
3. the new leaf's certificate verifies against the user's pinned identity key;
4. and one of:
   - **return**: the device has an entry with the same certificate, no leaf, is not past the
     limit (D15), and
     `auto_return` is on, or the group is a DM, or the device belongs to an admin;
   - **resync**: the device has a leaf with the same MLS key, and the Remove is of it.

Only the server can check that the device is not revoked, and that the committing device
is the authenticated one. An admin's own device may return whatever the setting; otherwise
a group whose admins are all paused could never let anyone in.

**S1 result:** OpenMLS 0.9.2 does all of it. A paused device returned over its old stored
state, exchanged messages both ways, and reloaded from storage; it could not read a
message sent during the pause, before or after its return. A second device resynced in the
next epoch from the GroupInfo of the first one's external commit, and was in the tree
once. A used GroupInfo was refused with `WrongEpoch`.

**OpenMLS checks no permission.** In the same trial a stranger with the GroupInfo joined,
accepted by server and members alike. The rule above is the only barrier, so it is needed
on both sides before any GroupInfo is served.

A lost race is normal: `STALE_EPOCH`, fetch the new GroupInfo, try again.

### D5. Where the GroupInfo comes from
An external commit needs the current epoch's GroupInfo with its `external_pub`. Only a
member can make one, and it is valid for one epoch. So every `COMMIT` in a gated group
carries `Envelope.group_info` for the epoch it creates. The server keeps the newest one
and adds its own copy of the tree when it serves it.

- The server checks what it can: epoch, group context, confirmation tag, signature. It
  cannot check `external_pub`. A dishonest member can upload a bad one, and self-rejoin
  then fails until the next commit. D8 is the fallback.
- OpenMLS 0.9.2: `create_group_info(true)` on the commit builder returns such a GroupInfo
  together with the commit.
- **S1 result:** it is 246 bytes when the commit adds nobody. When it adds someone, the
  Welcome needs the tree and OpenMLS puts the same tree into the GroupInfo. Commit, Welcome
  and GroupInfo were then 22 kB for 20 devices, 59 kB for 60 and 143 kB for 150, against
  a limit of 262 kB per envelope. Credentials in the trial were 250 bytes.

### D6. The gate: every leaf lists `0xF0AA`
An app that does not know external commits refuses one and is stuck in the old epoch. As
with `0xF0A6` (co-admins), the capability is listed in every KeyPackage and leaf, and a
group uses pause and self-rejoin only while every leaf lists it. Once a group carries the
extension, a leaf without the capability cannot be added.

- **A quiet device on an old app holds its whole group back.** It cannot be paused,
  because its old app could not come back. The quiet devices list says so, and Evict or
  Revoke clears it.
- **S2/S3 result:** OpenMLS itself refuses to commit the extension while a leaf lacks the
  capability, even a leaf it removes in that commit. An app of today stalls the group with
  "a commit from a non-member" (`client/src/engine/mod.rs`), so the gate is required for
  external commits too, where OpenMLS does not enforce it.
- The game referee's device is a member of hidden game groups. It needs the update too.
- Until the gate opens, D8 applies.

### D7. No resumption key
RFC 9420 suggests proving earlier membership with a resumption PSK. Every member must
then hold that old epoch's secret. A member who joined after the pause does not, could
not process the commit, and would fork. The entry's pinned certificate and MLS key do the
job instead: only the holder of that device's private key can use it.

### D8. Before the gate, and as fallback: automatic re-add by a helper
A stuck device asks (`Keys.RequestReadd`) as today. The helper's core now commits the
Remove and Add without a tap, if its **own** copy of the group holds that device's leaf or
its paused entry that needs nobody's agreement. If it holds neither, the server's word is
not enough and the app shows one prompt, as a notification, never as a dialog over the
chat.

### D9. What a returning device can still read
```
day 0        day 30          day 35
last seen    paused          returns
|--- kept, readable ---|--- never readable ---|--- live ---|
```
- Messages queued before the pause stay queued until their own 30-day expiry. Marking a
  device quiet no longer deletes them.
- Reading them needs every commit since day 0, so commits must outlive the longest
  message: `commit_log_ttl` 60 days = 30 quiet + 30 expiry.
- The core works through the backlog first and rejoins afterwards, because joining
  replaces the old group state.

### D10. Limits
| Setting | Today | New default | Note |
|---|---|---|---|
| `queue_cap` | 1,000 | 20,000 | about 14 MB per full queue at today's average size |
| `queue_entry_ttl` | 7 days | 30 days | |
| `inactivity_timeout` | 7 days | 30 days | also the time until a pause |
| `dedup_min_retention` | 7 days | 30 days | must cover `queue_entry_ttl` |
| `commit_log_ttl` | 30 days | 60 days | D9 |
| `BLOB_TTL` | 7 days | 30 days | `blob_ttl` in the config, and a constant the app uses too |

**S4 result** (this trial ran on the owner's Mac, not on the Pi, with the server's tables
and settings, 704-byte messages and 19 queues of 20,000): counting one full queue takes 4.5
ms, and the server counts every recipient's queue on every send, so a send to 19 full
queues took 87 ms. Delivering and acknowledging 20,050 messages took 0.9 s, and expiring all
18 remaining queues at once 0.8 s. The Pi will be slower by an unmeasured factor.
Therefore the count becomes a stored number per device (task 3.2).

An envelope is stored once and shared by all queues. All can be set in the server's
config today; for blobs the app must change as well.

### D11. Quiet devices: who hears what
- Server admins: `Admin.ListQuietDevices` on connect and once a day. One line in the app
  and at most one notification for new entries, with a count.
- A user whose **other** device is quiet sees it in Your devices; the admin's list
  shows "1 of 3 devices quiet", so it is not mistaken for a lost person.
- **Nudge**: the existing content-free wake, at most once per device per 24 hours. A user
  cannot turn it off (owner, 2026-12-28). The
  phone adds "Open the app to keep this device connected" by itself when it has not
  connected for a week. Without a push token the button says the device can't be reached.
- **Evict**: revokes that device. Evicting a user's identity device costs them their
  identity, so the confirmation says a new invite will be needed.

### D12. Device names are private to their user (owner, 2026-12-28)
Names travel in the sealed read-state exchange between a user's own devices, not in the
`Profile`, which every member receives. The server routes ciphertext and admins get no
name, only how many devices a user has and which are quiet since when.

- Guessed from the model family ("iPhone", "iPad", "MacBook Air", "Pixel"), never from the
  computer's own name, which often contains the user's real name. Editable.
- That exchange needs two own devices online at the same time, and the server keeps
  nothing. Each device therefore passes on every name it knows. Until a device has heard a
  name, it shows the short id.
- An admin who evicts one of several quiet devices tells them apart by the day last seen.

### D13. Logout while offline
The wipe stays immediate. One small record survives it: the server address and pin, the
device id, its auth key and the logout time, for one purpose, `Devices.RevokeDevice` on itself. It is tried when
the app next has a connection, and deleted on success or after 30 days. It opens no chat.
It names no user, so the server must accept `Authenticate` without one: the server is
released before the app.
If the app is deleted first, the device goes quiet and is paused like any other.

### D14. Paused devices count as members
The member list, group pickers, DM existence, presence and the hidden game group sync all
use "leaves plus paused entries". Without this, two old bugs return: a small group looks
empty, and sync re-adds devices that are only paused. `roster-of-record` keeps its roster;
a paused device never counts as drift.

### D15. After 180 days paused, a person must agree (owner, 2026-12-28)
An old phone in a drawer may be lost or sold without anyone revoking it. The limit counts
from the pause, so about 210 days after the device was last seen.

- **Why a mark, not a date each client compares:** phone clocks differ, and two phones
  that disagree would fork the group. The server watches the time and asks a member to
  set `needs_approval` in the paused entry; from then on every client gives the same
  answer. The server alone also refuses in the short time before the mark is set.
- It applies in DMs and to admins' devices too. The user's own other device may agree,
  since it may already add the user's devices.
- Exempt: an admin's device where no admin has a leaf. Nobody could agree, and the group
  would be locked for good. A stolen phone of a sole admin is therefore not covered.
- `pause_return_limit` in `[limits]` changes it. A set mark stays when the limit is raised.

## Spikes

S1 to S4 ran on 2026-12-28, in memory and on a scratch database, never against a real
server. Results are under D2, D4, D5, D6 and D10. Not covered: speed on the Pi, and the
referee.

## Risks / Trade-offs

- [A stolen, unlocked phone can return by itself] → Revoke and Evict stop it at the
  server. A paused phone reads nothing until it is back, and its return is a visible
  commit. After 180 days a person must agree (D15).
- [A hacked server working with a revoked device] → the entry of a revoked device is
  dropped by the first member that connects. Until then only the server refuses it. The
  same trust exists today for revoked leaves.
- [A hacked server together with a registered stranger] → it can hide the stranger's own
  external commit from everyone, then hand that state to one returning device. That device
  cannot tell, as with a Welcome today, but it shows the stranger as having joined, and
  every other member refuses that commit, so the two sit in a fork without the others. In
  a DM the check on its two users refuses it.
- [A device of another server in a federated group] → it cannot rejoin by itself, since
  only the home server serves group state. It asks as today.
- [Hidden game groups made before the referee's update] → a referee from another server
  cannot update its own leaf there, because the chat server orders no commit of a federated
  member. Pausing stays off in those groups: a quiet device keeps its leaf, and a stuck one
  is re-added by a helper (D8). New game groups are not affected.
- [A bug in the shared rule forks a group] → one function in `protocol/`, used by both
  sides, with a fast test per refusal; D8 heals a stuck device.
- [Every commit grows by a GroupInfo] → 246 bytes, or the size of the tree when it adds
  someone; the envelope limit is reached at roughly 270 devices in one group (D5).
- [A paused only-device means a person reads nothing for a while] → the member list shows
  "away", and senders see it.
- [After a full queue, a device skips more than the 1,000 messages of one sender that
  OpenMLS can jump over within an epoch (seen in the trial)] → it
  cannot decrypt, which is a wedge, and a resync heals it.
- [Longer retention keeps more ciphertext on the server] → owner decision; encrypted, and
  deleted as soon as every device has it.

## Migration Plan

```
config: 20,000 / 30 / 60 days → server release → app release → group by group, as devices
update
```

1. **Config only**, any time, when the owner says so: the limits of D10 except blobs.
2. **Server release**: no false prompts; new RPCs and checks. Old apps see no difference.
3. **App release**, with the referee: capability listed, names, Your devices, quiet list,
   automatic helper re-add.
4. **Per group**, once every leaf lists `0xF0AA`: pause and self-rejoin start.

Rollback: before step 4 any release can be rolled back. After it, a server without this
change would refuse external commits and a paused device could not return, so
`pause_enabled = false` in `[limits]` stops new pauses while returns keep working.

## Open Questions

None. The owner settled the return limit (D15), device names (D12) and nudges (D11) on
2026-12-28.
