## ADDED Requirements

### Requirement: Published build is operator-neutral in the UI
The app's onboarding copy SHALL name no single implied server or group: it SHALL
refer to "the server you were invited to" rather than assume one owner-run group.
There SHALL be no pre-invite "choose a server" step (design D2, option A2): the
invite the user pastes is the only thing that names the server, so onboarding goes
straight to the invite. The app's store identity (bundle id, display name) is the
publisher's and is out of scope for this requirement; only server identity is
runtime-chosen, and it comes from the invite.

#### Scenario: Onboarding text carries no server host
- **WHEN** the onboarding screen is rendered on a fresh install
- **THEN** no server host, `server_id`, or group name is baked into its strings,
  and the only server shown is the one the pasted invite names

#### Scenario: No choose-server step precedes the invite
- **WHEN** Bob opens the app for the first time
- **THEN** the app shows the invite step directly, with no screen asking him to
  type a server address before the invite

## MODIFIED Requirements

### Requirement: This device was removed — set up again
The app SHALL, on the core's `Removed` event, replace the chat with a notice
that this device was removed from the group and a single **Set up again**
action; the action SHALL call the core's `logout()` and return the app to
onboarding ("Join with your invite" / "I already have an account: link this
device").
The app SHALL NOT wipe local state until the user taps Set up again, so the
cached history stays readable until then. The client presents this; the removal
itself is enforced by the server (`device-identity: Device revocation`).

#### Scenario: Revoked phone shows set-up-again
- **WHEN** the admin revokes Bob's phone from another device and Bob's phone core emits `Removed`
- **THEN** Bob's phone replaces the chat with a "this device was removed — set up again" notice over the still-readable history

#### Scenario: Set up again returns to onboarding
- **WHEN** Bob taps **Set up again** on the removed notice
- **THEN** the app calls `logout()`, wipes the phone's local state, and shows the onboarding screen where "I already have an account: link this device" works
