## Context

```mermaid
flowchart LR
  N["Shown name: Vyajena → Vya"] --> P["home screen, share sheet,<br/>menus, texts"]
  I["Names inside: vyajena"] --> K["app id, keys, database,<br/>invites, channels: unchanged"]
```

## Decisions

### D1. What says "Vya"

| Where | How |
|---|---|
| iPhone | `CFBundleDisplayName` and `CFBundleName` of the app; `CFBundleDisplayName` of the share and notification extensions; the three permission texts; the share sheet's messages |
| Android | `android:label`, which the launcher and the share sheet both use; the gallery folder (D5) |
| Mac | menus, the menu bar item, the title of the opened `.dmg`, and the name in Finder and the Dock (D2) |
| In the app | title, app bar, update screen and banner, onboarding, share notice, launch at login, moderation policy |

### D2. The Mac app's file stays `vyajena.app`

Finder and the Dock show the name in `InfoPlist.strings` ("Vya"), as macOS does for apps
whose file name differs from their shown name.

- *Rejected: rename the file to `Vya.app`.* Dragging the new app to Applications would then
  not replace the old one. Two apps with one id would share one data folder, and "Launch at
  login" could go on starting the old one.
- The data folder and the keychain entries are named after the app id and fixed service
  names, not after the shown name. Neither moves.

### D3. Names that stay, though a person can come across them

| What | Why |
|---|---|
| `vyajena-invite:`, `vyajena-link:`, `vyajena-approval:` in front of a copied text | an app without the change must still read it, and old invites must still open |
| Download names `vyajena-<version>-…` on the release page | links and the release scripts use them |
| `purplechaamba.com/vyajena/…` | the website is a separate step |

### D4. The specs keep their requirement titles

"Vyajena is a share target" keeps its title: three unarchived changes modify it by that
name, and tests point to it. "Vyajena" in a spec means the project.

### D5. The Android gallery folder becomes "Vya"

New pictures and videos go to `Pictures/Vya` and `Movies/Vya` (owner, 2027-01-01).

- What was saved before stays in the `Vyajena` folders. The app does not move it: those files
  belong to the person, and moving them can need a permission the app does not ask for.
- *Rejected: keep `Vyajena`.* It avoids two folders but keeps showing the old name.

## Risks / Trade-offs

- [A rename breaks the update of an installed app] → the ids stay; a test pins them, and an
  update over 1.21.0 is tried before release.
- [Somebody searches for "Vyajena" in the store] → the owner decides whether the store text
  mentions the old name.

## Migration Plan

None. An update replaces the label. Going back shows the old one again.

## Open Questions

1. The store name, subtitle and description in `app/store/listing.md` are a proposal.
