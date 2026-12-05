## ADDED Requirements

### Requirement: Linking shows a QR code
The app SHALL render the link request and the link approval each as a QR code
encoding the same bytes as the existing text form, shown alongside that text (the
new device shows the request; the identity device shows the approval). The QR SHALL
encode exactly the bytes the paired device would otherwise receive by paste; no
linking payload or protocol changes.

#### Scenario: New device shows its request as a QR
- **WHEN** Alice opens "link a new device" on a new phone
- **THEN** it shows a QR encoding the same `vyajena-link:` request it shows as text

#### Scenario: Identity device shows its approval as a QR
- **WHEN** Alice's existing phone approves the request
- **THEN** it shows a QR encoding the same `vyajena-approval:` value it shows as text

### Requirement: Linking scans a QR code, with paste as fallback
The app SHALL let the receiving device obtain each linking value by scanning the
other device's QR with the camera, feeding the scanned bytes to the same
`approve_link` / `complete_link` path as a paste. Text paste SHALL remain available
as a fallback, and the camera permission SHALL be requested only on the scan
screens.

#### Scenario: Approve by scanning the request
- **WHEN** Alice's existing phone scans the new phone's request QR
- **THEN** linking proceeds exactly as if she had pasted the request text

#### Scenario: Complete by scanning the approval
- **WHEN** the new phone scans the existing phone's approval QR
- **THEN** linking completes exactly as if she had pasted the approval text

#### Scenario: Camera declined falls back to paste
- **WHEN** the user declines the camera permission on a scan screen
- **THEN** the screen still offers the text-paste field and linking can complete
  that way
