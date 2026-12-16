## MODIFIED Requirements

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
