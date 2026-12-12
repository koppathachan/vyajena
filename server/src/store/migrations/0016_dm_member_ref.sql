-- Change `roster-of-record` (sub-commit `roster: DM by ref`): a DM's two members
-- by per-group member_ref, beside the transitional dm_user_a/b (design D5). The
-- ref in `member_ref_a` is dm_user_a's, `member_ref_b` is dm_user_b's. Additive
-- and nullable: a DM opened by an older core, or whose peer has not presented
-- yet, has one or both unset, and the DM still works addressed by dm_user_a/b.
ALTER TABLE mls_groups ADD COLUMN member_ref_a BLOB;
ALTER TABLE mls_groups ADD COLUMN member_ref_b BLOB;
