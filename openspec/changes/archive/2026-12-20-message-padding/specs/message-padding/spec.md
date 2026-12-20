## ADDED Requirements

### Requirement: Application messages are padded to buckets
The core SHALL pad every `APPLICATION` envelope it sends with RFC 9420
`PrivateMessageContent` padding, so that the encrypted content (the
`PrivateMessage.ciphertext` field, AEAD tag included) is exactly one of
`protocol::message_padding::APPLICATION_BUCKETS`: 256, 512, 1024, 2048, 4096,
8192, 16384, 32768 and 65,024 bytes. It SHALL use the smallest bucket that
holds the encoded `Content`, its length prefix, the signature and the AEAD tag,
whatever the body (`Text`, `Image`, `Audio`, `Video`, `GameEvent`,
`GroupSettings`, `Profile`, `Delete`, `ChannelDirectory`) and whether the
envelope is `silent`, and SHALL pad from the first send after the upgrade in
groups created before it. Commits and proposals stay `PublicMessage` and are not
padded. The core enforces this; the server is unchanged.

#### Scenario: A short text and a small game move look alike
- **WHEN** Alice sends the text "on my way" in the lobby, and Bob sends a
  `GameEvent{move}` on a 3×3 board in a two-player game in their DM
- **THEN** both `APPLICATION` envelopes carry a 256-byte encrypted content

#### Scenario: Text length shows only its bucket
- **WHEN** Alice sends one text of 200 characters and another of 380 characters
  in the group "Trip"
- **THEN** both envelopes carry a 512-byte encrypted content and the same total
  ciphertext size

#### Scenario: A group from before the upgrade
- **WHEN** Alice's phone, upgraded, sends its first text in a DM it opened before
  the upgrade
- **THEN** the envelope is padded to its bucket like one in a new group

### Requirement: Padded sizes stay within the server's limits
The core SHALL keep every padded `APPLICATION` envelope within
`protocol::wire_transport::MAX_APPLICATION_CIPHERTEXT_BYTES` (65,536 bytes),
and SHALL therefore refuse to send a `Content` larger than `MAX_CONTENT_BYTES`
(`MAX_APPLICATION_CIPHERTEXT_BYTES - 1024`), as it refuses an oversized text
today. It SHALL keep every padded blob within the cap the core already enforces
for it: `protocol::blob_store::MAX_BLOB_BYTES` for a picture or voice message
and the server's advertised `ServerInfo.Limits.max_video_blob_bytes` for a
video. The core enforces this; the server's checks (`TOO_LARGE` for an
envelope, `INVALID_ARGUMENT` for a blob over its configured cap) are unchanged.

#### Scenario: The largest text still sends
- **WHEN** Alice sends a text whose encoded `Content` is `MAX_CONTENT_BYTES`
- **THEN** it is padded to the 65,024-byte bucket and the server accepts the
  `APPLICATION` envelope

#### Scenario: A large picture is padded to the cap, not past it
- **WHEN** Alice sends a picture whose WebP is more than 2 MiB minus 40 bytes
  (and at most `MAX_IMAGE_BYTES`) in a group where blob padding is on
- **THEN** its blob is exactly `MAX_BLOB_BYTES`, `Image.blob_size` says so, and
  `Blobs.UploadBlob` is accepted

### Requirement: Padded and unpadded messages both decrypt
The core SHALL accept both padded and unpadded `APPLICATION` envelopes and
SHALL never refuse one for its padding size, so that devices on older app
versions and upgraded ones exchange messages in both directions during the
rollout. It SHALL refuse an envelope whose padding bytes are not all zero, as
RFC 9420 requires. The core enforces this.

#### Scenario: An old app receives a padded message
- **WHEN** Alice's upgraded phone sends a padded text in the lobby and Bob's
  phone runs an app from before this change
- **THEN** Bob's phone decrypts and shows the text

#### Scenario: An upgraded core receives an unpadded message
- **WHEN** Bob's old app sends an unpadded text in the lobby
- **THEN** Alice's upgraded phone decrypts and shows it

