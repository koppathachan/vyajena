-- Change `channels`: the one channels group (kind `channels`), channels-capable
-- KeyPackages, the clear channel tag on envelopes and each user's private
-- channel subscriptions. SQLite cannot change a CHECK, so `mls_groups` is
-- rebuilt; the runner turns foreign keys off around migrations and checks them
-- before the commit.

CREATE TABLE mls_groups_new (
    group_id        BLOB PRIMARY KEY,
    kind            TEXT NOT NULL CHECK (kind IN ('system', 'named', 'dm', 'channels')),
    epoch           INTEGER NOT NULL,
    pi_sender_index INTEGER NOT NULL,
    created_at      INTEGER NOT NULL,
    dm_user_a       TEXT,
    dm_user_b       TEXT,
    closed_at       INTEGER,
    member_ref_a    BLOB,
    member_ref_b    BLOB,
    CHECK ((kind = 'dm') = (dm_user_a IS NOT NULL)),
    CHECK ((dm_user_a IS NULL) = (dm_user_b IS NULL)),
    CHECK (dm_user_a < dm_user_b),
    CHECK (kind NOT IN ('system', 'channels') OR closed_at IS NULL)
) STRICT;

INSERT INTO mls_groups_new (group_id, kind, epoch, pi_sender_index, created_at,
                            dm_user_a, dm_user_b, closed_at, member_ref_a, member_ref_b)
SELECT group_id, kind, epoch, pi_sender_index, created_at, dm_user_a, dm_user_b,
       closed_at, member_ref_a, member_ref_b
FROM mls_groups;

DROP TABLE mls_groups;
ALTER TABLE mls_groups_new RENAME TO mls_groups;

CREATE UNIQUE INDEX one_system_group ON mls_groups (kind) WHERE kind = 'system';
CREATE UNIQUE INDEX one_open_dm_per_pair ON mls_groups (dm_user_a, dm_user_b)
    WHERE kind = 'dm' AND closed_at IS NULL;
-- channels: The channels group. At most one.
CREATE UNIQUE INDEX one_channels_group ON mls_groups (kind) WHERE kind = 'channels';

-- channels: Channels reach only version 5 apps. Whether a KeyPackage's
-- capabilities list 0xF0A5. Everything uploaded before is from an older core.
ALTER TABLE key_packages ADD COLUMN channels_capable INTEGER NOT NULL DEFAULT 0
    CHECK (channels_capable IN (0, 1));

-- channels: Channel posts carry the channel id. The clear 16-byte tag of a
-- channel post; NULL on every other envelope.
ALTER TABLE envelopes ADD COLUMN channel_id BLOB
    CHECK (channel_id IS NULL OR length(channel_id) = 16);

-- channels: Join and leave a channel. A user's private subscription set:
-- opaque channel ids only, never names or content.
CREATE TABLE channel_subscriptions (
    username   TEXT NOT NULL,
    channel_id BLOB NOT NULL CHECK (length(channel_id) = 16),
    PRIMARY KEY (username, channel_id)
) STRICT, WITHOUT ROWID;
