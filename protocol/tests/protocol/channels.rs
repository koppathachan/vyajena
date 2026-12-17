//! channels: the channels extension, kind, commit rule, limits and name rule
//! (change `channels`).

use protocol::channels::{
    CHANNEL_ID_LEN, MAX_CHANNEL_NAME_CHARS, MAX_CHANNELS, valid_channel_id, valid_channel_name,
};
use protocol::group_membership::{
    ADMIN_EXTENSION_TYPE, CHANNELS_EXTENSION_TYPE, Committer, GAME_EXTENSION_TYPE, GroupKind,
    NAMED_EXTENSION_TYPE, Proposal, ProposalKind, ProposalSender, Violation,
    channels_extension_data, check_channels_commit_authority, parse_channels_extension,
};
use protocol::wire_transport::{PROTOCOL_VERSION, server_knows_channels};

// spec: channels/the-channels-group
#[test]
fn the_channels_marker_is_its_own_extension() {
    assert_eq!(CHANNELS_EXTENSION_TYPE, 0xF0A5);
    for other in [
        ADMIN_EXTENSION_TYPE,
        NAMED_EXTENSION_TYPE,
        GAME_EXTENSION_TYPE,
    ] {
        assert_ne!(CHANNELS_EXTENSION_TYPE, other);
    }
    assert!(parse_channels_extension(&channels_extension_data()));
    assert!(!parse_channels_extension(b"named"));
    assert_eq!(
        GroupKind::from_extensions_with_channels(false, true, false, false),
        GroupKind::Channels
    );
    assert_eq!(
        GroupKind::from_extensions_with_channels(true, true, false, false),
        GroupKind::Dm
    );
    assert_eq!(GroupKind::parse("channels"), Some(GroupKind::Channels));
    assert_eq!(GroupKind::Channels.as_str(), "channels");
    assert!(!GroupKind::Channels.is_named_like());
    assert_eq!(
        GroupKind::from_extensions(false, false, true),
        GroupKind::Named
    );
}

// spec: channels/channels-reach-only-version-5-apps
#[test]
fn channels_need_protocol_version_5() {
    assert_eq!(PROTOCOL_VERSION, 5);
    assert!(server_knows_channels(&[1, 2, 3, 4, 5]));
    assert!(!server_knows_channels(&[1, 2, 3, 4]));
}

// spec: channels/commit-authority-in-the-channels-group
#[test]
fn the_channels_group_uses_the_admin_rule() {
    let bob = Committer {
        user: "bob@s",
        is_admin: false,
        leaf_index: 1,
    };
    let add_carol = [Proposal {
        sender: ProposalSender::Member { leaf_index: 1 },
        kind: ProposalKind::Add {
            target_user: "carol@s",
        },
    }];
    let err = check_channels_commit_authority(&bob, &add_carol).unwrap_err();
    assert_eq!(err.violation, Violation::AddForAnotherUser);
    let admin = Committer {
        user: "admin@s",
        is_admin: true,
        leaf_index: 0,
    };
    assert!(check_channels_commit_authority(&admin, &add_carol).is_ok());
    let own_device = [Proposal {
        sender: ProposalSender::Member { leaf_index: 1 },
        kind: ProposalKind::Add {
            target_user: "bob@s",
        },
    }];
    assert!(check_channels_commit_authority(&bob, &own_device).is_ok());
}

// spec: channels/admin-creates-a-channel
#[test]
fn channel_names_follow_the_rule() {
    assert!(valid_channel_name("music"));
    assert!(valid_channel_name("lo-fi-2"));
    assert!(valid_channel_name(&"a".repeat(MAX_CHANNEL_NAME_CHARS)));
    assert!(!valid_channel_name(&"a".repeat(MAX_CHANNEL_NAME_CHARS + 1)));
    assert!(!valid_channel_name(""));
    assert!(!valid_channel_name("Music!"));
    assert!(!valid_channel_name("Music"));
    assert!(!valid_channel_name("two words"));
    assert!(!valid_channel_name("lobby"));
}

// spec: channels/the-channel-directory
#[test]
fn channel_limits() {
    assert_eq!(MAX_CHANNELS, 200);
    assert_eq!(CHANNEL_ID_LEN, 16);
    assert!(valid_channel_id(&[7; 16]));
    assert!(!valid_channel_id(&[7; 15]));
}