### Requirement: Blobs are padded to size buckets
The core SHALL, when blob padding is on for the group (Blob padding waits for
every member's app), pad each picture, voice message and video blob with zero
bytes inside its XChaCha20-Poly1305 encryption, so that the blob's total size is
the smallest `protocol::message_padding::blob_bucket` that holds the media and
the 40 bytes of nonce and tag: a size `2^k · {1, 1.25, 1.5, 1.75}` with `k ≥ 16`
(at least 64 KiB), or the applicable cap when the next bucket is above it. It
SHALL set `media_size` in the `Image`, `Audio` or `Video` body to the real
media length and `blob_size` to the padded blob size. The padding decision and
sizes SHALL be fixed when the message is stored, so a retried upload or a
resend uploads identical bytes. The core enforces this.

#### Scenario: Voice messages of different lengths
- **WHEN** Alice sends a 5-second and a 15-second voice message in the group
  "Trip" with blob padding on
- **THEN** both blobs uploaded with `Blobs.UploadBlob` are 65,536 bytes

#### Scenario: A retried upload is byte-identical
- **WHEN** Alice's upload of a padded picture fails on the network and the core
  retries it
- **THEN** the retry uploads the same bytes under the same `blob_id` and the
  server answers with the same `expires_at`

### Requirement: Blob padding waits for every member's app
The core SHALL list the marker extension type `0xF0A7`
(`protocol::message_padding::PADDING_EXTENSION_TYPE`, no data) in the
capabilities of every KeyPackage and leaf it makes, and SHALL pad a blob only
when every leaf of the target group lists `0xF0A7` at the moment the message is
stored; otherwise it SHALL send the blob unpadded with `media_size` 0, as before
this change. Application message padding is not gated. The core enforces this.

#### Scenario: One old app keeps blob padding off
- **WHEN** Alice sends a picture in the lobby while Bob's phone, still on an app
  from before this change, has a leaf without `0xF0A7`
- **THEN** the blob is the WebP plus 40 bytes and `Image.media_size` is 0

#### Scenario: The last member updates
- **WHEN** Bob's phone updates its app and its own-leaf update commit lists
  `0xF0A7`, and then Alice sends a picture in the lobby
- **THEN** the blob is padded to its bucket and `Image.media_size` holds the
  WebP's length

### Requirement: The own leaf lists the core's current capabilities
Every own-leaf update commit the core makes SHALL set its leaf's capabilities to
the core's current capabilities, and a core that lists `0xF0A7` SHALL, on its
first start after the upgrade, treat its own leaf as due for rotation in every
group where that leaf does not list `0xF0A7`, waiting the usual random delay up
to `protocol::group_membership::ROTATION_MAX_JITTER` before committing. This is
the own-leaf update every member may commit (group-membership: Commit
authority). The core enforces this; the server accepts it as any own-leaf
update.

#### Scenario: Upgrade refreshes the leaf
- **WHEN** Bob's phone starts for the first time after updating to an app that
  lists `0xF0A7`, and its leaf in the group "Trip" does not list it
- **THEN** within `ROTATION_MAX_JITTER` it commits an update of its own leaf whose
  capabilities list `0xF0A7`, and the server accepts the `COMMIT`

### Requirement: Padded blobs are stripped and checked
The core SHALL use a downloaded blob's whole plaintext when the body's
`media_size` is 0, and otherwise SHALL require `media_size` to be at most
`blob_size - 40` (else the body is invalid), SHALL require every plaintext byte
after `media_size` to be zero (else the blob does not decrypt), and SHALL keep
and cache only the first `media_size` bytes. Dart never sees padding. The core
enforces this.

#### Scenario: A padded picture opens
- **WHEN** Bob's upgraded phone downloads Alice's padded picture with
  `Blobs.DownloadBlob`
- **THEN** it shows the WebP of exactly `Image.media_size` bytes and caches that

#### Scenario: Non-zero padding is refused
- **WHEN** a blob's plaintext has a non-zero byte after `media_size`
- **THEN** the core reports that the blob does not decrypt and shows no picture

#### Scenario: An unpadded blob from an old app
- **WHEN** Bob's old app sends a voice message, whose `Audio` has no
  `media_size`
- **THEN** Alice's upgraded phone plays the whole decrypted Ogg as before
