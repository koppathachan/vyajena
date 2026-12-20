## MODIFIED Requirements

### Requirement: Blob padding waits for every member's app
The core SHALL list the marker extension type `0xF0A7`
(`protocol::message_padding::PADDING_EXTENSION_TYPE`, no data) in the
capabilities of every KeyPackage and leaf it makes, and SHALL pad every blob it
sends, whatever the target group's leaves list: every device that can connect
runs an app that strips the padding (wire-transport: Minimum app version is
enforced). Application message padding is not gated either. The core enforces
this; the server enforces the minimum.

#### Scenario: A stale leaf does not turn padding off
- **WHEN** Alice sends a picture in the lobby while a long-inactive phone's lobby
  leaf does not list `0xF0A7`
- **THEN** the blob is padded to its bucket and `Image.media_size` holds the
  WebP's length

### Requirement: The own leaf lists the core's current capabilities
Every own-leaf update commit the core makes SHALL set its leaf's capabilities to
the core's current capabilities, and a core SHALL, on its first connect after an
upgrade, commit an update of its own leaf in every group where that leaf does not
list the core's current capabilities, at once and with no random delay
(group-membership: Own leaf rotation). This is the own-leaf update every member
may commit (group-membership: Commit authority). The core enforces this; the
server accepts it as any own-leaf update.

#### Scenario: Upgrade refreshes the leaf
- **WHEN** Bob's phone connects for the first time after updating to an app that
  lists `0xF0A7`, and its leaf in the group "Trip" does not list it
- **THEN** on that connect it commits an update of its own leaf whose capabilities
  list `0xF0A7`, and the server accepts the `COMMIT`
