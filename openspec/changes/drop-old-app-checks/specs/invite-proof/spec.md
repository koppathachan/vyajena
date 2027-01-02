## MODIFIED Requirements

### Requirement: The lobby names who may invite
The lobby's group context SHALL carry an inviter list: the sorted, unique user ids whose
invites count besides those of its admin set. Only a lobby admin's commit SHALL change it.
A new lobby SHALL start with a list that names only the owner whose device makes it, as that
device is registered, and nobody the server names. A promotion on an owner's device SHALL add
the promoted user to the list, and a demotion SHALL remove them. In a lobby without a list the
first one SHALL be committed only after the owner confirmed it on their device. The server's
list SHALL NOT be taken over silently: the app SHALL name a server admin who is not on the
list and add them only when the owner says so. The server and every client SHALL reject a
commit that sets the list while a leaf does not support it.

The list SHALL also name who left the lobby, each with a time up to which their invites are
void. The commit of an admin's device that removes a person SHALL set it to that moment. For
anybody who left otherwise, an admin's device SHALL add them as soon as it sees that, with
the time at which the invite they came in with was made, or the time they came if it does
not know the invite: a newer invite they hold already still counts. Nothing is recorded for
people who were in the lobby before invites were signed. An entry SHALL stay for at least
the lifetime of an invite. A new invite for a person SHALL be younger than their entry, and
an open one that is not SHALL be replaced.

#### Scenario: A co-admin's invite counts
- **WHEN** Carol is on the lobby's inviter list but not in its admin set, and Bob joins
  from her invite
- **THEN** Bob is added automatically

#### Scenario: The host makes itself a co-admin
- **WHEN** the host writes a user into the server's co-admin table and that user invites
  Eve
- **THEN** no phone accepts the invite, because the user is not on the lobby's list

#### Scenario: A demoted co-admin
- **WHEN** Carol invited Erin, is taken off the list, and Erin then joins
- **THEN** no phone adds Erin automatically

#### Scenario: A new lobby
- **WHEN** Alice's phone makes the lobby and she invites Bob and then Carol
- **THEN** Bob's phone lets Carol in while Alice's is off, and Alice turned nothing on

#### Scenario: A lobby from before
- **WHEN** Alice updates her app and her lobby carries no list
- **THEN** it still carries none, only lobby admins let people in, and the app offers to turn
  it on

#### Scenario: A new lobby on a server with server admins
- **WHEN** Alice's phone makes a lobby on a server that already lists Carol as a server admin
- **THEN** Carol is not on the list, the app says that Carol's invites do not count yet, and
  she is added when Alice taps "Add"

#### Scenario: One old app in the lobby
- **WHEN** Dan's phone does not support the list and the owner turns it on
- **THEN** it is refused and nothing is committed
