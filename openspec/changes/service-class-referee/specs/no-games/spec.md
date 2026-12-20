## MODIFIED Requirements

### Requirement: Admin devices remove opted-out members from game groups
An admin device SHALL commit, for each game group (context carries `0xF0A4`) it
administers and each member it holds `games_off = true` for, a Remove of all
that member's devices from that game group. In a DM's hidden game group, which has no
admin, the other DM user's device SHALL commit the Remove of the opted-out user's
devices. It SHALL send no content into the group that gives the
reason, and SHALL show the reason only on its own screen. The commit SHALL be an
ordinary Remove under the game group's commit authority (hidden-game-groups: Hidden
game group commit authority follows its parent), which the server and every client
already enforce. The removing device enforces when it removes.

#### Scenario: Host removes Bob from Room
- **WHEN** the admin's device of "Weekend" receives Bob's `Profile` with
  `games_off = true` in the lobby, and Bob is a member of "Weekend"'s game group
- **THEN** the admin's device commits a Remove of Bob's leaves in that game group,
  sends no `Text` or `GroupSettings` about it there, and shows "Bob turned games off"
  on the admin's device only

#### Scenario: Two co-admins act at once
- **WHEN** two admin devices of "Weekend" both commit a Remove of Bob's leaves from
  its game group
- **THEN** one commit wins under the existing ordering, and the other admin
  device, seeing Bob already gone, commits nothing more

#### Scenario: Alice removes Bob from their DM's game group
- **WHEN** Bob turns games off while in the Alice–Bob DM's game group
- **THEN** Alice's device commits a Remove of Bob's devices from it, and Bob stays in
  the DM

### Requirement: Admin devices do not add opted-out members to game groups
A device SHALL refuse to commit an Add of any device of a member whose
`Profile` has `games_off = true` into a game group, and the sync pass SHALL leave such
members out of a hidden game group's desired set. The client enforces this.

#### Scenario: Sync skips Bob
- **WHEN** the admin's device syncs "Weekend"'s game group and Bob has games off
- **THEN** the admin's device commits no Add of Bob's devices
