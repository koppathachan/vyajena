## ADDED Requirements

### Requirement: Image cards
A polaroid card (polaroid-cards) SHALL be an `Image` with a `card`, which has an optional
`link` and an optional `note`. Both SHALL travel only inside the encrypted `Content`. A
receiving client SHALL show the message as a plain picture with its caption when `card` is
absent, and SHALL ignore a `link` or `note` that breaks the sender's limits while still
showing the rest. The client enforces this.

#### Scenario: An older app
- **WHEN** a client that predates `Image.card` receives a card
- **THEN** it shows the picture and caption as a normal picture message

#### Scenario: A bad link arrives
- **WHEN** an `Image` arrives whose `card.link` is `http://example.com`
- **THEN** the core drops the link, and the card shows with no link button
