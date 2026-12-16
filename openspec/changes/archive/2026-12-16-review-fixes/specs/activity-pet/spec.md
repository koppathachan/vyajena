## ADDED Requirements

### Requirement: A stale overfeed is cleared on the feed-cadence upgrade
On upgrading a device to the feed-cadence schema, the client SHALL clear any
pre-existing overfeed start time it had recorded and SHALL NOT leave the leaky
bucket pinned above the overfeed cap, so that a device whose bucket was held at
the cap before the upgrade cannot report an overfeed death in the window while the
bucket drains back below the cap. This upholds the decision that overfeeding never
kills the pet through normal use (owner, 2026-12-08). The client enforces this.

#### Scenario: A pre-upgrade overfed pet does not die after upgrade
- **WHEN** a heavy user's leaky bucket was pinned at the overfeed cap with an
  overfeed start recorded days ago, and the device is then upgraded to the
  feed-cadence schema
- **THEN** the pet is not reported dead of overfeeding in the window after the
  upgrade — the stale overfeed start is cleared and the bucket drains back into
  the healthy band
