## Decisions

**D1. Enter is handled on the composer's focus node.** `FocusNode.onKeyEvent`
sees the key before the text input does, so a handled Enter never becomes a
newline. Shift+Enter, Enter during IME composition and Enter while the mention
list is open are ignored and reach the field as before. `Composer.enterSends`
defaults to `isDesktop`, so phones keep the return key as a newline.

**D2. The desktop shell exposes its detail pane through an inherited widget**
(`DesktopPane`), not a callback through every screen. `ContactsTab` and
`messageUser` look it up; with none (the phone, or a route pushed above the
shell) they push as before. One lookup covers every "Message" button inside
the shell.

**D3. The member profile is capped at 560 points wide** in the detail pane, top
centred, so it keeps the phone's proportions.

**D4. macOS notifications reuse the phone's channel.** The Dart side already
decides when to post (`notify-after-background`: the window left the front) and
what to say. Only the native `vyajena/push` handler was missing, so the Mac's
handler lives in `MainFlutterWindow.swift` (no new Xcode file). It returns no
token: the Mac has no push and is woken only by its open connection.

**D5. A clicked notification on the Mac goes through `desktopOpenChat`**, a
callback the shell sets while it is on screen. The tap is handled above the
shell (in `VyajenaApp`), where the inherited `DesktopPane` cannot be seen.

**D6. Profiles travel in the lobby backfill, not as re-sent messages.** A normal
`Profile` message is applied only to its sender, so one device cannot vouch for
another user's profile that way. A history bundle is already sealed to the
joiner's request and signed by a device of its own user, so it may carry what
that device holds. The joiner stores a backfilled profile only for a user it has
none for: a stored one came from that user and may be newer. Profiles go in the
first chunk only (tens of users, a few hundred bytes each). Rejected: a separate
profile request (a new frame and server routing for the same trust).
