//! manual-presence: the shared presence constants (change
//! `manual-presence`).

use protocol::presence::{
    DEFAULT_PRESENCE, PRESENCE_STATUS_OFFLINE, PRESENCE_STATUS_ONLINE, PRESENCE_STATUS_UNSPECIFIED,
    Presence,
};

// spec: presence/manual-status-never-inferred
#[test]
fn exactly_two_values_with_fixed_wire_numbers() {
    assert_eq!(Presence::Online.wire_value(), PRESENCE_STATUS_ONLINE);
    assert_eq!(Presence::Offline.wire_value(), PRESENCE_STATUS_OFFLINE);
    assert_eq!(
        Presence::from_wire(PRESENCE_STATUS_ONLINE),
        Some(Presence::Online)
    );
    assert_eq!(
        Presence::from_wire(PRESENCE_STATUS_OFFLINE),
        Some(Presence::Offline)
    );
    // UNSPECIFIED and unknown values are not a flag: the server ignores them.
    assert_eq!(Presence::from_wire(PRESENCE_STATUS_UNSPECIFIED), None);
    assert_eq!(Presence::from_wire(7), None);
}

// spec: presence/default-status-before-first-set
#[test]
fn the_first_launch_default_is_offline() {
    assert_eq!(DEFAULT_PRESENCE, Presence::Offline);
    assert!(!DEFAULT_PRESENCE.is_online());
}
