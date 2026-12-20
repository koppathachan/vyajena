# server-runtime Specification

## Purpose
TBD - created by archiving change server-core. Update Purpose after archive.
## Requirements
### Requirement: Configuration
The server SHALL read its settings from one TOML file given on the command
line: server id, admin username, listen address, database path and key
directory, plus an optional public address (the relay's `host:port`, written
into invite payloads, defaulting to the listen address) and an optional
`[blob_store]` backend (its `backend`, and for the filesystem backend a stable
`path` where encrypted image blobs are stored; when the table is absent the blob
feature is off). It SHALL also read an optional `[app]` table with
`latest_version` and `min_version` (each optional, a dotted numeric app version
such as `"1.6.0"`, advertised on `ServerInfo` for the update nudge), each
defaulting to unset, so an absent table or field advertises the empty string and
triggers no nudge. It SHALL refuse to start, naming the bad field, if a setting
is missing, invalid or unknown, and SHALL log the effective non-secret settings
once at startup.

#### Scenario: Missing admin username
- **WHEN** the admin starts the server with a config file that has no admin
  username
- **THEN** the server exits with an error naming `admin_username` and opens no
  port

#### Scenario: Behind the relay
- **WHEN** the server starts with `listen_address = "127.0.0.1:8443"` and
  `public_address = "203.0.113.10:443"`
- **THEN** it accepts connections only on loopback, and the bootstrap invite and
  every `Admin.CreateInvite` payload name `203.0.113.10:443`

#### Scenario: Blob store configured
- **WHEN** the server starts with `[blob_store]` `backend = "filesystem"` and
  `path = "/srv/vyajena-blobs"` on the mounted drive
- **THEN** it stores image blobs there and serves the `Blobs` RPCs

#### Scenario: App versions configured
- **WHEN** the server starts with `[app]` `latest_version = "1.6.0"` and
  `min_version = "1.4.0"`
- **THEN** it advertises both on `ServerInfo` and logs them among the effective
  settings at startup

#### Scenario: Bad app version refused
- **WHEN** the server starts with `[app]` `min_version = "latest"`
- **THEN** it exits with an error naming `app.min_version` and opens no port

### Requirement: First start
On first start with an empty key directory the server SHALL generate its TLS key
pair and its MLS external sender key pair, write each private key with file mode
0600, and print the TLS key pin (SHA-256 of the SubjectPublicKeyInfo) to its log.
On later starts it SHALL reuse the stored keys, so the pin never changes.

#### Scenario: Fresh server
- **WHEN** the server starts with an empty key directory
- **THEN** it creates both key files with mode 0600 and logs the TLS pin

#### Scenario: Restart keeps the pin
- **WHEN** the server is restarted
- **THEN** it logs the same TLS pin as before

### Requirement: Durable storage
The server SHALL store all state in one SQLite database in WAL mode with full
synchronous commits, with file mode 0600, and SHALL apply schema migrations at
start. It SHALL send `Accepted` only after the transaction holding the envelope
and its queue and log entries has committed.

#### Scenario: Power cut after Accepted
- **WHEN** the server loses power right after Alice's phone receives `Accepted`
- **THEN** after restart the envelope is still queued for every recipient

### Requirement: Push provider interface
The server SHALL send wake pings through a push provider interface. When no real
provider is configured it SHALL use a logging provider that records only the
recipient device id and platform, never content, sender or group.

#### Scenario: Local wake ping
- **WHEN** a message is queued for Bob's offline phone on a server without a push
  provider configured
- **THEN** the server logs one wake ping for Bob's phone's device id and sends
  nothing

### Requirement: Running locally
The server SHALL run on a developer machine without root, listening on a
configurable unprivileged port, with the same TLS pinning, authentication and
storage as on the server.

#### Scenario: Developer run
- **WHEN** the owner starts the server with the example local config
- **THEN** it listens on `127.0.0.1:8443`, prints the TLS pin and the bootstrap
  invite, and accepts a pinned TLS connection

### Requirement: Graceful stop
The server SHALL stop cleanly on `SIGTERM` as well as on Ctrl-C: it stops
accepting connections, finishes the transaction in progress, closes the database,
and exits with status 0.

#### Scenario: systemd stops the service
- **WHEN** systemd stops the server while Alice's message is being accepted
- **THEN** either Alice gets `Accepted` and the message is stored, or she gets no
  answer and resends it after the restart; the server exits with status 0

### Requirement: Blob storage degrades gracefully
The server SHALL store image blobs only through the configured `[blob_store]`
backend, never in the SQLite database or on the main storage. When no backend is
configured, or the configured backend is unavailable (its path not mounted or
not writable, or a remote store unreachable), the server SHALL still start and
serve all messaging and SHALL answer every `Blobs` RPC with `UNAVAILABLE`,
writing no blob to the main storage. The server enforces this.

#### Scenario: Backend path not mounted
- **WHEN** the server starts with the filesystem backend configured but its
  drive not mounted at the stable path
- **THEN** it serves text messaging and answers `Blobs` RPCs with `UNAVAILABLE`,
  and writes no blob to internal storage

#### Scenario: Backend returns
- **WHEN** the drive is mounted at the stable path and the server restarted
- **THEN** the `Blobs` RPCs serve blobs from the backend

