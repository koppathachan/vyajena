-- Change `tls-key-rotation`: wire-transport: Rotation authority, TLS key
-- rotation. Beside `tls_pin`: the server's TLS rotation authority public key
-- this device holds (NULL until an invite, a link approval or a connection to
-- the pinned key gives it one) and the highest rotation statement sequence it
-- accepted (0 before any).
ALTER TABLE account ADD COLUMN tls_rotation_authority BLOB
    CHECK (tls_rotation_authority IS NULL OR length(tls_rotation_authority) = 32);
ALTER TABLE account ADD COLUMN tls_rotation_seq INTEGER NOT NULL DEFAULT 0;
