## MODIFIED Requirements

### Requirement: Effective configuration is logged at startup
The server SHALL log, once at startup, the effective value of every configurable limit
together with the non-secret base settings (server id, admin username, listen and public
address, whether a blob store is configured and its backend), so an operator can see what
is in force without reading the source. The configurable limits SHALL include
`commit_log_ttl` — how long a commit-log entry (`COMMIT` / `PROPOSAL` / `WELCOME`) is kept
for a device that has not acknowledged it (message-delivery: Commit log) — defaulting to
60 days and SHALL be `>= queue_entry_ttl`; the server SHALL refuse to start, naming the
field, if it is shorter. It SHALL log a warning if `commit_log_ttl` is shorter than
`inactivity_timeout` plus `queue_entry_ttl`, because a returning device could then not
read messages the server still holds. The limits SHALL also include `pause_enabled` (on by
default), which stops new pauses when off and leaves self-rejoin working, and
`pause_return_limit` (180 days by default). It SHALL NOT log any secret — no keys, no
key-file contents, and never message content. The server enforces this.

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

#### Scenario: Commits kept too briefly
- **WHEN** the server starts with `inactivity_timeout` and `queue_entry_ttl` at 30 days and
  `commit_log_ttl` at 45 days
- **THEN** it starts and logs a warning naming `commit_log_ttl`

#### Scenario: Pauses switched off
- **WHEN** the server runs with `pause_enabled = false` and Bob's paused phone connects
- **THEN** the phone rejoins as usual, and no other device is paused