### Requirement: Effective configuration is logged at startup
The server SHALL log, once at startup, the effective value of every configurable
limit together with the non-secret base settings (server id, admin username,
listen and public address, whether a blob store is configured and its backend),
so an operator can see what is in force without reading the source. The configurable
limits SHALL include `commit_log_ttl` — how long a commit-log entry (`COMMIT` /
`PROPOSAL` / `WELCOME`) is kept for a device that has not acknowledged it
(message-delivery: Commit log) — defaulting to 30 days and SHALL be `>= queue_entry_ttl`;
the server SHALL refuse to start, naming the field, if it is shorter. It SHALL NOT
log any secret — no keys, no key-file contents, and never message content. The
server enforces this.

#### Scenario: Operator sees the limits in force
- **WHEN** the server starts
- **THEN** its log shows the effective `inactivity_timeout`, `queue_entry_ttl`,
  `queue_cap`, `commit_log_ttl` and the other limits, and the server id and
  addresses, so the operator can confirm what is running

#### Scenario: commit_log_ttl shorter than queue_entry_ttl
- **WHEN** the server starts with `commit_log_ttl` set below `queue_entry_ttl`
- **THEN** it exits with an error naming `commit_log_ttl` and opens no port

#### Scenario: No secret is logged
- **WHEN** the startup configuration is logged
- **THEN** no private key, key-file content or message content appears in the log

### Requirement: Private logs
The server SHALL NOT write a raw device id, a message body or ciphertext, a session
token or an invite code to its logs or metrics; a device id SHALL appear only as
a short stable hash (`redact`), so lines can be correlated without revealing the
id. The server enforces this at every `tracing` call site.

#### Scenario: A device id is logged as a hash
- **WHEN** Bob's device opens its `Messaging.Connect` stream and the server logs it
- **THEN** the line shows `device=<12-hex-hash>` and nowhere the raw device id

#### Scenario: No secret or content in the logs
- **WHEN** the server handles a `Messaging.Connect` carrying a session token, a
  message with a body, and (for the admin) an invite code
- **THEN** none of the token, the body/ciphertext or the invite code appears in
  any log line or metric event

### Requirement: Connection metrics
The server SHALL emit, for each opened `Messaging.Connect` stream, a structured
event carrying `open_ms` (the time in the Connect task from it starting to the
stream registering), `reopens` (how many times that device's stream has opened
this run) and `active_streams` (the count of live streams), with the device id
redacted. The event is a `tracing` event in the journal; the server exposes no
network endpoint for metrics.

#### Scenario: Metrics are emitted on stream open
- **WHEN** Alice's device opens its `Messaging.Connect` stream
- **THEN** the server emits an event with `open_ms`, `reopens` and `active_streams`,
  and `device` as the redacted hash, and no raw device id

#### Scenario: The active-stream gauge follows real streams
- **WHEN** a second device opens a stream so two are live
- **THEN** the emitted `active_streams` on that open is 2, matching the hub's
  live streams

### Requirement: Quiet external TLS handshake noise
The server's default log filter SHALL suppress rustls server-handshake warnings
(target `rustls::server::hs`, level `WARN` and below), so the benign
"IP address presented as hostname" notices from external scanners reaching the
relay's public port do not fill the journal, while still showing `ERROR` from
that module and leaving every other target at its normal level. This changes
logging only: pinned-key TLS verification and what may connect are unchanged.

#### Scenario: The benign SNI warning is filtered
- **WHEN** the server builds its default log filter and an external client presents
  an IP as SNI, which rustls would log at `WARN` under `rustls::server::hs`
- **THEN** the filter drops that line, and a normal `info` line from the server
  is still logged

#### Scenario: Pinned TLS is unchanged
- **WHEN** a device connects with the wrong TLS key
- **THEN** the server still rejects it and the mismatch is still reported, because
  that check is in the core's own verifier, not the filtered rustls module

### Requirement: Wake pings go through the notifier
The server SHALL NOT load push credentials. When its config names a notifier socket
(`[notifier] socket`), it SHALL send every wake ping by calling `Notifier.Send` on
that socket with the device's `PushToken` and `WakePayload{queued}`. With no notifier
configured, it SHALL use the logging notifier. Its wake policy SHALL be unchanged:
which devices it wakes, when, the message and nudge intervals, mutes and channel
subscriptions. A `SEND_OUTCOME_TOKEN_INVALID` answer SHALL clear the device's push
token, as a platform's invalid-token answer did before. The server enforces this.

#### Scenario: Production wake through the notifier
- **WHEN** a message is queued for Bob's offline phone on a server configured with
  `[notifier] socket = "/run/vyajena-notify/chat.sock"`
- **THEN** the server calls `Notifier.Send` once with Bob's phone's token and
  `WakePayload{queued: 1}`, and opens no connection to Apple, Google or the egress
  proxy itself

#### Scenario: Old push flag refused
- **WHEN** the server is started with the removed `--push` argument
- **THEN** it exits with an error saying push now goes through the notifier

#### Scenario: Local run without a notifier
- **WHEN** a developer runs the server with no `[notifier]` section and a message is
  queued for an offline device
- **THEN** the server logs one wake ping with the device id and platform and sends
  nothing

