## ADDED Requirements

### Requirement: Deploy leaves no staged secrets
Deploy and provisioning SHALL stage their files on the server in a folder only the
login user can read, and SHALL remove that folder when they end, whether they
succeed or fail.

#### Scenario: A deploy fails half-way
- **WHEN** a deploy stops with an error after it staged the push keys and the tunnel
  token on the server
- **THEN** its exit removes the staging folder from the server

### Requirement: Private configs stay private
Deploy SHALL install a service config that can hold a secret readable only by root
and that service's group. The referee's config, which holds the owner-pasted invite
on first run, SHALL be installed `0640` owned by `root:refereed`.

#### Scenario: The referee's config
- **WHEN** deploy installs `/etc/refereed/refereed.toml`
- **THEN** it is mode `0640`, owned by root, group `refereed`
