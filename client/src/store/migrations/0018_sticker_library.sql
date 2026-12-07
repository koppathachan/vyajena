-- sticker-library task 3.1: the device-local saved-sticker library (change
-- `sticker-library`; client-runtime: Saved sticker store). A saved sticker is an
-- ordinary transparent WebP (sticker-library: A saved sticker is still an
-- ordinary image); its encoded bytes live here in the database, device-local and
-- never uploaded or synced. `content_hash` is the SHA-256 of the WebP, so the
-- same sticker saved twice is deduplicated. `position` orders the tray, lower
-- first (a freshly saved sticker goes to the front). Times are Unix milliseconds.
CREATE TABLE sticker_library (
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    webp         BLOB NOT NULL,
    width        INTEGER NOT NULL CHECK (width > 0),
    height       INTEGER NOT NULL CHECK (height > 0),
    thumbhash    BLOB NOT NULL,
    content_hash BLOB NOT NULL UNIQUE CHECK (length(content_hash) = 32),
    size         INTEGER NOT NULL CHECK (size > 0),
    position     INTEGER NOT NULL,
    created_at   INTEGER NOT NULL
) STRICT;

CREATE INDEX sticker_library_by_position ON sticker_library (position);
