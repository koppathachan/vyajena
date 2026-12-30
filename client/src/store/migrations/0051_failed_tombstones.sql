-- Own messages both deleted and failed leave the chat (message-deletion: Sender
-- clears their own unsent message). The rows are found and hidden in Rust
-- (`messages::hide_failed_tombstones`); no schema change.
SELECT 1;
