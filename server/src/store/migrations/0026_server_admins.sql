-- Change `co-admins` (admin-roles: Server-admin status is server state, never a
-- group roster). The server-admins the owner-admin promoted; the owner-admin
-- (`admin_username` in the config) is implicitly one and never listed here.
CREATE TABLE server_admins (
    username    TEXT PRIMARY KEY,
    promoted_at INTEGER NOT NULL
) STRICT;

-- admin-roles: Admin sets reach only version 6 apps. Whether the KeyPackage
-- lists the admin-set marker 0xF0A6; a device whose last-resort KeyPackage
-- lists it runs a version 6 core.
ALTER TABLE key_packages ADD COLUMN admin_set_capable INTEGER NOT NULL DEFAULT 0
    CHECK (admin_set_capable IN (0, 1));

-- admin-roles: Group admin set in the group context. A copy of each group's
-- 0xF0A1 value as its last saved state has it, so the join and re-add notices
-- can find a group's admins without loading its MLS state: NULL until the group
-- is next saved (the server then reads the state), empty for a DM.
ALTER TABLE mls_groups ADD COLUMN admin_set BLOB;
