# Store listing (design D15)

The text the owner pastes into Play Console and App Store Connect. English
(en-US). Distribution is private for now (internal testing, R1), so the
listing is seen only by invited testers; it is written to stand for a public
listing later.

## Both stores

- **Name (≤ 30 characters):** Vya: Private Encrypted Chat
- **Name under the icon:** Vya
- **Package / bundle id:** `com.purplechaamba.vyajena` (never changes)
- **Privacy policy URL:** https://www.purplechaamba.com/vyajena/privacy/
- **Support / website URL:** https://www.purplechaamba.com/vyajena/
- **Category:** Communication (Play) · Social Networking (App Store)
- **Price:** free, no in-app purchases, no ads

## Short description (Play, ≤ 80 characters)

Invite-only group chat, end-to-end encrypted: text, pictures, voice and games.

## Subtitle (App Store, ≤ 30 characters)

Invite-only group messenger

## Keywords (App Store, ≤ 100 characters)

secure,family,friends,MLS,stickers,voice,video,games,no ads,self-hosted

## Full description

Vya is a quiet, private chat for people who know each other: a family, a few
friends, a small team. Its admin runs the server and invites each person by
name. Nobody else gets in.

- End-to-end encrypted with MLS (RFC 9420): only the people in a chat can read
  it. The server only passes it on.
- Text, pictures, videos, voice messages and stickers.
- One lobby for everybody, plus groups, channels and direct messages.
- Small turn-based games to play in a chat.
- Four looks to choose from:
  A Lavender dream: lavender, with every line drawn by hand.
  Arcade Max: pixel titles, a fire, a glowing chain, messages sent by power
  ball, and pets that walk.
  If you have ADHD: green, no lines, and nothing moves by itself.
  Bouncy Balls: round shapes and drifting balls.
- Your keys are made on your phone and stay there.
- No ads, no analytics, no tracking, no contacts upload.
- Link another phone or a Mac to your account.
- Light and dark mode, following your phone. Arcade Max is always dark.

You need an invite from your group's admin to use Vya.

## What's new

App Store:

Vyajena is now called Vya. It is the same app: your account and your chats stay as they are.

- Fixed: on iPhone, a message could go missing without any notice.
- New look: A Lavender dream. Handwritten titles and every line drawn by hand. It replaces the Arcade theme.
- New look: Arcade Max. Pixel titles, a fire, a glowing chain, and your message flies out as a power ball. Pets walk about.
- Pick your look in Profile, under Appearance. There you can also stop the moving fire and chain.

Please update all your devices, also a second phone.

Google Play (≤ 500 characters):

Vyajena is now called Vya. It is the same app: your account and your chats stay as they are.

• Fixed: a message the phone could not save could go missing
• New look: A Lavender dream. Handwritten titles and every line drawn by hand. It replaces the Arcade theme
• New look: Arcade Max. Pixel titles, a fire, a glowing chain, and pets that walk
• Pick your look in Profile, under Appearance

Please update all your devices.


## Age rating answers (IARC, saved in Play 2026-11-15)

Category: Social or communication → **Communication** (people already known to
the user, small group). Precise location shared: no. Digital purchases: no.
Users can block: no. Users can report: no. Chat moderation: no (end-to-end
encrypted; only the admin removes people). Interactions limited to invited
people: yes. Ratings contact: privacy@purplechaamba.com.

Result: ESRB Everyone · PEGI Parental guidance · USK All ages · ClassInd All
ages · IARC (rest of world) 12+, all with "Users interact". Re-answer if block,
report or moderation is added.

## Reviewer access (App Review / Play "App access")

Reviewers use a separate review server, never the real group. The owner pastes
its invite into the store forms; it never goes into the repo.

## Screenshots

`app/store/screenshots/` (from `integration_test/screenshots_test.dart` on the
fake core, never a real group): iPhone 6.9" (1320×2868) and an Android phone.
