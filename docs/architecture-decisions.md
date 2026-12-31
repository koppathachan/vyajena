# Chat App MVP — Architecture Decisions

Nov 7, 2026 · updated Nov 8, 2026 (core-wire-protocol), Nov 12, 2026 (flutter-app), Nov 15, 2026 (relay), Nov 17, 2026 (dms), Nov 19, 2026 (media-blobs) · @Akhil Sasidharan

## Scope

The MVP is old-school messaging, text and one picture at a time, in a system lobby and admin-created named groups, plus DMs between its members, end-to-end encrypted with OpenMLS. It replaces Vyajena, which was a learning experiment.

**In**

- Text messages, with @-mentions (a member or `@everyone`, which any member may send) and replies carrying a quote of up to 100 characters, all inside the encrypted `Content` (change `mentions`, owner 2026-11-17); delete, no edit
- Deleting a message for everyone (change `delete-messages`, owner 2026-11-20, narrowed 2026-11-23; DM Reveal removed in `delete-wipes-local-media`, owner 2026-12-13): a superseding encrypted `Content.Delete`, never erased history. In the lobby and named groups only an admin device may delete, text or media, as moderation; in a DM only the sender may delete their own. A delete is a real removal while the message is still queued undelivered (the server drops the target's undelivered copies, driven by server-visible `Envelope.deletes`) and a tombstone once delivered; a delete is final in every chat, DMs included — honouring clients show "This message was deleted" (and "by the admin") with no reveal, and the target's plaintext is dropped. Deleting a media message purges the one stored blob at once (`Blobs.DeleteBlob`) and erases every honest client's cached copy. No edit
- Picture messages (change `media-blobs`, owner 2026-11-19): one static image per message with an optional caption (which takes mentions). The core turns every picture into a WebP of at most 2048 px and 2 MB with no metadata; it travels as an encrypted blob on the server and the MLS message carries only its id, key, size and a ThumbHash blur. The full picture downloads on tap and is cached on the device; the server keeps a blob 7 days or until every member device has it
- Video messages (change `video-messages`, owner 2026-11-23): one short clip per message in the lobby, named groups and DMs, like a picture. Locked format MP4 (H.264 + AAC), normalized to 480p/~1 Mbps, capped at 30 s; a 30 s clip is ≈ 4 MB. Two sources: in-app recording captured straight to H.264/MP4 bounded to 30 s, and a gallery pick trimmed with a 30 s slider (never rejected). The MLS message carries only the blob id, key, size, duration, dimensions and a first-frame ThumbHash; the clip travels as an encrypted blob reusing the picture machinery (upload-then-send, cache, ack-delete, 7-day expiry). The blob downloads on tap and plays full screen. **Two owner-approved departures from the invariants (2026-11-23):** the server's maximum blob size is **config-driven** within a `protocol/` ceiling (see Delivery and limits), not compile-time; and video **normalization runs in a native platform plugin** (AVFoundation on iOS, MediaCodec on Android), not the pure-Rust core, because there is no viable pure-Rust mobile H.264 transcode — the core still does all crypto, keys never leave it, and the normalized plaintext lives only in the app's encrypt-at-rest temp until the core encrypts it
- Update nudge (change `update-nudge`, owner 2026-11-26): the server advertises two optional app-version advisories — `latest_app_version` and `min_app_version` — on the `ServerInfo` the client already fetches with `GetServerInfo` before `Connect`, filled from an optional `[app]` config table (the `configurable-limits` pattern: operator-set, behaviour-neutral when absent, logged non-secret at startup). The app compares its running `major.minor.patch` (build metadata ignored) numerically and acts before connecting: below the minimum a blocking "please update" screen (no `Connect`, so an outdated app sees "update me" instead of the opaque `FAILED_PRECONDITION` a protocol bump would give); below the latest a soft, dismissible banner; otherwise nothing (blocking wins). Fail-open: an empty or non-numeric advisory is ignored. **The store link is a client-side constant** (App Store on iOS, Play Store on Android) — the server advertises version numbers only and never a URL, so a compromised server cannot redirect users to a phishing "update" page (the client enforces this). No new RPC, no round trip, no migration; behaviour-neutral until the operator sets `[app]`
- A system lobby and named groups (change `lobby-multi-group`, owner 2026-11-20):
  - the group the admin created is the lobby: every member is in it, its name is the fixed "lobby" (clients ignore `GroupSettings.name` for it), and it can never be closed
  - the admin creates named groups holding any subset of the members, renames them and closes them ("delete" is a close, like a DM's); a new member joins the lobby only
  - no user-created groups, no roles, no leaving a named group
- DMs (change `dms`, owner 2026-11-17):
  - each is its own MLS group holding all devices of two users
  - any member may DM any member, with no approval
  - the server knows the pair, never the text
  - the admin has no power over DMs, and removing a user closes theirs
  - no block, no mute per chat, no leaving a DM
- Several devices per user, each its own MLS member
- Invite-only signup
- Store-and-forward through the server
- One delivery status: accepted by the server (⏳ sending → ✓ accepted)
- Push notifications as content-free wake pings (FCM, APNs) showing one fixed text, "New message" (change `push`, owner 2026-11-16); decrypted on-device previews are a later change. **The wake payload is content-free and metadata-minimal** (change `smarter-notifications`, owner 2026-11-27): nothing but the wake and that one text ever reaches a push provider — no content, sender, group id or conversation type, and no count except one: the APNs payload carries `queued`, the number of messages queued for that one device (change `notification-fixes`, owner 2026-12-16), which the iOS extension shows as "3 new messages" without decrypting; everything richer is built on the device as a local notification from a count-and-type summary (no sender in v1, identical on iOS and Android), at a per-device "Notification detail" of Basic (default, "New message") or More (e.g. "3 new in Work")
- iOS and Android apps first; desktop later (decision #3)
- Material 3 UI, `ColorScheme.fromSeed` with a muted seed and the `neutral` variant
- Channels (change `channels`, owner 2026-12-17): open themed rooms (`#music`) anyone can browse, read without joining, join and leave. One hidden MLS group of kind `channels` (extension `0xF0A5`, lobby commit authority) holds every version-5 device, added automatically like the lobby; each channel is an encrypted label inside it, so creating (admin only), joining, leaving and archiving (admin only, read-only and history kept) are never commits. The admin's devices send the channel directory as an encrypted silent message and again after every add. **Approved metadata:** a channel post's envelope carries an opaque random 16-byte `channel_id` in clear, and the server keeps each user's subscribed channel ids (synced like the mute set) so it wakes only subscribers; the operator can learn which opaque ids a user follows, never the names or content. Leaving is how a channel is silenced; unjoined channels never count toward unread or the badge; `#lobby` stays its own group, listed first, and cannot be left
- Manual online/offline presence (change `manual-presence`, owner 2026-11-26): a user-set online/offline flag shown to others, **never** derived from connection or activity — a sliding toggle on the Profile screen, green/red dots on avatars. The server stores one two-value flag per user as plaintext routing metadata, like push tokens and the mute set

**Out**

- User-created groups; blocking, muting one chat, leaving a DM
- Co-admins and server-admins (change `co-admins`, owner 2026-12-17: ready to build after `tls-key-rotation`; today each server instance has one admin)
- Read receipts, typing indicators, "last seen" / "online N min ago" timestamps; presence derived from connection or activity
- Video calls (change `audio-calls`); albums, multiple clips per message, GIFs and animated images; stickers, cutouts and picture editing (the next media changes)
- Server-side message history
- Encryption at rest (no SQLCipher)

## Architecture

Four components. Keys never leave the Rust core on each device. Decrypted text
and pictures reach the Flutter UI only to be shown: Dart never stores, logs or sends them,
except that a photo or video goes to the phone's gallery when the user saves it (change
`save-resend-media`, owner 2026-12-26)
(owner-approved wording, 2026-11-11: a UI that shows messages cannot keep the
old "plaintext never leaves the core" literally). The relay and the server see
ciphertext only.

```mermaid
flowchart LR
  subgraph device["Member device — plaintext lives only here"]
    ui["Flutter UI<br/>screens only, no network<br/>shows text, never stores or logs it"]
    core["Rust core<br/>OpenMLS · networking"]
    db[("SQLite<br/>messages, incl. own sent plaintext")]
    ks[("Keystore / Keychain<br/>device key · MLS keys")]
    ui <-->|"flutter_rust_bridge"| core
    core --- db
    core --- ks
  end

  subgraph relayhost["Relay — sees TLS bytes only"]
    relay["relay<br/>TCP passthrough, no state"]
  end

  subgraph home["Owner's host — sees ciphertext only"]
    server["server<br/>tokio + tonic, one binary"]
    pidb[("SQLite WAL<br/>users · devices · KeyPackages · invites<br/>public group state · commit log · queues")]
    server --- pidb
  end

  push["FCM / APNs"]

  core -->|"gRPC · HTTP/2 · TLS on 443"| relay
  server -->|"dials out: tunnel token + Noise"| relay
  relay ==>|"client bytes through the tunnel"| server
  core -. "TLS session ends on the server, key pinned" .- server
  server -->|"content-free wake ping, via the server's egress proxy"| push
  push -.->|"&quot;New message&quot;; tap opens the app"| core
```

### What a push provider sees, and where the notification is made

The push payload is a wake and nothing more. Everything a person reads is made on
the device, after it decrypts, from a summary of conversation types and unread
counts (never a sender or text), the same on iOS and Android
(`smarter-notifications`).

```mermaid
flowchart TB
  server["server: ciphertext only<br/>decides whom to wake"] -->|"chat.sock: token + WakePayload{queued}"| notify["vyajena-notify<br/>sole push key holder"]
  notify -->|"wake: 'New message' + mutable-content (iOS)<br/>high-priority data wake (Android). No content,<br/>sender or group id; APNs adds the device's queued count"| provider["Apple / Google"]
  provider --> ios["iOS: shows 'New message' and runs the<br/>Notification Service Extension"]
  provider --> and["Android: wakes the app (onMessageReceived)"]
  ios --> nse["extension copies the line the app saved in the App Group:<br/>'2 new DMs, 1 new in Work'. No decrypt, no sender.<br/>If it cannot run, 'New message' stays"]
  and --> core["core catches up on the device<br/>-> summary of type + unread count"]
  core --> local["local notification, same words:<br/>'3 new in Work' (More) or 'New message' (Basic)"]
```

### Game pushes from the referee (change `referee-game-push`, owner 2026-12-19)

One exception to the content-free push: the game referee MAY send a game push
whose payload is sealed to one device. It is an AEAD ciphertext under a game push
key that device gave only to the referee, padded to one fixed size, with an opaque
key id and the one fixed fallback text "Game update". Apple and Google see only
its timing, its fixed size and the app. Only the referee sends it, only to players
of a game in a game group (`0xF0A4`) whose settings name that referee, and only
through the notifier (`game.sock`). The chat server never learns of a game push:
game events stay `silent` and carry no wake target. The device opens it in Rust
(the core on Android, the extension's `push-open` library on iOS), never in Dart
or Swift, and never contacts the server to show it.

- A group admin names the referee in the group settings. Hellos and registrations
  go out only when every leaf lists capability `0xF0A8`.
- The referee announces an X25519 key (`RefereeHello`). Each device answers with
  a `SealedToReferee` registration: HPKE to that key, bound to group, sender user,
  sender device and key id, padded to 1024 bytes. It carries the push token, a
  fresh 32-byte game push key and its key id, the user's "My turn / Every move"
  setting and the group's mute. Both bodies are hidden and `silent`.
- The referee keeps registrations in its own 0600 store; it pushes `YOUR_TURN`
  (retried for 10 minutes), `MOVE` (at most one per 10 s per device) and
  `GAME_OVER` (retried), and forgets a device that left, unregistered or whose
  token the provider calls invalid.

```mermaid
flowchart LR
  admin["admin device"] -->|"GroupSettings.referee_user_id (MLS)"| group["game group 0xF0A4"]
  referee["refereed"] -->|"RefereeHello (silent)"| group
  device["player device"] -->|"SealedToReferee: HPKE(token, push key, setting, mute)"| group
  group --> referee
  referee -->|"game.sock: token + kid + ChaCha20-Poly1305(kind, room, game)"| notify["vyajena-notify"]
  notify -->|"'Game update' + k/e (APNs) or k/g (FCM data)"| provider["Apple / Google"]
  provider --> nse["iOS extension: push-open opens with the<br/>shared-keychain key -> 'Your turn in Room'"]
  provider --> android["Android: core opens it -> local notification"]
```

- **Flutter UI:** draws screens only; never opens a connection. iOS and Android (`app/`); every call goes through `flutter_rust_bridge` to the core (`bridge/`, no logic). Decrypted text is in Dart memory only while shown; the core's SQLite keeps the only copy. Pictures are made, encrypted, uploaded and decrypted by the core, which keeps them in its own cache; Dart is handed the picked file going in and WebP bytes to draw coming out (change `media-blobs`). Video is the one media the core does not transform: a native plugin normalizes the clip to H.264/MP4 (change `video-messages`, a documented departure) and the core does the blob crypto, handed the normalized bytes going in and a cached MP4 file path to play coming out. The normalize plugin **bakes capture rotation into the pixels** (change `fix-video-orientation`): it rotates the frames at transcode, reports upright display dimensions and strips the rotation tag (`setOrientationHint(0)` on Android, an identity `preferredTransform` on iOS), and rotates the Android first frame to match — so the poster and the player show the clip in capture orientation without relying on an MP4 display matrix that the renderers apply inconsistently across platforms. No invariant change: the native-transcode departure is unchanged. The app watches whether the phone has a network (`connectivity_plus`, state only, no connection) and tells the core to reconnect at once when one comes up (qa-fixes).
- **Rust core:** OpenMLS, networking, local SQLite, keys in the OS key store (Keystore/Keychain on phones, the OS keychain on desktop). Linked through `flutter_rust_bridge`.
- **One exception to "the core talks only to our server"** (change `channels-tab-and-cards`, owner 2026-12-23): the device of a user who puts a link in a new polaroid card fetches that page and its picture once, from the core (`client/src/cards/`): HTTPS with the bundled public roots, never the pinned server client, no private or local addresses, bounded redirects, size and time. The site sees that device's address. The card's picture is then an ordinary encrypted picture, so readers, the server and the relay never contact the site. Since change `links-as-cards` (owner 2026-12-27) sending a text with one link, or sharing a link into any chat, opens that card by default.
- **Relay:** dumb TCP passthrough so no port opens at home.
- **server:** routes, orders and queues ciphertext; stores encrypted picture blobs; decides which devices to wake and when.
- **vyajena-notify** (change `notifier-service`): a loopback daemon on the same host, the only process that holds the APNs and FCM keys. Callers reach it on role-bound Unix sockets (`chat.sock`: wakes only; `game.sock`: sealed game pushes only), made by systemd socket units whose group is the role. It builds every payload from a closed allow-list, retries, caps rates per token and per role, stores no token and never learns why a push is sent. Callers depend on the `push::Notifier` interface; config picks `LocalSocketNotifier` or `LoggingNotifier` (a remote, mutual-TLS notifier is designed, not built). A chat-server compromise can no longer read the keys or push arbitrary text; it gives no privacy gain against the operator, who runs every process.

## Encryption

OpenMLS (RFC 9420) runs inside the Rust core on every device, so the relay and the server see only ciphertext.

| Party | Sees | Cannot see |
| --- | --- | --- |
| Relay | TLS bytes, client IPs, timing | Anything inside TLS |
| Server | Group id, member devices and their public leaf keys, admin id, epoch, sender, time, size, membership changes; for a picture, the group it was uploaded for, its size and when | Message content, group name and settings, profiles, a picture or its key |
| Apple / Google | **Only a content-free wake:** when a device gets a wake ping (its push token, the fixed text "New message" and, on iOS, `mutable-content` and how many messages are queued for that device) | Content, sender, group id, conversation type — nothing the device later shows |

Each layer of a message on the wire, and who can open it:

```mermaid
flowchart TB
  subgraph tcp["TCP: relay"]
    subgraph tls["TLS 1.3: server"]
      subgraph env["Envelope: server reads metadata"]
        subgraph mls["MLS: members only"]
          pt["Text message, plaintext"]
        end
      end
    end
  end
```

- **Sizes are buckets (change `message-padding`, owner 2026-12-19):** the core pads every application message inside MLS (RFC 9420 padding) so its encrypted content is 256 B doubling up to 32 KiB, or 65,024 B; a short text and a small game move look alike. Picture, voice and video blobs are padded with zeros inside their AEAD to quarter steps between powers of two (at least 64 KiB, never above the cap), with the real length in the encrypted `media_size`. Blob padding waits until every leaf of the group lists the capability marker `0xF0A7`, so an old app never sees trailing zeros; each upgraded core re-lists its capabilities with one own-leaf update per group. Client only: the server's limits and checks are unchanged. Commits and proposals stay unpadded `PublicMessage`.
- **Epoch rule (strict):** the server rejects any message tagged with an old epoch; the client re-encrypts and resends.
- **Key pruning:** OpenMLS default `max_past_epochs = 0` is kept; the strict rule makes it safe.
- **Sent messages:** the sender cannot decrypt its own ciphertext, so the client stores its own plaintext locally on send.
- **Devices:** every MLS member is a device. Each user has one Ed25519 identity key, held by their first device, which signs a certificate for each device; the certificate is the device's MLS credential. Losing the first device means an admin-driven reset (remove the user, new invite).
- **Credentials:** OpenMLS does not check credentials, so the core verifies every new or changed leaf's certificate against the user's pinned identity key, and that the certificate's MLS key equals the leaf's signature key.
- **Handshakes in the clear:** Commits and Proposals are MLS `PublicMessage`, so the server can check them with OpenMLS `PublicGroup` (signature, sender, commit rule) without any group secret. Application messages stay `PrivateMessage`.
- **Commit rule:** in the lobby and in a named group (change `lobby-multi-group`, owner-approved 2026-11-20), admin devices may commit anything. Other devices may commit only their own leaf update, adding or removing their own user's devices, and the server's Removes of revoked or re-keyed leaves (never inactivity Removes). Any member may also commit the pause of a quiet device, and a paused device its own return (see "Membership, deliverability and validity" below).
  - **In a DM** (change `dms`, owner-approved 2026-11-17):
    - any member device may commit its own leaf update, an Add of a device of either of the two users, a Remove of its own user's devices, and the server's Removes of revoked or re-keyed leaves
    - nobody has more: there is no admin, and never a third user
  - The server and every client check the same rules.
- **Named groups (change `lobby-multi-group`):**
  - **Group context:** `0xF0A1` names the admin (so the admin commit rule applies unchanged) and `0xF0A3` marks a named group. The lobby is the old main group, relabelled `system` on the server, with no re-key.
  - **Old apps kept out:** a core lists `0xF0A3` in every KeyPackage and leaf. OpenMLS refuses to add a leaf without it to a named group, at the committer (spike S1); the server also hands out only such KeyPackages for a named group.
  - **Closing:** `Admin.CloseGroup` mirrors the DM close: `closed_at`, no more routing, a `GroupClosed` notice until acknowledged.
  - **Coming back needs no person (change `quiet-devices-self-rejoin`, owner 2026-12-28):** a paused device returns by its own external commit. Where that is not possible (an old app in the group), another member's core adds it back without a tap if its own copy of the group knows the device. A person is asked only after 180 days paused, when the group's return setting is off, or when no local record of the device exists; the question is a notification and an entry in the app, never a dialog. The core always verifies the device's certificate against the user's pinned identity key.
- **DMs (change `dms`):**
  - **Group id:** random, and the server keeps one open DM per pair. It is not a hash of the pair: after a user reset, the new DM needs a new id.
  - **Group context:** the DM extension `0xF0A2` names the two users; a DM has no admin extension.
  - **Old apps kept out:** a device can join a DM only with a KeyPackage that lists `0xF0A2`, as every supported core's do. The server hands out only such KeyPackages for a DM.
  - **Who adds whom:** the server tells a DM's members (`JoinNotice` per DM) which devices of the pair are missing: the peer at creation, newly linked devices, updated apps, devices back from inactivity. It does so only once the device is in the main group.
- **Group metadata:** the admin's user id is in the group context, which the server can read (it enforces it anyway). Group name and settings travel only as encrypted `GroupSettings` messages, from admin devices. After any commit that adds devices, admin devices send the current name again and every device sends its own user's `Profile` again, so a device added later learns both; an equal value changes nothing on screen (qa-fixes).
- **Names:** the admin picks each username at invite time; it is the local part of `user@<server>` and users cannot change it. Display name and "about" travel as an encrypted `Profile`, set only by that user's devices. When a user's identity key changes (a reset), members drop the stored profile, so the new identity shows the username until it sets one.
- **Residual risk:** the server could hand out a fake identity key and KeyPackage the first time a client sees a user (keys are pinned on first sight) and read new messages. Verified-identity attestations (below) and question-and-answer verification (decision #2, its own `qa-verification` change) narrow this; absent a verified badge the core still pins keys on first sight and warns when one changes. In the lobby, in named groups and in channels this is closed by signed invites (`invite-proof`, below); it remains for a new DM's peer.
- **Residual risk:** the server cannot check membership tags, confirmation tags or encrypted path secrets. A dishonest member with a valid leaf can get a commit sequenced that honest clients reject, which stalls the group. Any MLS delivery service has this gap; there is no recovery flow yet.

### Media delete — the deletion guarantee boundary (change `delete-wipes-local-media`, owner 2026-12-12)

Deleting a picture must not leave it re-showable. What a delete can and cannot reach, stated plainly so we never over-promise:

| Layer | On a honoured delete |
| --- | --- |
| Server blob | **Truly deleted** — the one stored copy is removed (`Blobs.DeleteBlob`, `fs::remove_file`), and both the file and its metadata row go, so `DownloadBlob` answers `NOT_FOUND` thereafter |
| Honest recipient | **Local decrypted copy wiped** — the core erases the blob's plaintext from the media cache (its cache file and index entry) and shows a "sender deleted this" tombstone (and "by the admin" where it applies) |
| Dishonest recipient | **May keep the bytes** — a modified client can retain anything it already decrypted; nothing can prevent this |
| Already-decrypted plaintext | **Unreclaimable by any protocol** — MLS forward secrecy protects *future* epoch keys, not plaintext a device already holds; "rewriting history to truly delete" is not achievable |

- **Every chat, DMs included:** the cached plaintext is erased outright on every honest device, the deleter's included — a delete is final and there is no reveal anywhere (owner decision D1, 2026-12-13). The DM Reveal that `delete-messages` shipped is removed; DMs now behave exactly like groups.
- **Restore:** a purged blob is not resurrected by restoring a pre-delete database snapshot, because image blobs are never in a snapshot (`server-deployment: Database snapshot`). A restore brings back no blob files; a restored metadata row has no bytes behind it, so `DownloadBlob` still answers `NOT_FOUND` (owner decision D2 — exclude, not reconcile).
- **What we promise and test:** the server copy is gone and every honest client wipes its local copy and shows a tombstone. We do not promise to reclaim bytes a device already decrypted — no end-to-end system can.

### Membership, deliverability and validity (change `membership-liveness-split`, owner 2026-12-12)

Three facts about a device were once conflated; they are now kept apart, each with its own table and its own trigger.

| Concept | Means | Lives in | Changed by |
|---|---|---|---|
| **Membership** | the device is in the group | MLS tree (`mls_members`) | explicit add / remove / re-key only |
| **Deliverability** | the server can reach it now | `inactive_devices`, queue state | liveness (connect, queue fullness) |
| **Validity** | its leaf certificate still verifies | `devices.revoked_at` | revoke / re-key |

**Why this matters.** Inactivity is a deliverability fact; it used to drive a Remove (a membership change). When a member's only device went offline, the server proposed cross-group Removes that a lone active co-member committed, so a small named group could collapse to its owner alone. Deliverability must never shrink the tree. Only validity (revoke / re-key) and a device's own-leaf rotation may.

- **Quiet = paused, still a member (change `quiet-devices-self-rejoin`, owner 2026-12-28).** After 30 days without a connection the server asks connected members (`MembershipUpkeep`) to pause the device: one member's commit removes the leaf and records the device in the `PausedSet` of the group context (`0xF0AA`), so every client agrees on who may return. Member lists, DMs and pickers count leaves plus paused entries. The server never removes a leaf for quietness itself.
- **A paused device returns alone.** It fetches the current GroupInfo (`Keys.GetRejoinInfo`) and joins by an external commit. OpenMLS checks no permission there, so one rule in `protocol/` is applied by the server and by every client. It needs `0xF0AA` in every leaf of the group; until then the older re-add applies, without a tap.
- **Nudge and evict.** A server admin sees how many of a user's devices are quiet and since when, never a name, and may send one content-free wake per device a day or revoke the device.
- **Only revoked/re-keyed leaves are server-removed.** `inactivity::needing_proposal` returns revoked devices only. A revoked device (account deletion, device revoke) is still removed from every group; its certificate no longer verifies against the user's pinned key, which is the signal every client checks.
- **The server enforces it; a client guards only itself.** The server issues an external Remove only for a revoked or re-keyed leaf, and any member commits it without re-checking the certificate: revocation and account deletion keep the identity key, so a still-valid certificate is no proof a device was not revoked. A client refuses only a server Remove of its own still-valid leaf, so no server can make a device evict itself. A compromised server could still have honest clients evict another valid member; that is an open follow-up (`membership-liveness-split` design).
- **Forward secrecy of a lingering leaf (owner, D4; narrowed by `quiet-devices-self-rejoin`).** A silent device's leaf now stays at most about 30 days: the pause removes it and new epochs no longer encrypt to it. A group with an app too old for pausing keeps the leaf, as before.

```mermaid
flowchart TD
  A[device stops connecting] --> B{why?}
  B -->|30 days offline| C[server asks a member to pause it]
  C --> C1[Remove + PausedSet entry in one commit]
  C1 --> C2[leaf GONE, membership STAYS]
  C2 -.returns.-> E{180 days paused, or setting off?}
  E -->|no| F[own external commit]
  E -->|yes| G[a person agrees, then Add + Welcome]
  B -->|revoked / re-keyed| D[external Remove in every group]
```

### Verified identity — attestations (change `invite-verified-identity`, owner 2026-12-07)

The admin is the trust root (they mint every invite), so the admin vouches for who a user is with a signed **attestation**, and clients re-check that signature rather than trusting the server. One primitive serves two onboarding paths, and is reused by later changes.

- **The attestation:** an Ed25519 signature by the admin's *identity* key over the domain-separated body `vyajena2-attestation-v1 || signer || subject || subject_identity_key || kind || method || issued_at` (lengths framed, encoded in `protocol::invite_verified_identity` so the server and core produce identical bytes). `kind` is `VERIFIED_IDENTITY` or `REVOKED`; `method` is `INVITE` or `CHALLENGE`. It binds the **exact** subject identity key, so a re-key stales the badge until the admin re-mints. The server stores one per subject (latest `issued_at` wins) via admin-only `Admin.PutAttestation` and serves it from `Keys.GetAttestations`; it holds no admin key, so **it cannot forge one**, and a client trusts a record only after verifying the signature against the admin's *pinned* key and the subject's *pinned* key. The admin needs no attestation — its badge is **intrinsic** from the bootstrap/invite chain (design D9).
- **Two methods, one format.** `INVITE` is auto-minted by the admin's device the moment it adds an invited user to the lobby (first-sight pin, no conflict) — invite-provenance, free, no user step. `CHALLENGE` is the stronger tier: the admin attaches an agreed **question** to the invite (public, additive `CreateInvite.question`) and keeps the agreed **answer** only on its own device. The joiner binds the answer to its identity key — `HMAC(Argon2id(answer, salt), identity_public_key)`, OWASP Argon2id params, salt from the user id (OQ2) — and uploads only that proof (`Keys.PutChallengeProof`); the admin fetches the proof, verifies it against the answer it holds, and mints `CHALLENGE`. **The server never sees the answer.** Answers have a strength floor (≥ 24 chars, exact case, inner whitespace kept) so the proof resists offline guessing. This is not an out-of-band safety-number comparison (design D5): it is the admin's vouch, re-verified by every client.
- **Paper invite (OQ1):** both onboarding paths preserve pinned TLS with **no TOFU**. The normal invite embeds the full 32-byte TLS SPKI pin; a typeable "paper invite" (relay address + user id + code + a short **fingerprint** = base32 of the first 10 bytes of that pin, 16 chars ≈ 80 bits, grouped for reading) lets a joiner connect by hand: the client accepts the server only if its presented key's SPKI hash matches the fingerprint, then captures and pins the full key. A wrong fingerprint is refused, not trusted.
- **Self-hostable / white-label stance:** no hosted link or operator is baked into the format — the attestation names only the admin and the subject, and the paper fingerprint pins whatever server the operator runs. A white-label or self-hosted deployment uses the same primitive unchanged.
- **Reused by later changes:** `trust-verification` B (recovery phrase / quorum vouches / richer badges) and `replace-user` Phase 2 (co-signed admin succession) sign over the same attestation format rather than inventing their own.

## Server (server)

The server is the single authority for routing, ordering and membership, and never for message history. Rust, tokio + tonic, SQLite in WAL mode, one static binary.

- **Admin:** the admin's user id is in the server's config; the bootstrap invite creates that user, who creates the group with `Admin.CreateGroup` before inviting anyone.
- **Invites:** admin creates single-use invite codes, each for a username; signup = code + user identity key + device certificate.
- **Auth:** each device holds an Ed25519 auth key and signs a server challenge, bound to the TLS connection, for a session token of at most 6 hours (change `resume-across-restart`). The core saves the latest token in the OS key store, so a reopen (`stop()` then `start()`) within its life opens `Connect` with it and skips `GetChallenge` and `Authenticate`; device removal deletes the server's sessions and the saved token. A revoked device with a valid signature gets `PERMISSION_DENIED` (its open stream is closed the same way); the core then stops connecting and the app says the device was removed (qa-fixes). A bad signature stays `UNAUTHENTICATED`, so nobody learns whether a device is revoked without its key.
- **Key directory:** stores and hands out each device's MLS KeyPackages with its certificate.
- **Membership:** tracks the group's public state with OpenMLS `PublicGroup`, checks every Commit, and as an MLS external sender proposes the removal of **revoked or re-keyed** leaves only. Inactivity does not remove a device (change `membership-liveness-split`; see "Membership, deliverability and validity").
- **New users join on their own (flutter-app, owner 2026-11-12):** the admin inviting a user is the consent, so nobody taps "add". Once a new user's device uploads its first KeyPackages, the server sends a `JoinNotice` to the admin's connected devices, and again on every admin connect until that device is a member. The first admin device fetches that device's KeyPackage, checks its certificate (pinning the user's key on first sight) and commits the Add with its Welcome; a race loser gets `STALE_EPOCH` and does nothing. A changed identity key waits for the admin to accept it, and the accept is the add.
- **Signed invites (`invite-proof`, owner 2026-12-29):** the server's word lets nobody in. The inviting phone signs each invite with its device key, the new phone proves it holds the invite's secret, and the phone that adds it puts both records into the commit, where the server and every member check them against the lobby itself. Any member's phone can therefore let in an invited person while the admin is away, once the owner confirmed who may invite (group-context extension `0xF0AC`). Without a valid proof the person waits until the admin compared their safety number. The invite names the owner's key, so a new phone follows only a Welcome signed by the owner or by somebody with the owner's badge; an owner's key that changed (admin reset) holds the lobby back until the user compared the number. What stays open: a removed member and the host together could show a newcomer a false lobby, because the host can hide that a badge was revoked.
- **Admin recovery — break-glass (change `admin-recovery`, owner 2026-11-25):** a single-device admin that loses its key store is otherwise locked out, because only the admin can mint invites and bootstrap fires only on an empty database. Since the admin owns the box, **host/operator access is the recovery authority**: `server admin-reset --config <toml>`, run locally on the server (never a network RPC — there is no way to reset the admin over the wire), opens the server's own SQLite directly, marks the admin removed and revokes the admin's devices and unused invites, and touches nothing else (other users, groups, DMs, TLS/server keys and stored envelopes are left intact). It is **not** a whole-server reset, which wipes everything. An optional `[recovery] passphrase` adds a defense-in-depth secret on top of host access. Bootstrap then re-fires for a removed admin (it now gates on "no **active** admin", not "no users"), the admin re-registers a new device through the existing removed-user re-key path (a **new** identity key; old devices stay revoked), and because the admin re-keys, **every member sees a "⚠️ `<admin>`'s safety number changed — re-trust?" prompt** and must acknowledge before the admin is trusted again; the client never silently auto-accepts a changed key. Richer trust recovery (same-key recovery phrase, quorum vouches, badges) is the deferred `trust-verification` change.
- **Review server exception — reusable admin invite (change `review-admin-invite`, owner 2026-11-27):** the store reviewers' server (change `review-server`) holds no real data, and reviewers must be able to join as its admin and re-join any number of times without the owner resetting anything. A server whose config sets `[review] reusable_admin_invite = true` keeps **one** admin invite that never expires and is never used up; each `Devices.Register` with it takes over the admin seat in one transaction, running the same steps as `server admin-reset` (revoke the admin's devices and single-use invites, re-seed the lobby) and then re-keying the admin. **Last join wins**: the previous reviewer's device is revoked. This is the one exception to "no network path re-seats the admin": setting the flag is the operator's consent, given with host access, and without it a reusable invite row is unknown. The invite comes only from the host-only `server review-invite` subcommand, never from a log line or an RPC. The real server must never set `[review]`; the owner's private hardening check fails if it does. No proto, app or core change: it is an ordinary `InvitePayload`. Replaces the open-mode onboarding of PR koppathachan/vyajena#71, which could not re-join an existing admin and left the app without a server address.
- **Ordering:** checks the epoch on every envelope, gives each accepted one the next `server_seq` for the group, and appends Commits and Proposals to the commit log.
- **Queues:** per-device store-and-forward queue of application ciphertext.
- **Blobs (change `media-blobs`, owner 2026-11-19):** the `Blobs` service stores a picture as opaque XChaCha20-Poly1305 ciphertext the sending device made under a fresh key that travels only inside MLS. Upload and download are checked against group membership; a blob is deleted when every member device has acked it or after 30 days. The bytes go through a pluggable backend, so a bucket or other cheap storage can replace the first one, the local filesystem at one stable path (the owner's auto-mounted drive); the metadata, access rules and expiry stay in the server's SQLite whatever the backend. With no backend, or one that is absent, `Blobs` answers `UNAVAILABLE` and messaging goes on.
- **Push (change `push`, owner 2026-11-16):** sends a wake ping when a device with no open stream gets a new entry, at most once a minute. Android: FCM HTTP v1 with a service account. iOS: APNs directly, with a `.p8` key the server signs its own ES256 JWT with; no Firebase SDK on iOS. Every ping is a visible notification with the one fixed text "New message" and nothing else; a new one replaces the shown one. A token the platform calls invalid is cleared; 429/5xx back off and retry. The server stays loopback-only: pings leave through an egress CONNECT proxy that reaches only the FCM, Google OAuth and APNs hosts on 443. Keys live only on the owner's Mac and the host. The review server only logs pings. The app registers its token through the core on every connect and asks for notification permission once, at its first connect after joining.

**What it stores:** users and their identity public keys, devices with their certificates, KeyPackages (each flagged DM-capable or not), invite codes, push tokens, session token hashes, for each group (the main group and each DM, with a DM's two usernames and when it was closed) the group id + epoch + member devices + public ratchet tree and group context, the commit log with a cursor per device, pending ciphertext, and dedup records (sender device, `msg_id`) for 30 days; and, for each picture blob, its id, group, uploader, size, ciphertext hash and times (the ciphertext itself is in the blob backend, not the database). Nothing else.

## Delivery and limits

Messages wait on the server at most 30 days and are deleted as soon as the recipient device acknowledges them.

Life of one application message on the server (Commits, Proposals and Welcomes skip the cap and expiry):

```mermaid
stateDiagram-v2
  [*] --> Received: device sends envelope
  Received --> Rejected: old epoch, too large, malformed or duplicate mismatch
  Received --> Accepted: durably written, sender shows accepted
  Accepted --> Queued: one entry per active recipient device
  Queued --> Delivered: device online, or woken by push
  Delivered --> Queued: disconnects before acking
  Delivered --> Deleted: device acks
  Queued --> Dropped: queue at 20,000
  Queued --> Expired: 30 days without an ack
  Rejected --> [*]: sender is told
  Deleted --> [*]
  Dropped --> [*]: device still a member
  Expired --> [*]: device shows messages before X expired
```

| Rule | Value |
| --- | --- |
| Message expiry | 30 days, for a paused device too |
| Queue cap | 20,000 application messages per recipient device |
| Inactivity | A device offline 30 days is **paused** by a member's commit and stays a member; it returns by itself (change `quiet-devices-self-rejoin`) |
| Return limit | After 180 days paused a person must agree (`pause_return_limit`) |
| Paused devices | At most 256 per group |
| Max message size | 64 KB of application ciphertext |
| Picture | At most 2048 px on the long edge, at most 2 MB of WebP; its blob is at most that plus 40 bytes |
| Video | MP4 (H.264 + AAC), 480p/~1 Mbps, ≤ 30 s; its blob is capped by the server's configured `max_video_blob_bytes` (video-messages) |
| Max blob size | One server-enforced cap for every blob, read from `max_video_blob_bytes` in the server config at startup and clamped to `[the 2 MB image cap, protocol::video::MAX_VIDEO_BYTES (8 MiB)]`; default 5 MiB. Advertised in `ServerInfo.Limits`; a client refuses a video whose blob would exceed it and enforces the 30 s duration itself. A **documented departure** from "limits live compile-time in `protocol/`": the cap is config-tunable within the `protocol/` ceiling, so changing it is a config edit and restart, no rebuild |
| Blob lifetime | 30 days from upload, or until every member device has acked it |
| Handshake size | 256 KB per Commit or Proposal envelope, a Commit's Welcome included |
| Commits, Proposals and Welcomes | Exempt from expiry and cap; deleted once every device that must receive them has acknowledged |

- **Accepted** = the server has durably written the envelope and all its queue and log entries before it acknowledges.
- **Idempotent sends:** each envelope carries a client-generated id; the server deduplicates on (sender device, id) for 30 days, so retries never create duplicates.
- **Never blocked by one device:** a send is never rejected because of another device's queue. The full device is marked undeliverable instead.
- **Undeliverable devices (change `membership-liveness-split`):** the server stops queueing application messages for the device and drops the queued ones, but keeps its commit-log entries, keeps adding the group's new commits and proposals (change `undeliverable-handshakes`), and leaves it a member — no Remove, no `pi_removes` row, `mls_members` unchanged. A device back within `commit_log_ttl` catches up from its kept commits with no re-add. Past that bound its commits are dropped; it hears of its pause on connect and returns by itself (change `quiet-devices-self-rejoin`). The app shows "messages since X were not kept".
- **Commit-log retention (change `commit-log-retention`):** inactivity no longer removes a device, so it no longer bounds commit-log growth; `commit_log_ttl` (default 60 days, `>= queue_entry_ttl`) is the explicit bound. A commit-log entry is kept until every device that must receive it acks it, or until the TTL after its `accepted_at`, whichever comes first; then the lagging device's delivery is dropped without touching its membership, and the envelope is reclaimed once no device needs it.
- **Catch-up:** a returning device gets everything after its cursor, commits, Welcomes and queued messages merged in `server_seq` order, before live traffic. (Replaying all commits first would leave older-epoch messages undecryptable, since `max_past_epochs = 0`.)
- **Expired gap:** messages that expired before a connected device acked them are lost; the app shows "messages before X expired".

## Connectivity

No port is opened at home: the server dials out to a relay, and TLS ends on the server, not the relay.

```mermaid
sequenceDiagram
  participant C as Rust core (phone)
  participant R as relay
  participant P as server
  P->>R: Dial out, authenticate with tunnel token + Noise
  Note over R,P: Tunnel stays up. Nothing listens at home.
  C->>R: TCP connect to port 443
  R->>P: Forward the connection through the tunnel
  C->>P: TLS 1.3 handshake, relayed byte for byte
  Note over C,P: Client compares the server's key with its pin
  C->>P: Device signs the server's challenge
  C->>P: gRPC over HTTP/2, Messaging.Connect stream
```

- **Relay:** a separate VM running a TCP passthrough for devices and the tunnel. It holds no state and can be rebuilt or moved; invites name its DNS name, so moving it needs a DNS change, not a re-join.
- **Review server** (change `review-server`): store reviewers use a second, separate server instance with its own data, keys and pin, reached through the same relay. They never join or see the real group.
- **Tunnel auth:** a Noise NK transport with the relay's static key pinned on the server (a fake relay cannot attach the server), plus a service token (nobody else can attach in the server's place). The tunnel port is open to all because the home IPv4 is dynamic.
- **TLS:** the client pins the server's TLS public key. No domain or certificate authority needed.
- **TLS key rotation (change `tls-key-rotation`, owner 2026-12-05):** who vouches for a new server key is the owner's **rotation authority**, an Ed25519 key kept only on the owner's Mac (and its verified copy in a password manager), never on the host. A rotation statement (`protocol::wire_transport`, label `vyajena2-tls-rotation-v1`) binds server id, a sequence number that only goes up, the new key's SPKI hash and the next authority. The self-signed certificate carries the authority and the statement chain in two private extensions, so a device decides in the TLS handshake: the pinned key, or a key a chain from the held authority vouches for with a higher sequence; it stores the new pin only after the handshake completes. Invites and link approvals carry the authority; older devices learn it once over the pinned key. Each device reports the hash of the authority it holds at `Authenticate`, and `rotate-tls status` refuses a rotation while an active device is not ready. Federation links follow a peer's rotation with the same rule. The old private key is deleted at once; there is no overlap period.
- **Transport:** gRPC over HTTP/2 + TLS on TCP 443. HTTP/3 (tonic-h3) stays deferred while it is experimental.

## Storage, keys and hardening

Messages are not encrypted at rest; keys live in the OS key store and every machine is hardened by access control. The one exception is OpenMLS group state, sealed under a storage key from the key store (client-core).

**App**

- Plain SQLite for messages, relying on Android FBE / iOS Data Protection.
- Ed25519 device key and MLS private keys in Android Keystore / iOS Keychain, never in the DB and never in Dart. iOS: the data-protection keychain, `WhenUnlockedThisDeviceOnly`, not synced. Android: each secret sealed under a non-exportable Keystore AES key in app-private preferences (flutter-app D4).
- Android: the core's folder in `noBackupFilesDir`, `allowBackup=false`, and no cloud backup or device transfer. iOS: the folder in Application Support, excluded from iCloud backup, `NSFileProtectionComplete`.
- Accepted risk: a rooted or jailbroken phone can read messages.

**Desktop (terminal client; client-core)**

- The identity, device auth and MLS signature keys, and the storage key, live in the OS keychain: macOS Keychain, Linux Secret Service, Windows Credential Manager.
- Only on a machine without a keychain, and only after the user explicitly opts in, they live in one key file with mode `0600`; without the opt-in the core refuses to create keys and says how to opt in.
- OpenMLS group state (epoch secrets, leaf keys, secret tree) is stored in SQLite with every value sealed (XChaCha20-Poly1305) under the storage key, so a copied database shows messages but cannot decrypt new group traffic. Messages are plain SQLite, as on phones.

**Server and relay**

- Host hardening, service sandboxing, firewalling and deployment are private to
  the owner and not described here.
- The server listens on loopback only and makes the outbound tunnel; it stops
  cleanly on `SIGTERM`.
- Picture blobs (change `media-blobs`) are off until a blob path is configured;
  the server boots and serves text without it. Blobs are ciphertext with no key
  on the server and are short-lived.
- Worst case for chat if the relay is compromised: DoS plus client IPs and timing.

## Wire protocol

One persistent bidirectional gRPC stream carries all messaging; `.proto` files are the contract, independent of the Rust code.

The contract is package `vyajena.v1` in `proto/vyajena/v1/`.

| Service | RPCs |
| --- | --- |
| `Messaging` | `Connect` (bidi stream): protocol version hello (8 only, what app 1.21.0 speaks; change `drop-old-apps`), envelopes of every group both ways (one `server_seq` across groups), send results, acks, catch-up, gap / removed / rejoin / join / low-KeyPackage / `DmClosed` / `GroupClosed` notices (`JoinNotice`: a new user's device waits for the admin's device to add it, or a DM waits for a device), heartbeats |
| `Devices` | `GetServerInfo` (server id, protocol versions, size limits, external sender, and the optional `latest_app_version` / `min_app_version` advisories — change `update-nudge`), `Register` (invite), `GetChallenge`, `Authenticate`, `LinkDevice`, `GetSelf`, `ListMyDevices`, `RevokeDevice`, `UpdatePushToken` |
| `Keys` | `UploadKeyPackages` (a new device's first upload triggers the `JoinNotice`), `FetchKeyPackages` (one user, optionally only some devices; with a DM's `group_id`, only KeyPackages that list `0xF0A2`; with a named group's, only those that list `0xF0A3`), `GetIdentityKeys` (identity keys only, consumes nothing), `RequestReadd` (a device that could not use its Welcome asks to be re-added, with fresh KeyPackages; welcome-recovery), `GetRejoinInfo` (the GroupInfo a paused or stuck device returns with) |
| `Admin` | `CreateInvite`, `ListInvites`, `RevokeInvite`, `CreateGroup`, `CreateNamedGroup`, `CloseGroup`, `RemoveUser` (also closes the user's DMs), `ListQuietDevices`, `NudgeDevice`, `EvictDevice` |
| `Blobs` | `UploadBlob`, `DownloadBlob`, `AckBlob` (change `media-blobs`): unary, a blob up to the server's configured `max_video_blob_bytes` (video-messages; default 5 MiB, was a fixed 2 MB), only for a member device of the blob's group; `UNAVAILABLE` while the blob backend is absent or off |
| `Dms` | `CreateDm` (any member; `created = false` with the open DM's id when the peer opened it first; change `dms`) |

**Envelope:** `msg_id` (16 bytes, client-generated, for dedup) · `group_id` · `epoch` · `kind` (application, commit, proposal, welcome) · `ciphertext` (the MLS message) · `welcome` (on a commit only: Welcome bytes + recipient devices). Set by the server: `sender` · `server_seq` · `accepted_at`.

- **Welcome inside its commit:** clients never send `welcome` envelopes. A Welcome rides inside the commit that creates it; the server accepts or rejects both together, then sends each new device a `welcome` envelope itself.
- **Oldest supported app: 1.21.0** (`OLDEST_SUPPORTED_APP`; change `drop-old-apps`). The server, core and app hold no code for older ones; `[app] min_version` is what shows those the update screen, and the server warns at startup while it is lower. Raise the minimum first, then deploy a server that needs it. What an old app left behind stays handled: its leaf keeps its place, and the group extensions still gate what every member's app must know.
- Server ids are `user@<server>` from day one, so federation can be added later. A device id is the first 16 bytes of SHA-256 of its auth public key.
- Every message passes through the Rust core, and so does the one fetch of a card's link; Flutter never opens a connection (checked by an import scan of `app/lib/`).

## Photo stickers

A sticker is a picture with its subject cut out of the background — a
transparent-background image. It reuses the image path whole: a sticker is sent
as an ordinary `Image` body (a WebP that keeps its alpha channel), so the wire,
the server, the relay and old clients are untouched. There is no new `Content`
body, no new RPC and no proto change — a client that knows nothing of stickers
renders one as a plain transparent image.

The cutout is produced **on the device by the platform's own segmentation** —
iOS Vision (`VNGenerateForegroundInstanceMaskRequest`, iOS 17+) and Android ML
Kit Subject Segmentation. The photo never leaves the device, and the app bundles
no segmentation model of its own (so there is no licence or attribution burden);
the native code only produces a mask, never encodes or uploads.

One seam keeps the engine swappable: a `SegmentationSource`
(`protocol::photo_sticker`) names who made a cutout (MVP: `IosVision`,
`AndroidMlKit`; reserved for later: `Server`, `OnnxLocal`) and pins one data
shape — a straight-alpha, 8-bit-per-channel **RGBA** image (sRGB, R,G,B,A byte
order, row stride width×4, orientation applied), background fully transparent.
Nothing else crosses the seam: not a mask-only buffer, not an encoded image.

**Styling and encoding stay in the shared Rust core.** Whatever engine made the
mask, the core does the same work — trim the transparent margins, downscale the
long edge to 512 px, encode WebP preserving the alpha within 512 KB
(`protocol::photo_sticker`), compute the ThumbHash — then runs the unchanged image blob
crypto and upload-then-`APPLICATION` send order. The per-blob key never leaves
the core. Because the ThumbHash of a cutout carries its transparency, the
receiver renders any transparent image without an opaque bubble fill, so the
cutout reads against the chat.

```mermaid
flowchart LR
  pick["Pick a photo"] --> seg
  subgraph native["Native SegmentationSource (MVP)"]
    seg["iOS Vision / Android ML Kit<br/>subject mask → RGBA cutout"]
  end
  seg -->|"RGBA contract<br/>(straight alpha, sRGB)"| core["Rust core (shared):<br/>trim, downscale,<br/>WebP+alpha, ThumbHash"]
  core --> enc["Image blob crypto<br/>(fresh key, blob_id)"]
  enc --> up["Blobs.UploadBlob"]
  up --> app["APPLICATION: Content{Image}<br/>(transparent WebP)"]
  server["Future: consented Server source"] -. "same RGBA contract" .-> core
  onnx["Future: on-device ONNX/BiRefNet"] -. "same RGBA contract" .-> core
```

Future work behind the same seam (no wire change needed for the first two): a
consented server segmentation path (`SegmentationSource::Server`), an on-device
ONNX/BiRefNet model (`SegmentationSource::OnnxLocal`) for platforms without a
good native API, and richer styling (outline, shadow) in the one Rust encode
step. A true bubble-less, larger sticker that the receiver tells apart from a
transparent photo would need a wire hint (an `is_sticker` flag), so it is
deferred.

### A device-local sticker library (`sticker-library`)

The first cut sent a sticker and forgot it. The library lets a device **keep**
stickers and reuse them: save a cutout or a received image, send a saved one
again, delete and reorder them, and import one from the phone. It builds only on
what `photo-sticker` already ships — no new `Content` body, RPC or proto change,
because a saved sticker is still an ordinary transparent `Image`.

The store is **device-local and never uploaded**: a new SQLite table in the core
(`client/src/store/sticker_library.rs`, migration `0018`) holds each sticker's
encoded WebP, size, ThumbHash, a SHA-256 `content_hash` (so re-saving the same
bytes dedups) and `position`, outside MLS group state. `protocol/` pins the only
policy — a count and total-bytes cap (`MAX_SAVED_STICKERS` = 200,
`MAX_STICKER_LIBRARY_BYTES` = 64 MiB). The library is plaintext at rest like the
rest of the device store (OS file encryption + `0600`); only group state is
sealed under the storage key.

**Reuse costs nothing extra.** Sending a saved sticker takes the stored WebP
straight into the unchanged image blob crypto and upload-then-send order
(`Client::send_saved_sticker` reuses the private `queue_encoded`) — no re-cutout,
no re-encode — so the receiver gets a plain transparent image, the same as a
fresh sticker, and knows nothing of the sender's library. Saving a received
sticker **copies** the bytes in, so it outlives the source message's expiry or
deletion.

The app talks to the store through one seam, `StickerLibrary`
(`app/lib/chat/sticker_library.dart`), offered from the app root by a
`StickerLibraryScope` and backed by `CoreStickerLibrary` over the bridge; widget
tests run on a `FakeStickerLibrary`, touching neither the core nor the OS. The UI
is a save action on the cutout preview and a long-press "Save to my stickers" on
a received image, a **Stickers** tray in the composer's attachment sheet that
sends a saved sticker into the current chat, and a "Your stickers" screen to
delete, reorder and import. **Import** reuses the existing photo picker (as-is or
run through the on-device cutout); **export** through the OS share sheet is
deferred to a future change — it needs a `share_plus` dependency (a new
supply-chain surface), and the owner chose to ship this change import-only (owner,
2026-12-07). The MVP keeps the library on one device (no multi-device sync), as
single stickers (no packs).

**Many at once** (`attach-grid-stickers`, 2026-12-24). "New" in the tray takes one photo or
several. Several are cut out one at a time on a review screen, which keeps a small picture of
each and at most 64 MB of full cutouts, and makes the others again on save. What was saved,
already there or refused at the cap comes from the core's answers, so the app holds no limits.

### Video stickers (change `video-stickers`, owner 2026-12-26)

A silent loop of at most 3 seconds, made from a clip. It is an animated WebP in the same
`Image` body, so there is no proto or server change and older versions play it. The phone
reads square frames (`AVAssetImageGenerator`, `MediaCodec`) and only the core encodes
(`client/src/media/video_sticker.rs`), within `protocol::video_sticker`: 12 frames a second,
384 px (smaller when it does not fit), 512 KB. The round corners are what marks it as a sticker, through the ThumbHash, so
their radius cannot go under about 0.22 of the side. It plays in the chat only, at most at
its own pixels and never full screen; the tray, "Your stickers" and reduced motion show it
still.

### Text and size of stickers (change `sticker-text-sound`, owner 2026-12-26)

- **Text is part of the picture**, never a caption. The app lays it out, since Flutter shapes
  Malayalam and emoji, on a transparent square around the picture; the core blends that over
  the cutout or every frame (`client/src/media/sticker.rs`). The ThumbHash is taken without
  the text, which could hide the transparent corners that mark a sticker.
- **Reading aloud**: the words also travel in an extra RIFF block (`vyTX`) of the WebP,
  inside the encrypted picture. Every WebP reader skips blocks it does not know.
- **Size**: new stickers are at most 512 px and 512 KB, also imports and still ones saved from
  a message. An import without transparency gets round corners. The chat draws every sticker
  at most 180 points on its longest side; files already saved or received stay as they are.
- **Sound** of a video sticker is mono OGG/Opus in a second block (`vySN`, at most 3 s and
  32 KB, inside the 512 KB), so saving, sending again and forwarding keep it, and older
  versions play the picture. "Keep sound" is off at first. A receiver ignores a block that is
  not such a sound. On the first tap the core writes it beside the picture in the media
  cache, and it leaves with the picture.
- **Playing it**: muted until tapped, then once from the start. It takes turns with voice
  messages, mixes with music and obeys the iPhone's silent switch, as the in-app sounds do.

## Game referee (change `game-referee`)

A game in vyajena is an ordered `GameEvent` log; the board, turn and result are the
deterministic fold of that log (`games-engine`, extracted so the device core and
the referee share one rule source). Clients fold and discard, so nothing keeps an
authoritative result or a leaderboard. The **referee** is that keeper: a headless
process that joins a game group as an ordinary MLS **member** — it holds the group
keys legitimately and is an endpoint, never the blind relay — folds the log with
the same engine, and persists `result` + `player_stats` to its own store. The
client fold stays base truth (the referee is additive); an offline referee never
blocks play, and because MLS cannot hide a member, the referee is a **visible**
roster member the host must keep.

**Transport 2b — a separated federated service.** The referee runs its **own**
vyajena instance and joins a game group as a remote `@peer` member over a
server-federation link (`server-federation` #148, `multi-server-instances` #149,
hardened #151). Its device talks only to its own server; the chat server orders and
forwards `GameEvent`s across the link. The server-blind invariant holds: the referee
is a member reached over the link, not the relay, and no server stores `@peer`
membership in core group-state tables.

**Game groups are a distinct kind.** A game group is a named group that also carries
the game marker extension `0xF0A4` (beside `0xF0A1` admin, `0xF0A3` named). The blind
server never reads the marker — it classifies the group as a named group and applies
the named-group commit authority unchanged — while clients classify it as
`GroupKind::Game`. The referee folds and scores only game-marked groups, so it never
derives state from a chat group.

```mermaid
sequenceDiagram
    participant Alice as Alice@chat
    participant Chat as chat server (blind, home)
    participant Game as game server (referee's own)
    participant Ref as Referee@game (member)
    Alice->>Chat: GameEvent{move} (ciphertext)
    Chat->>Game: ForwardFromHome (ordered by server_seq)
    Game-->>Ref: deliver
    Note over Ref: decrypt → games-engine.fold
    Ref->>Ref: on finish → write result + player_stats
```

### The referee is the judge of Vyrds (change `vyrds-games`, owner 2026-12-25)

Vyrds is a tile word game with hidden racks, so a phone cannot judge it: whoever
folds the moves knows every tile. For this one game the referee is the judge. It
draws the seed, holds the bag and the racks in its own store, and a move counts
only when it accepts it. Pipopipette is untouched: phones still judge it and the
referee stays additive there.

Nothing new carries the game. Seats are filled with the game events every game
uses; three `silent` bodies in the chat's hidden game group carry the rest.

```mermaid
sequenceDiagram
    participant B as Bob's phone
    participant G as hidden game group (MLS)
    participant R as referee (refereed)
    participant A as Akira's phone
    participant C as Carol's phone (no seat)
    R->>G: RefereeHello (its key)
    B->>G: VyrdsDeviceKey (Bob's phone key)
    A->>G: VyrdsDeviceKey (Akira's phone key)
    B->>G: VyrdsToReferee (a move, sealed to the referee's key)
    Note over R: opens it, bound to the group and to the MLS sender;<br/>judges with the Vyrds library; stores the move
    R->>G: VyrdsFromReferee (public view + one sealed part per player device)
    G-->>B: opens his part: his rack
    G-->>A: opens her part: her rack
    G-->>C: reads the public view: no rack, no part
```

- **Sealed parts.** HPKE (X25519, HKDF-SHA256, ChaCha20-Poly1305), bound to the
  group id, the game id and the user and device it is for. A request is padded
  to one size; a view to a size bucket.
- **Who gets a part.** Only a device of a seated player that is a member of the
  group now and has announced a key. A refusal goes to its player's devices
  alone, with no public view. A device that holds no current view asks (a sync
  request) and is answered alone.
- **The public view carries no rack**, also after the game has ended. A device
  drops an answer whose public view holds a rack or cannot be read.
- **Bytes in, bytes out.** Moves, views, refusals and the ruleset are `vyrds.v1`
  bytes that vyajena passes on. The Vyrds crates are named in two folders only
  (`client/src/vyrds/`, `refereed/src/vyrds/`), all at one pinned revision, the
  same one the app takes the `vyrds_ui` game widget from.
- **`refereed` in three layers.** `judge` (pure: request + stored game → what to
  store, send and push), `parts` (pure: who gets a part, how an answer is split
  over messages), `serve` (the inbox, the store, sealing, sending). The store
  keeps the seed, one seat key per seat and the accepted moves; a game is their
  fold, so a restart loses nothing.
- **Alerts** are the existing sealed game pushes: the referee pushes the next
  player after it accepts a move, and nobody for a refusal or a sync.

What is **not** hidden:

- The chat server sees that silent messages move in a game group, their size
  and timing, and who sent each; it cannot tell a move from a sync request, and
  reads no tile.
- Every member of the game group, seated or not, sees the public view: the
  board, the scores, whose turn it is, the bag count, and that a tile exchange
  happened (a count, never the tiles).
- The referee sees everything about a Vyrds game: every rack, the bag and the
  seed. Its host must be trusted for this game, which it is not for
  Pipopipette or for chat.
- A game needs the referee up: a move waits, and the board says so, until the
  referee answers. The user can always end or leave the game meanwhile (next
  section).

### Nothing stays stuck on a user's screen (change `clear-stuck-games`, owner 2026-12-27)

Every feature or game that can wait, run or fail gives the user a visible way to end
or clear it on their device, which works offline and without the server, the referee
or another user answering. Its spec has a scenario for it and a test covers it.

For games, the core names one way out for each (cancel, decline, leave, resign or
hide). Taking it clears the game on the device at once; what tells the others is
queued.

- **A Vyrds game the referee never opened** is cancelled with the `GameResign` that
  exists. A device shows it as cancelled only while it holds no answer of the referee.
- **An answer of the referee always wins.** A cancel that crosses the first deal
  becomes a resignation sealed to the referee, made at move number 0. The referee
  refuses it once a move was accepted, so a late cancel never ends a played game.
- **A game left while the referee is away** owes the referee its resignation. The device
  sends it when it can, once per move number and referee key, until the game has ended.

### The referee is a service account (change `service-class-referee`, owner 2026-12-20)

The referee is not a user. It is the game server's one **service account**: no
`users` row, never in a list, a picker, a DM, an invite or an admin list, and only
ever a member of game groups. It lives only on its own game server; a chat server
offers it to its clients (`GetSelfResponse.referee`) from config and refuses to
start if that referee is on its own server or if it holds a service account
itself.

```mermaid
sequenceDiagram
    participant Owner
    participant Refd as refereed
    participant Game as game server
    Owner->>Refd: refereed identity (prints the public key + fingerprint)
    Owner->>Game: [referee_account] username + identity key, restart
    Note over Game: startup reconcile: provision / rotate / revoke, audited
    Refd->>Game: Devices.RegisterService(key, signed certificate)
    Game-->>Refd: user id (no invite, no JoinNotice, no lobby)
```

```mermaid
flowchart LR
  A["Alice@chat"] -- starts a game in a chat --> C["chat server<br/>(home of the hidden game group)"]
  C -- federation link --> G["game server"]
  G --> R["referee@game<br/>(service account, class REFEREE)"]
```

- **Account class.** Key lookups (`GetIdentityKeys`, `FetchKeyPackages`, the
  federation identity and KeyPackage responses) carry `AccountClass`. Clients pin
  it beside the identity key; a class change is a key change.
- **Hidden game groups.** Starting a game in a chat creates (once) or reuses that
  chat's game group through `GameGroups.CreateGameGroup`; the system adds the
  chat's members with games on and the referee, and keeps it in sync with the chat.
  Its commit authority follows the parent chat. Removal from it voids a game,
  never decides it (O10).
- **Games in channels** (change `channel-games`). The channels group has one game
  group for every channel; each event names its channel inside the encryption only.
  Seats are open, since nobody knows who joined a channel. Leaving a channel resigns
  its games, and archiving one voids them.
- **Rotation and revocation.** Editing `[referee_account]` revokes the old service
  device through the revoked-device path; a `PeerDeviceRevoked` link frame tells
  the chat server, which issues the server Removes in the groups it homes.
- **Threats.** A stolen referee key reaches only game groups: clients refuse to add
  a service device anywhere else, decode only `RefereeHello` from it, and accept it
  as referee only if it is of class REFEREE on another server. The service account
  is refused every RPC outside game play. The chat server sees which group is a
  chat's game group (stated plainly as metadata), not what is in it.

## Testing (change `test-pyramid`)

```mermaid
flowchart TB
  e2e["slow: one per flow<br/>client/bridge/bot tests that start TestServer"]
  svc["server tests over the TLS harness (parallel, ~24 s)"]
  unit["fast: protocol rules, engine::step, membership::decision,<br/>bridge::map, stores, pipelines"]
  unit --> svc --> e2e
```

- **Rules are fast tests.** The engine decides in `client::engine::step`
  (no network, store, clock or tokio; a test scans its imports). The
  server's commit decision is `membership::decision`. Bridge mapping is
  `bridge::map`. Pure cores are public modules, tested from `tests/`.
- **One slow test per flow.** A test that starts a server proves only what
  the full path can (devices converging, ordering, restart, TLS). Rule
  variants are fast tests.
- **CI runs what a change can break.** `.github/scripts/ci-changes.sh` reads
  the crates and their path dependencies from the `Cargo.toml` files, tests
  each changed crate and its dependents, and treats repo files a crate's
  tests read as declared inputs; `server/tests/server/test_inputs.rs` fails
  on an undeclared read. No nightly run.

## Future

Nothing here is built in the MVP, but the protocol leaves room for each.

- Muting one chat (the push would need an opaque per-device chat tag), leaving a DM, blocking
- User-created groups, then Discord-style servers (named groups are admin-only today)
- More media on the blob store built in `media-blobs`: picture transforms and stickers, albums, thumbnails (voice shipped in `audio-messages`, video in `video-messages`)
- A second blob backend (an object-storage bucket) behind the same trait
- P2P under conditions (media, voice, video) via iroh, server or relay as iroh-relay
- Encrypted per-user history store on the server, which also gives new devices history
- Federation between servers using `user@<server>` ids — substrate built and hardened
  (`server-federation` #148, #151, used by the game referee's 2b transport above);
  parked until a second real server exists (owner, 2026-12-17), with
  `push-across-operators`. Several server instances on one host are built
  (`server-instances` #149, live from server 0.10.0); the exploration behind both is
  `docs/multi-tenant-exploration.md`
- gRPC over HTTP/3 (tonic-h3) once it matures

## Open decisions

- [x] Multi-device in the MVP? **Yes** (core-wire-protocol): each device is an MLS member with a certificate signed by the user identity key; the first device holds that key and links the others; recovery is admin-driven.
- [x] Fingerprint verification in the MVP? **Replaced** (client-core): question-and-answer verification over a PAKE (CPace): both users type the answer to a question the asker picks, and the answer never leaves either device. It comes in its own `qa-verification` change right after the Flutter app (owner, 2026-11-11); the core already pins identity keys and warns when one changes.
- [x] Desktop clients in the MVP, or mobile only? **Mobile now, desktop later** (owner, 2026-11-11; flutter-app): the Flutter app targets iOS and Android only; desktop builds come in a later change.
- [x] Key rotation for idle groups? **Every 7 days, with jitter** (client-core): each device commits an update of its own leaf once it is 7 days old and replaces its last-resort KeyPackage once that is 7 days old, checking on connect and daily, with a random delay of up to an hour.
- [x] Max message size? **64 KB** of application ciphertext (core-wire-protocol); Commit envelopes, Welcome included, up to 256 KB.
- [x] Relay on the shared VM or its own VM? **Its own VM** (owner, 2026-11-15; relay), used by nothing else, with a static address behind a DNS name.
- [x] Build order? **Changed** (owner, 2026-11-11; flutter-app): 1. Server ✅, 2. Rust core library ✅, 3. Flutter app (iOS and Android; the first point where two people can chat locally, on two simulators), 4. question-and-answer verification (`qa-verification`), 5. relay and server deployment ✅ (relay first, real push (FCM/APNs) in the next change; owner, 2026-11-15), 6. the terminal client. (Was, server-core: server, core, terminal client, deployment, then the app with push.)
- [x] How does a locked-out admin recover? **Operator/host access, not a cryptographic recovery key** (owner, 2026-11-25; `admin-recovery`): the admin owns the self-hosted box, so a local `server admin-reset` (host access to the data directory, optionally plus a passphrase) re-seats the admin via the existing bootstrap + removed-user re-key paths. No network reset endpoint (that would be a catastrophic attack surface), and no stored break-glass key (another single point of failure). The re-keyed admin is a changed safety number to every member, who must acknowledge a re-trust prompt — never silently auto-accepted. Same-key recovery (keep the key, no re-trust) and quorum/badges are deferred to `trust-verification`.
- [x] How is the app distributed? **Privately first** (owner, 2026-11-15; app-release): a new Play app `com.purplechaamba.vyajena` on internal testing now, TestFlight internal testing once the owner's individual Apple account exists; Android 7.0+ and iOS 15.0+, iPhone only; name "Vyajena", icon "വ്യ"; export compliance `ITSAppUsesNonExemptEncryption = NO` on App Store Connect's own answer for standard algorithms outside France (was YES; France left out); upload key and certificate held only by the owner (Keychain + password manager), never in the repo or CI; policy at https://www.purplechaamba.com/vyajena/privacy/. The old vyajena Play app and its CI deployment are deleted once this app runs. A **public** listing waits for: the relay (reviewers must reach the server), in-app account deletion, report/block, real push, and Play's 12-tester closed test.
- [x] Manual presence — visibility scope and default (change `manual-presence`, owner 2026-11-26): the manual online/offline flag is **server-visible, non-content metadata** — the server and the people who may see you learn the flag you set yourself, and because it is manual there is **no activity inference** (the delivery-layer "offline after 90 s" stays internal and is never broadcast). It is low-sensitivity plaintext like push tokens and the mute set, touches no keys, and affects no content-secrecy invariant. **D1 visibility — shared-conversation:** the server sends a user's `PresenceUpdate` to every other user who shares a conversation with them (the lobby, a named group or a DM), which in practice is every member since everyone is in the lobby; a narrower contacts-only scope is deferred (no contacts concept exists). **D2 default — Offline:** a user who has never set the flag is Offline (private by default), the owner's choice over the originally proposed Online default. **UI:** a sliding `Switch` on the Profile screen (revised from the originally specced bottom-nav avatar swipe), with green/red presence dots on avatars in the chat list, Contacts and conversation headers; an unknown status shows no dot.
- [ ] Admin single-device lockout — standing safeguard (raised by `group-resync`, 2026-11-25, **owner to confirm**): a sole admin device that is wiped before `admin-reset` is run still means a host round-trip to recover (see the break-glass decision above). As a cheap standing safeguard the owner **should link a second admin device now**, so a lost phone is recovered from the other device over the normal device-linking path with no server access and no admin re-key (so no member re-trust prompt). This is operational advice, not a code change. A true in-band fix — co-signed admin **succession** (one admin device promotes another without host access) — remains **`replace-user` Phase 2**, deferred. `group-resync` itself only recovers *member* devices wedged behind the group epoch (orphaned-device self-recovery + a re-sync affordance); it does not change admin authority.
- [x] Sticker library scope (change `sticker-library`, owner 2026-12-07) — the owner's MVP defaults for the four open decisions: **OD1 sync — device-local, no multi-device sync** (the library lives only on the device that saved to it); **OD2 shape — single stickers, no packs** (a flat list, no grouping or sharing of sets); **OD3 what's savable — any image** (a cutout, a received image, or an imported photo as-is or run through the on-device cutout); **OD4 limits — a `protocol/` count + total-bytes cap** (`MAX_SAVED_STICKERS` = 200, `MAX_STICKER_LIBRARY_BYTES` = 64 MiB). Export through the OS share sheet is deferred to a future change (owner shipped import-only, 2026-12-07; it needs a `share_plus` dependency); multi-device sync and packs are later work behind the same seam.
- [x] Embedded in-app camera? **No — retired** (owner, 2026-12-07; change `in-app-camera` withdrawn): the `in-app-camera` change specced a fully embedded camera (the `camera` plugin, a live `CameraPreview`, an in-app shutter/flip/mode-toggle and an in-screen record timer) to replace the OS-camera hand-off. In practice the OS hand-off already shipped and meets the user-facing goal: a photo is captured with `ImageSource.camera` (`picture_picker.dart` `capture()`) and a video with `ImageSource.camera` capped at `videoMaxDuration` (`video_plugins.dart` `record()`), both offered from the composer's "Take photo / Choose from gallery" chooser, with `NSCameraUsageDescription` and the release-check allow-list already in place. Building the embedded camera would replace working, reviewed code and add a new `camera` dependency plus an `android.permission.CAMERA` (re-triggering Play's data-safety review) for only a live-preview polish gain — not worth it on its own. An embedded camera is reconsidered only if a **live point-the-camera sticker/effects** experience is wanted (it would be the natural home for the `CameraSource` seam); plain capture stays on the OS hand-off.
