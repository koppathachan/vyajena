## MODIFIED Requirements

### Requirement: Conversation screen
The app SHALL use one conversation screen for the lobby, named groups and DMs:
message bubbles incoming-left and outgoing-right, the sender's name shown in groups
only and never in a DM, tappable links, and inline players for image, audio and
video. The composer SHALL offer an attachment sheet (`Attachment grid`) and
a mic button, beside the text field. The app bar SHALL show back, the group or peer
avatar and a title, and SHALL NOT show a members or presence subtitle; the title — a
named group's name or a DM peer's name — SHALL wrap to at most three lines, MAY
auto-shrink to fit but only down to a readable minimum size, and SHALL cap an
over-long name and ellipsise it beyond the cap. A name within the cap SHALL be shown
whole: when the heading font cannot fit it on three lines even at the readable minimum,
the title SHALL switch to the narrower body font (shrinking the same way) rather than
cut it short. The conversation's overflow menu
SHALL carry only conversation-scoped actions — mute or unmute notifications, and for
the lobby the greyed notes that its name is fixed and it cannot be closed — and SHALL
NOT duplicate the shell's tabs: it SHALL NOT offer Members, Profile, Link a new
device, or the admin Invite, Invites and Remove-a-user actions, which the Contacts
and Profile tabs cover. A named group SHALL keep its own group-management menu (the
members of that group, add or remove a member, rename, close). When a conversation
has no conversation-scoped action, the app SHALL show no overflow button. The app
enforces this.

#### Scenario: Sender name in a group but not a DM
- **WHEN** the same user reads a named group and a DM
- **THEN** other members' messages show their sender name in the named group, and no
  sender name in the DM

#### Scenario: Attachment sheet
- **WHEN** the user taps the attachment control
- **THEN** a sheet offers what can be attached in this chat, and a mic button records a
  voice message

#### Scenario: Menu carries no tab duplicates
- **WHEN** Alice opens the lobby or a DM and opens the conversation's overflow menu
- **THEN** it offers mute or unmute and shows no Members, Profile, Link a new device,
  Invite, Invites or Remove-a-user entry

#### Scenario: Long title wraps, shrinks and caps, with no subtitle
- **WHEN** Alice opens a named group whose name is longer than fits on one line
- **THEN** the title wraps to at most three lines and shrinks only to the readable
  floor, an over-long name is ellipsised past the cap, and the app bar shows no
  members or presence subtitle

#### Scenario: A name within the cap is shown whole
- **WHEN** Alice opens the named group "Saturday morning hiking and breakfast crew",
  which the wide heading font cannot fit on three lines at the readable floor
- **THEN** the title switches to the narrower body font and shows the whole name on
  three lines, with no ellipsis

#### Scenario: DM peer title, no subtitle
- **WHEN** Alice opens her DM with Bob
- **THEN** the app bar shows Bob's name as the title (wrapping to three lines if
  needed) and no members or presence subtitle line beneath it

## ADDED Requirements

### Requirement: Attachment grid
The attachment sheet SHALL show what can be attached as a grid of tiles, each an icon over a
short label: Photo, Video, Stickers, Card and Game, each only where that chat and device
offer it. A tile that is offered but cannot be used SHALL be greyed, SHALL NOT react to a
tap, and the sheet SHALL say why in words. The tiles SHALL take the look of the chosen
theme. As many SHALL stand in a row as fit with their whole labels, at least two, and the
sheet SHALL scroll when it is taller than the screen allows. A screen reader SHALL read each
tile as one button with its label and whether it can be used. The app enforces this.

#### Scenario: The lobby's grid
- **WHEN** Alice taps the attachment control in the lobby on her phone
- **THEN** she sees the tiles Photo, Video, Stickers, Card and Game, with no list rows

#### Scenario: A narrow phone with large text
- **WHEN** Alice opens the sheet on a 320 pt wide phone with the largest text size
- **THEN** every label is whole and nothing overflows

#### Scenario: Games off in a DM
- **WHEN** Alice opens the sheet in her DM with Bob, who has games off
- **THEN** the Game tile is greyed, does nothing when tapped, and the sheet reads that Bob
  has games off

#### Scenario: On the Mac
- **WHEN** Alice opens the sheet in the desktop app
- **THEN** the tiles stand in one row, without Video, and can be reached with the keyboard
