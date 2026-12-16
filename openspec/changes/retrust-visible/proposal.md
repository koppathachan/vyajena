## Why
A re-keyed member's safety-number prompt is a one-time event shown only in an open chat. With no chat open it is lost, and the chat only says "Waiting for <name>'s devices". The invite screen also still says to remove a user first, though an invite for an existing username now re-keys them.

## What Changes
- Drive a lasting re-trust banner from the core's pending list (`identityRetrustPending`), in the affected DM, group and lobby chats and on the member's profile, until re-trusted.
- The DM waiting hint points at Re-trust while one is pending.
- Fix the invite screen's recovery text.
- No server, proto or wire change; keys are never auto-accepted.

## Impact
App only: `app/lib/chat/`, `app/lib/members/member_profile_screen.dart`, `app/lib/admin/invite_screen.dart`.
