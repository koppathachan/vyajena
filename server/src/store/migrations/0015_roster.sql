-- Change `roster-of-record`: the server's per-group intended-membership record,
-- keyed by a per-group pseudonym (member_ref), plus the device->ref map a device
-- presents via Keys.PresentMemberRef. Additive; no existing table changes.

-- group-roster: Roster of record. The intent — who should be in the group —
-- separate from the MLS tree (mls_members), which is the realization. Written
-- only on an explicit add (a device presents its ref after being added), an
-- explicit remove (a revoke / Admin.RemoveUser sets removed_at), or a re-key,
-- never by the inactivity path (group-membership: Liveness never shrinks a
-- group). A set removed_at is a kept tombstone: the entry records who was
-- removed and when, and is never deleted. A member is a per-group member_ref
-- (group-roster: Pseudonymous member reference), never a username. role:
-- 1 = member, 2 = admin (membership.proto Role).
CREATE TABLE group_membership (
    group_id   BLOB NOT NULL,
    member_ref BLOB NOT NULL CHECK (length(member_ref) = 16),
    role       INTEGER NOT NULL CHECK (role IN (1, 2)),
    added_at   INTEGER NOT NULL,
    removed_at INTEGER,
    PRIMARY KEY (group_id, member_ref)
) STRICT;

-- group-roster: Pseudonymous member reference. Which per-group ref each device
-- presented (Keys.PresentMemberRef), so the reconciler can map an MLS leaf to a
-- roster member. One ref per (group, device). Kept after the leaf leaves, so a
-- member missing from the tree still maps back to the device to re-add. The
-- server stores the opaque ref only; it never derives or inverts it.
CREATE TABLE member_ref_devices (
    group_id   BLOB NOT NULL,
    device_id  BLOB NOT NULL REFERENCES devices (device_id),
    member_ref BLOB NOT NULL CHECK (length(member_ref) = 16),
    PRIMARY KEY (group_id, device_id)
) STRICT;

CREATE INDEX member_ref_devices_by_ref ON member_ref_devices (group_id, member_ref);
