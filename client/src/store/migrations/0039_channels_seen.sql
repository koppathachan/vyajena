-- Change `channels-tab-and-cards`: the channels the user has had in view in the
-- Channels list. A live, named channel that is neither joined nor here puts the
-- dot on the Channels tab. Never sent.

CREATE TABLE IF NOT EXISTS channels_seen (
    channel_id BLOB PRIMARY KEY CHECK (length(channel_id) = 16)
) STRICT;
