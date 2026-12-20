-- Change `service-class-referee`, owner decision O9 (hidden-game-groups: The
-- chat server sees which group is a chat's game group). A hidden game group is
-- stored as a named group with the MLS group id of its parent chat. At most one
-- open game group per parent (Each chat has at most one hidden game group).
ALTER TABLE mls_groups ADD COLUMN parent_group_id BLOB REFERENCES mls_groups (group_id);

CREATE UNIQUE INDEX one_game_group_per_parent ON mls_groups (parent_group_id)
    WHERE parent_group_id IS NOT NULL AND closed_at IS NULL;
