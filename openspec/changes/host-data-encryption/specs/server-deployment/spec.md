## MODIFIED Requirements

### Requirement: Blob store deployment
The deploy scripts SHALL configure the server's filesystem blob backend with a
stable path, the same on every start; SHALL ensure that path exists owned by
`vyajena` mode 0700; and SHALL NOT stop the server booting or the server
serving text when the store is absent. With host encryption off, the owner's
auto-mount provides the path and deploy SHALL NOT own the mount itself. With
host encryption on (host-encryption: Encrypted storage), the unlock step SHALL
open and mount the drive's encrypted volume at that path, and the owner's
auto-mount SHALL NOT mount it. The hardening check SHALL report the path, its
ownership and its mode, and SHALL warn, without failing, when the store is
absent. All of this SHALL go through `deploy/server/` scripts only, never by
hand. The server enforces this.

#### Scenario: Store present
- **WHEN** the owner runs the deploy with the drive mounted at the stable path
- **THEN** the path exists owned by `vyajena` mode 0700, the config names it, and
  the server stores blobs there

#### Scenario: Store absent at boot
- **WHEN** the server boots with the drive not mounted at the stable path
- **THEN** it still boots and serves text, and the hardening check warns that the
  blob store is absent without failing

#### Scenario: Drive unplugged at unlock
- **WHEN** encryption is on and the owner unlocks the host with the USB drive
  unplugged
- **THEN** the state volume opens, the server starts and serves text, and the
  hardening check warns that the blob store is absent without failing
