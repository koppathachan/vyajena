## ADDED Requirements

### Requirement: Device names stay between a user's own devices
A device SHALL share device names only with the user's own other devices, in
`ReadStatePayload.device_names`, sealed and signed as read state is. No name SHALL appear
in a `Profile`, in any group message, or in anything the server or an admin can read.
Each entry SHALL hold the device id, the name (at most `MAX_DEVICE_NAME_BYTES`, 64) and
when it was set. A device SHALL send every name it knows, its own included, whenever it
exchanges read state and after a rename; the receiver SHALL keep the newest per device,
SHALL ignore entries for devices that are not the user's own, and SHALL drop the name of
a revoked device. The first name SHALL be guessed from the model family ("iPhone",
"iPad", "MacBook Air", "Pixel") and SHALL NOT be taken from the name set in the system
settings. The client enforces this.

#### Scenario: Guessed name
- **WHEN** Alice links a MacBook Air whose system name is "Alice Example's Mac" while her
  phone is online
- **THEN** her phone shows it as "MacBook Air"

#### Scenario: Nobody else sees it
- **WHEN** Alice names her tablet "Kitchen" and Bob and the admin look at Alice's member
  page
- **THEN** neither sees the name, and the server saw only ciphertext

#### Scenario: Name of a device that is off
- **WHEN** Alice links a new phone while her tablet is off and her laptop is online
- **THEN** the laptop passes on the tablet's name, and the new phone shows it

#### Scenario: Older name arrives later
- **WHEN** Alice's phone knows her tablet as "Kitchen" and receives an entry for it with
  an older time
- **THEN** it keeps "Kitchen"
