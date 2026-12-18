-- Change `tls-key-rotation`: wire-transport: Rotation readiness report. The
-- SHA-256 of the TLS rotation authority each device reported at its last
-- `Devices.Authenticate`; NULL when it reported none (or never authenticated
-- with a version that sends it). Read only by `rotate-tls status`.
ALTER TABLE devices ADD COLUMN tls_rotation_authority_sha256 BLOB
    CHECK (tls_rotation_authority_sha256 IS NULL OR length(tls_rotation_authority_sha256) = 32);
