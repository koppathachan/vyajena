## ADDED Requirements

### Requirement: Wake pings go through the notifier
The server SHALL NOT load push credentials. When its config names a notifier socket
(`[notifier] socket`), it SHALL send every wake ping by calling `Notifier.Send` on
that socket with the device's `PushToken` and `WakePayload{queued}`. With no notifier
configured, it SHALL use the logging provider. Its wake policy SHALL be unchanged:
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
