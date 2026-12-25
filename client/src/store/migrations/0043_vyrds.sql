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
-- last posted in each game group, and the referee key (`RefereeHello.key_id`)
-- the group had then; the private half is only in the key store.
CREATE TABLE IF NOT EXISTS vyrds_key_posts (
    group_id       BLOB PRIMARY KEY,
    public_key     BLOB NOT NULL,
    referee_key_id BLOB NOT NULL
) WITHOUT ROWID;

-- vyrds-games: The referee is the judge of a Vyrds game. The referee's newest
-- answer per game: the number of accepted moves, the table with no rack, this
-- device's own view with the move number it was made at, the ruleset and the
-- refusal of this device's last move. The views are `vyrds.v1` bytes.
CREATE TABLE IF NOT EXISTS vyrds_tables (
    chat            INTEGER NOT NULL,
    game_id         BLOB    NOT NULL,
    move_number     INTEGER NOT NULL,
    public_view     BLOB    NOT NULL,
    own_view        BLOB    NOT NULL,
    own_move_number INTEGER NOT NULL,
    ruleset         BLOB    NOT NULL,
    refusal         BLOB    NOT NULL,
    PRIMARY KEY (chat, game_id)
) WITHOUT ROWID;

-- vyrds-games: The game waits for the referee. The requests this device sent
-- and the referee has not answered yet.
CREATE TABLE IF NOT EXISTS vyrds_requests (
    chat        INTEGER NOT NULL,
    game_id     BLOB    NOT NULL,
    request_id  BLOB    NOT NULL,
    move_number INTEGER NOT NULL,
    is_move     INTEGER NOT NULL,
    PRIMARY KEY (chat, game_id, request_id)
) WITHOUT ROWID;

-- On a referee's core only: the device keys and the sealed requests sent to
-- it, in the order they arrived, until the referee daemon takes them. A row
-- is a device key (`device_key` set) or a request (the other four set).
CREATE TABLE IF NOT EXISTS vyrds_referee_inbox (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    group_id      BLOB NOT NULL,
    sender_user   TEXT NOT NULL,
    sender_device BLOB NOT NULL,
    device_key    BLOB NOT NULL,
    key_id        BLOB NOT NULL,
    game_id       BLOB NOT NULL,
    enc           BLOB NOT NULL,
    ciphertext    BLOB NOT NULL
);

-- vyrds-games: Vyrds is offered only when the referee plays it. The game
-- kinds `Devices.GetSelf` last listed in `referee_game_kinds`.
CREATE TABLE IF NOT EXISTS offered_game_kinds (
    kind INTEGER PRIMARY KEY
) WITHOUT ROWID;
