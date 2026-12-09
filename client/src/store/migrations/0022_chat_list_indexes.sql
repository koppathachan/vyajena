-- Change `chat-list-fast-load`: the chat list reads, per chat, its newest chat
-- message time and its unread count. Both filter on `kind` (and `outgoing`),
-- which `messages_by_chat` does not cover, so each walked every row of the chat
-- and its content. These indexes answer both from the index alone: the newest
-- time is one seek, the unread count a range over `local_id` (the rowid, which
-- every index carries last).
CREATE INDEX messages_chat_newest ON messages (chat_id, kind, created_at);
CREATE INDEX messages_chat_unread ON messages (chat_id, kind, outgoing);
