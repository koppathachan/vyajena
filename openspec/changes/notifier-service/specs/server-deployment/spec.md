## ADDED Requirements

### Requirement: Notifier service sandbox
The notifier SHALL run as `vyajena-notify.service` under its own system user
`vyajena-notify`, with no login shell, with the same sandbox as the server
(server-deployment: Sandboxed service), write access only to its own state directory
and runtime directory, and no address but loopback. Its only route to Apple and
Google SHALL be the egress proxy. Its credentials SHALL live in
`/var/lib/vyajena-notify/push/` (0700, files 0600). Its sockets SHALL be
`/run/vyajena-notify/chat.sock` (group `vyajena-notify-chat`) and
`/run/vyajena-notify/game.sock` (group `vyajena-notify-game`), each mode 0660. Only
the chat server's user SHALL be in the first group, and only `refereed`'s user in
the second. systemd SHALL restart the notifier if it crashes. The deployment
enforces this.

#### Scenario: Notifier crash
- **WHEN** the notifier process is killed
- **THEN** systemd starts it again within seconds, and the chat server keeps
  accepting and delivering messages meanwhile

#### Scenario: No direct internet
- **WHEN** the notifier tries to connect to an APNs address without the egress
  proxy
- **THEN** the connection is refused by the sandbox

### Requirement: Deploy moves the push credentials to the notifier
`deploy/server/deploy.sh` SHALL install and start the notifier, copy the push
credentials from the owner's Mac into the notifier's credentials folder, and wait
for both sockets before it restarts the chat server without `--push`. After the chat
server passes its health check, it SHALL delete the chat server's old credentials
folder. `deploy.sh --rollback` SHALL return to a server that predates the notifier: it
installs the credentials into that server's folder, as a deploy does, and stops
the notifier. Credentials SHALL never enter the repository. The deploy script enforces
this.

#### Scenario: First deploy with the notifier
- **WHEN** the owner runs `deploy.sh` for the first release with the notifier
- **THEN** the notifier is running with the keys, the chat server runs without
  `--push` and wakes devices through `chat.sock`, and `/var/lib/vyajena/push/` no
  longer exists

#### Scenario: Rollback
- **WHEN** the owner runs `deploy.sh --rollback` to the previous release
- **THEN** the previous server runs with `--push` with its credentials installed
  again, and wakes work as before

### Requirement: The notifier keeps no state of its own
The notifier's state directory SHALL hold only the credentials that `deploy.sh`
installs. It SHALL store no push token, and SHALL keep its rate counters and log
fingerprint key in memory only. A redeploy SHALL bring it back completely from
what `deploy.sh` installs. The notifier and the deploy script enforce this.

#### Scenario: Redeploy onto a fresh host
- **WHEN** the owner deploys to a host whose `/var/lib/vyajena-notify/` is empty
- **THEN** the notifier starts with the installed credentials and sends wakes, and
  nothing it had before is missing
