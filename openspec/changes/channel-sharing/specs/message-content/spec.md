# Delta: message-content

## MODIFIED Requirements

### Requirement: Mentions
A `Text` SHALL carry each mention as a `Mention`: a user id, `everyone` or a 16-byte
channel id, and the UTF-8 byte range in `Text.text` it covers. The same targets SHALL be
allowed in a caption. The mentioned user need not be in the chat. Any member MAY mention
`everyone`. The sending client SHALL refuse a range that is empty, outside the
text, not on character boundaries or overlapping an earlier one; a receiving
client SHALL drop such a mention, and one whose channel id is not 16 bytes, and still
show the text. A client SHALL treat
a message as mentioning a user when a `Mention` names that user or
`everyone`, never from the text, and SHALL NOT count a user's own messages as
mentioning them. A mention of a channel SHALL NOT count as mentioning any user. The
client enforces this.

#### Scenario: Alice mentions Bob
- **WHEN** Alice sends "hi @Bob" with a `Mention` of `bob@chat` over bytes 3..7
- **THEN** Bob's core reports the message as mentioning him, and Carol's core
  does not

#### Scenario: Anyone mentions everyone
- **WHEN** Carol, who is not the admin, sends "@everyone dinner" with a
  `Mention` of `everyone`
- **THEN** every other member's core reports the message as mentioning them

#### Scenario: Bad range is dropped
- **WHEN** a `Text` "hi" arrives with a `Mention` over bytes 1..9
- **THEN** the core drops that mention and the chat shows "hi"

#### Scenario: Old client
- **WHEN** a client that predates `Text.mentions` receives "hi @Bob" with a
  mention of `bob@chat`
- **THEN** it ignores the unknown field and shows "hi @Bob" as plain text

#### Scenario: Alice names a channel
- **WHEN** Alice sends "try #music" to Bob with a `Mention` of `#music`'s id over bytes 4..10
- **THEN** Bob's core reports a mention of that channel, and does not count the message as
  mentioning Bob

#### Scenario: An app that does not know channel mentions
- **WHEN** a client that predates the channel target receives "try #music"
- **THEN** it drops the mention and shows "try #music" as plain text
