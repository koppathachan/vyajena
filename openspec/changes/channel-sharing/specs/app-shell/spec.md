# Delta: app-shell

## ADDED Requirements

### Requirement: Share a channel or a person
The app SHALL offer Share in the menu of every channel that is not archived, joined or not,
and on another member's profile. Share SHALL open the chat picker and send one message
holding only the mention: "#" and the channel's name, or "@" and the member's name. The
picker SHALL offer the user's open chats and every channel that is not archived, except the
channel being shared. `#lobby`
SHALL offer no Share, because everyone is in it. Dismissing the picker SHALL send nothing.
The client enforces this.

#### Scenario: Alice shares #music with Bob
- **WHEN** Alice picks Share on `#music` and then her DM with Bob
- **THEN** Bob gets "#music" as a tappable name in that DM

#### Scenario: Alice shares Carol
- **WHEN** Alice picks Share on Carol's profile and then `#films`
- **THEN** `#films` shows "@Carol", which opens Carol's profile
