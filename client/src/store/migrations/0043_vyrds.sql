-- Change `vyrds-games`: what the core keeps of Vyrds games.
-- `IF NOT EXISTS` keeps this migration safe to re-apply.

-- vyrds-games: Seats are filled with the game events. One row per `GameEvent`
-- of kind Vyrds, per chat and game, in the server's order. The seats are the
-- fold of these rows (`protocol::vyrds_games::Seats`); the Pipopipette log
-- (`game_events`) never holds one.
CREATE TABLE IF NOT EXISTS vyrds_seat_events (
    chat        INTEGER NOT NULL,
    game_id     BLOB    NOT NULL,
    server_seq  INTEGER NOT NULL,
    sender_user TEXT    NOT NULL,
    event       BLOB    NOT NULL,
    PRIMARY KEY (chat, game_id, server_seq)
) WITHOUT ROWID;

-- vyrds-games: A device announces its Vyrds key. The public key this device
-- last posted in each game group; the private half is only in the key store.
CREATE TABLE IF NOT EXISTS vyrds_key_posts (
    group_id   BLOB PRIMARY KEY,
    public_key BLOB NOT NULL
) WITHOUT ROWID;

-- vyrds-games: Vyrds is offered only when the referee plays it. The game
-- kinds `Devices.GetSelf` last listed in `referee_game_kinds`.
CREATE TABLE IF NOT EXISTS offered_game_kinds (
    kind INTEGER PRIMARY KEY
) WITHOUT ROWID;
