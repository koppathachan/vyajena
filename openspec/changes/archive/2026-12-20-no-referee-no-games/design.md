## Context

`[game] referee` is an `Option<String>` in the server config, and
`Devices.GetSelf.referee` comes only from it. The client stores it
(`offered_referee`). With none, `referee-always-on` plays games unrefereed in
the hidden game group.

## Goals / Non-Goals

**Goals:** no game surface in the app on a server that offers no referee.

**Non-Goals:** refusing game calls in the core. Nearly every end-to-end game
test runs on a server with no referee; a core refusal needs a test referee in
the harness first. A later change can add it.

## Decisions

### D1: The app hides games; the core reports

`Client::games_offered()` is `offered_referee().is_some()`. The chat screen
folds it into the flag that already hides games for an opted-out user
(no-games), so the same surfaces go: the attach item, the pinned bar and game
cards. The profile hides its Games switch, since it would turn nothing on.
Until the first `GetSelf` answer the core knows no referee, so games stay
hidden until then, which errs on the side of the owner's rule.

## Risks / Trade-offs

- A modified client could still send game events on such a server; updated
  apps hide them. Accepted: the core refusal is the later step.
- Turning the referee off on a live server hides games mid-game; unfinished
  games stay unfinished. The operator's choice.
