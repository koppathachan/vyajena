# Vyajena privacy policy

<!--
  Source of the page published at https://www.purplechaamba.com/vyajena/privacy/
  (repo chaamba/purple-www, vyajena/privacy/index.html; GitHub Pages).
  It says what app/store/privacy.md says; change all three together.
-->

*Last updated: 2026-12-29*

Vyajena is an end-to-end encrypted chat, with small turn-based games, for one
private group. It is made and run by Akhil Sasidharan (purplechaamba.com), who
also runs the group's server, its game server and the service that sends push
notifications.
There are no ads, no analytics and no tracking.

## What leaves your phone

- **Your messages, the group's name, display names and "about" texts** leave
  your phone only end-to-end encrypted. The server stores the encrypted copy
  until every member's device has received it, for at most 30 days, and cannot
  read it. Only the group's members can.
- **Your username**, chosen by the group's admin when you were invited, is
  stored on the group's server while you are in the group.
- **Who invited you** is stored with your username, as a signed note that lets the
  other members' phones check that your invite was real.
- **Public keys and device certificates** for you and each of your devices are
  stored on the server while you or that device are in the group, so other
  members can check who they are talking to. Your private keys never leave your
  phone; they stay in the phone's key store (Android Keystore, iOS Keychain).
- **When each of your devices last connected** is stored on the server while that
  device is in the group. The server's admins can see it, and how many devices
  you have, once a device has been away for a long time. The names of your
  devices are end-to-end encrypted and only your own devices see them.
- **Your IP address** reaches the server because your phone connects to it.
  The server does not store it.
- **A push token** for each of your devices (from Google on Android, from
  Apple on iPhone) is stored on the server while that device is in the group,
  so it can wake the app when a message arrives. The server then asks Google
  or Apple, through a separate notifier service that alone holds the keys for
  Google's and Apple's push services and stores no token, to show a
  notification whose only text is "New message": they learn that your phone
  was woken, never who wrote, in which group, or what. If you turn
  notifications off, the app removes the token.
- **Your mute choices** (which conversations you muted, and "mute all") are
  stored on the server, as conversation ids and one flag, so a muted
  conversation does not wake your phone. They stay until you unmute.
- **Games.** While your Games switch is on (Profile), each chat's games are
  played in a hidden game group that includes the referee: a service on the
  game server, run by the same person, that never plays. Moves are end-to-end
  encrypted between the players and the referee, so the chat server cannot read
  them, but the referee can: it reads them to keep score. It keeps the game
  group's history as any member's device would, and keeps each finished game's
  result (username, score, win, loss or tie) and running win/loss/tie tallies
  per username, with no set time limit.
- **Game notifications.** For each game group, your device sends the referee
  its push token, a key it made for game notifications, your "Every move" or
  "My turn" choice, and whether you muted that chat. This is sealed so only the
  referee can open it: not the chat server and not the other players. When it
  is your turn, a game ends, or (if you chose "Every move") someone moves, the
  referee encrypts a short notice with your device's key and sends it, through
  the notifier, to Google or Apple. They see only that a notification of a
  fixed size was sent, an opaque key id and, on iPhone, the text "Game update"; never who
  moved, the board or the score. Your phone opens it itself and shows "Your
  turn", "New move" or "Game over" without connecting to anything. The referee
  deletes a device's registration when the device leaves the game group (Games
  turned off, the device removed or the account deleted), logs out, or Google
  or Apple report its token invalid. It keeps your "Every move" / "My turn"
  choice, one value per username. Nobody keeps the notices themselves.

- **A link you share as a card.** When you send a message with a web link, or
  share a link into Vyajena, the app offers to send it as a card, and you can
  also make a card yourself. To fill in the card, your phone opens that link
  once to get its title and picture, so that website (and the one that hosts
  its picture) sees your IP address, as it would in a browser. Your phone
  sends it no name, account or cookie. The people who see the card do not
  contact the website, unless they tap the card's button to open the link; the
  link and picture reach them end-to-end encrypted, like any message. This
  happens when the card opens, also if you then send the link as plain text. A
  link in a reply, next to a mention or in a forwarded message is sent as
  text, and no website is contacted for it.

Apart from a card's link, everything travels over TLS 1.3 to the group's own
server. Nothing is sold,
shared with anyone else, or used for advertising or tracking. The app contains
no third-party analytics, advertising or crash-reporting code. On Android it
includes Google's Firebase Cloud Messaging, only to receive those wake-ups and
game notifications.

## On your phone

Messages are kept in the app's private storage on your phone, excluded from
cloud backups. Deleting the app deletes them and your keys.

## Removing your account

You can delete your account yourself, in the app: **Profile › Delete account**.
You confirm by typing your username, and the deletion is immediate and cannot
be undone. It works like this:

- **On the server**, your devices are removed, along with their keys and
  certificates, your push tokens, any messages still waiting for you and any
  pictures you uploaded. You are removed from every group you were in, and your
  username is freed so it can be invited again. Apart from your mute choices
  (below), the server keeps only a minimal "removed" marker for the username
  (it keeps your devices revoked).
- **On your phone**, the app wipes your local account, chats, history and keys
  and returns to the welcome screen.
- **At the referee**, your devices' game notification registrations are
  deleted once your devices leave the game groups.
- **What stays**: messages other members already received stay on their own
  phones. The server holds no history and cannot reach those copies. Deleting
  your account does not yet remove your mute choices on the server, or the
  referee's game results, tallies and "Every move" / "My turn" choice for your
  username; write to privacy@purplechaamba.com to have those removed.
- **The admin account** is the one exception: it cannot be deleted from the app
  and is reset only by the operator on the server.

If you cannot use the app, ask the group's admin to remove you, or write to
privacy@purplechaamba.com. Deleting the app alone removes the data on your phone,
not your account on the server.

## Children

Vyajena is for members of one private group, invited by its admin. It is not
directed at children.

## Changes

If what the app sends changes, this page changes first, with a new date.

## Contact

privacy@purplechaamba.com
