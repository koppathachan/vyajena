-- Change `channel-games`: where in the server's order each channel was archived
-- (channels: Archiving a channel voids its unfinished games). `chat` is the
-- channel's chat id; `server_seq` is the first directory that archived it.
CREATE TABLE IF NOT EXISTS channel_archives (
    chat       INTEGER PRIMARY KEY,
    server_seq INTEGER NOT NULL
) STRICT;
