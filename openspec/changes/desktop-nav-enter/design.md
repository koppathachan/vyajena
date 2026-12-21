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
