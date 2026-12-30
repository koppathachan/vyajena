//! External tests for `protocol::invite_proof` (public API only).
//!
//! Cast: the owner Akira (admin, device 1), Alice (device 2) and Carol (device
//! 3) are in the lobby; Bob (device 9) has an invite. Eve is a stranger.

use std::convert::Infallible;

use ed25519_dalek::{Signer, SigningKey};
use protocol::device_identity::{DeviceCredential, INVITE_TTL, device_id, sign_device_certificate};
use protocol::group_membership::{
    CommitAuthorityError, Committer, Proposal, ProposalKind, ProposalSender, Violation,
};
use protocol::invite_proof::{
    AddRefusal, AdderView, InviteAuthorization, InviteClaim, InviteProof, InviteSecret,
    InvitedDevice, InviterList, LobbyState, MAX_PROOF_BYTES, PickedGroups, ProofError,
    SAFETY_GROUPS, SafetyNumber, SignedAuthorization, SignedClaim, check_before_adding,
    check_lobby_commit_authority, check_proof, paper_fingerprint, paper_fingerprint_matches,
};

use crate::support::{certificate, identity_key, identity_public, signed};

const LOBBY: &[u8] = b"lobby-group-0001";
const CREATED: u64 = 1_800_000_000_000;
const WEEK: u64 = INVITE_TTL.as_millis() as u64;

fn mls_key(n: u8) -> SigningKey {
    SigningKey::from_bytes(&[n; 32])
}

fn device_of(username: &str, n: u8, identity: &SigningKey) -> DeviceCredential {
    let auth = [n ^ 0xff; 32];
    let mls = mls_key(n).verifying_key().to_bytes();
    let certificate = certificate(username, &device_id(&auth), &auth, &mls);
    let signature = sign_device_certificate(identity, &certificate);
    DeviceCredential::parse(&signed(&certificate, &signature)).expect("a valid credential")
}

fn device(username: &str, n: u8) -> DeviceCredential {
    device_of(username, n, &identity_key(&format!("{username}@chat")))
}

struct Lobby {
    admins: Vec<String>,
    inviters: Option<InviterList>,
    members: Vec<DeviceCredential>,
    paused: Vec<DeviceCredential>,
}

impl Lobby {
    fn new() -> Self {
        Self {
            admins: vec!["akira@chat".into()],
            inviters: Some(InviterList::default()),
            members: vec![device("akira", 1), device("alice", 2), device("carol", 3)],
            paused: Vec::new(),
        }
    }

    fn state(&self) -> LobbyState<'_> {
        LobbyState {
            server_id: "chat",
            group_id: LOBBY,
            admins: &self.admins,
            inviters: self.inviters.as_ref(),
            members: &self.members,
            paused: &self.paused,
        }
    }

    fn check(
        &self,
        proof: &InviteProof,
        newcomer: &DeviceCredential,
    ) -> Result<InvitedDevice, ProofError> {
        check_proof(&self.state(), proof, newcomer)
    }
}

fn secret() -> InviteSecret {
    InviteSecret::from_bytes(std::array::from_fn(|i| i as u8))
}

fn invite(inviter: &str, n: u8) -> InviteAuthorization {
    InviteAuthorization {
        server_id: "chat".into(),
        lobby_group_id: LOBBY.to_vec(),
        inviter: format!("{inviter}@chat"),
        inviter_device_id: device(inviter, n).device_id,
        invited: "bob@chat".into(),
        invite_public_key: secret().invite_public_key(),
        created_at: CREATED,
        expires_at: CREATED + WEEK,
    }
}

fn authorize(fields: InviteAuthorization, n: u8) -> SignedAuthorization {
    SignedAuthorization::sign(fields, |input| {
        Ok::<_, Infallible>(mls_key(n).sign(input).to_bytes())
    })
    .expect("signing does not fail")
}

fn claim_for(authorization: &SignedAuthorization) -> InviteClaim {
    InviteClaim {
        authorization_digest: authorization.digest(),
        user: "bob@chat".into(),
        identity_public_key: identity_public("bob@chat"),
        device_id: device("bob", 9).device_id,
    }
}

fn proof_with(
    authorization: SignedAuthorization,
    change: impl FnOnce(&mut InviteClaim),
) -> InviteProof {
    let mut fields = claim_for(&authorization);
    change(&mut fields);
    InviteProof {
        claim: SignedClaim::sign(fields, &secret()),
        authorization,
    }
}

fn proof() -> InviteProof {
    proof_with(authorize(invite("akira", 1), 1), |_| {})
}

// spec: invite-proof/invites-are-authorized-by-an-admin-s-device
#[test]
fn derivation_has_fixed_vectors() {
    assert_eq!(secret().code(), "9Dkn02cqJMfjkjPH2rEzPw");
    let seed: [u8; 32] =
        data_encoding_hex("6513c74a22080d9d52c98154dd53f9f4642838bba4e612e0b664b287eb0fe23d");
    assert_eq!(
        secret().invite_public_key(),
        SigningKey::from_bytes(&seed).verifying_key().to_bytes()
    );
    assert_eq!(format!("{:?}", secret()), "InviteSecret(..)");
}

fn data_encoding_hex(hex: &str) -> [u8; 32] {
    std::array::from_fn(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).expect("hex"))
}

// spec: invite-proof/every-device-checks-the-proof-itself
#[test]
fn an_admins_invite_lets_bob_in() {
    let invited = Lobby::new()
        .check(&proof(), &device("bob", 9))
        .expect("a valid proof");
    assert_eq!(invited.user(), "bob@chat");
    assert_eq!(invited.device_id(), &device("bob", 9).device_id);
    assert_eq!(invited.identity_public_key(), &identity_public("bob@chat"));
}

// spec: invite-proof/the-lobby-names-who-may-invite
#[test]
fn only_admins_and_listed_inviters_count() {
    let by_carol = proof_with(authorize(invite("carol", 3), 3), |_| {});
    let bob = device("bob", 9);
    let mut lobby = Lobby::new();
    assert_eq!(
        lobby.check(&by_carol, &bob),
        Err(ProofError::InviterNotAllowed)
    );
    lobby.inviters = Some(InviterList {
        inviters: ["carol@chat".to_owned()].into(),
        ..Default::default()
    });
    assert!(lobby.check(&by_carol, &bob).is_ok());
    lobby.inviters = None;
    assert_eq!(
        lobby.check(&by_carol, &bob),
        Err(ProofError::InviterNotAllowed)
    );
    assert!(lobby.check(&proof(), &bob).is_ok());
}

// spec: invite-proof/every-device-checks-the-proof-itself
#[test]
fn a_made_up_invite_is_refused() {
    let lobby = Lobby::new();
    let bob = device("bob", 9);
    let forged = proof_with(authorize(invite("akira", 1), 66), |_| {});
    assert_eq!(
        lobby.check(&forged, &bob),
        Err(ProofError::AuthorizationSignature)
    );
    let stranger = proof_with(authorize(invite("eve", 6), 6), |_| {});
    assert_eq!(
        lobby.check(&stranger, &bob),
        Err(ProofError::UnknownInviter)
    );
    let mut borrowed = invite("carol", 3);
    borrowed.inviter = "akira@chat".into();
    let borrowed = proof_with(authorize(borrowed, 3), |_| {});
    assert_eq!(
        lobby.check(&borrowed, &bob),
        Err(ProofError::UnknownInviter)
    );
}

// spec: invite-proof/every-device-checks-the-proof-itself
#[test]
fn an_invite_for_another_lobby_or_lifetime_is_refused() {
    let lobby = Lobby::new();
    let changed = |change: fn(&mut InviteAuthorization)| {
        let mut fields = invite("akira", 1);
        change(&mut fields);
        lobby.check(&proof_with(authorize(fields, 1), |_| {}), &device("bob", 9))
    };
    assert_eq!(
        changed(|i| i.lobby_group_id[0] ^= 1),
        Err(ProofError::OtherLobby)
    );
    assert_eq!(
        changed(|i| i.server_id = "other".into()),
        Err(ProofError::OtherLobby)
    );
    assert_eq!(
        changed(|i| i.invited = "eve@chat".into()),
        Err(ProofError::OtherUser)
    );
    assert_eq!(changed(|i| i.expires_at += 1), Err(ProofError::Lifetime));
    assert_eq!(
        changed(|i| i.expires_at = i.created_at),
        Err(ProofError::Lifetime)
    );
    assert_eq!(changed(|i| i.expires_at = 0), Err(ProofError::Lifetime));
}

// spec: invite-proof/every-device-checks-the-proof-itself
#[test]
fn the_host_cannot_use_bobs_code_without_the_secret() {
    let authorization = authorize(invite("akira", 1), 1);
    let hosts_key = SigningKey::from_bytes(&[66; 32]);
    let fake_bob = device_of("bob", 9, &hosts_key);
    let mut fields = claim_for(&authorization);
    fields.identity_public_key = hosts_key.verifying_key().to_bytes();
    let forged = InviteProof {
        claim: SignedClaim::sign(fields, &InviteSecret::from_bytes([66; 16])),
        authorization,
    };
    assert_eq!(
        Lobby::new().check(&forged, &fake_bob),
        Err(ProofError::ClaimSignature)
    );
}

// spec: invite-proof/every-device-checks-the-proof-itself
#[test]
fn a_claim_moved_to_another_key_device_or_invite_is_refused() {
    let lobby = Lobby::new();
    let other_key = device_of("bob", 9, &SigningKey::from_bytes(&[66; 32]));
    assert_eq!(
        lobby.check(&proof(), &other_key),
        Err(ProofError::OtherIdentityKey)
    );
    assert_eq!(
        lobby.check(&proof(), &device("bob", 10)),
        Err(ProofError::OtherDevice)
    );
    assert_eq!(
        lobby.check(&proof(), &device("eve", 9)),
        Err(ProofError::OtherUser)
    );
    let mut later = invite("akira", 1);
    later.created_at += 1;
    later.expires_at += 1;
    let moved = InviteProof {
        authorization: authorize(later, 1),
        claim: proof().claim,
    };
    assert_eq!(
        lobby.check(&moved, &device("bob", 9)),
        Err(ProofError::OtherInvite)
    );
    let for_eve = proof_with(authorize(invite("akira", 1), 1), |c| {
        c.user = "eve@chat".into()
    });
    assert_eq!(
        lobby.check(&for_eve, &device("bob", 9)),
        Err(ProofError::OtherUser)
    );
}

// spec: invite-proof/every-device-checks-the-proof-itself
#[test]
fn a_user_already_known_under_another_key_is_refused() {
    let old_bob = device_of("bob", 4, &SigningKey::from_bytes(&[44; 32]));
    let bob = device("bob", 9);
    let mut lobby = Lobby::new();
    lobby.members.push(old_bob.clone());
    assert_eq!(lobby.check(&proof(), &bob), Err(ProofError::KeyConflict));
    lobby.members.pop();
    lobby.paused.push(old_bob);
    assert_eq!(lobby.check(&proof(), &bob), Err(ProofError::KeyConflict));
    lobby.paused = vec![device("bob", 4)];
    assert!(lobby.check(&proof(), &bob).is_ok());
}

// spec: invite-proof/every-device-checks-the-proof-itself
#[test]
fn every_changed_byte_is_refused() {
    let lobby = Lobby::new();
    let bob = device("bob", 9);
    let bytes = proof().to_bytes();
    assert!(
        lobby
            .check(&InviteProof::parse(&bytes).unwrap(), &bob)
            .is_ok()
    );
    for at in 0..bytes.len() {
        let mut changed = bytes.clone();
        changed[at] ^= 1;
        let accepted =
            InviteProof::parse(&changed).is_ok_and(|proof| lobby.check(&proof, &bob).is_ok());
        assert!(!accepted, "byte {at}");
    }
}

// spec: invite-proof/every-device-checks-the-proof-itself
#[test]
fn a_proof_has_one_encoding() {
    let bytes = proof().to_bytes();
    assert_eq!(InviteProof::parse(&bytes), Ok(proof()));
    for len in 0..bytes.len() {
        assert!(InviteProof::parse(&bytes[..len]).is_err());
    }
    assert!(InviteProof::parse(&[bytes.as_slice(), b"x"].concat()).is_err());
    assert!(InviteProof::parse(&vec![0; MAX_PROOF_BYTES + 1]).is_err());
}

// spec: invite-proof/every-device-checks-the-proof-itself
#[test]
fn only_the_adding_device_looks_at_its_clock_and_memory() {
    let proof = proof();
    let invited = Lobby::new().check(&proof, &device("bob", 9)).unwrap();
    let bob = identity_public("bob@chat");
    let fine = AdderView {
        now: CREATED + WEEK - 1,
        revoked: false,
        used_for: Some(&bob),
        pinned: Some(&bob),
    };
    let check = |view: AdderView<'_>| check_before_adding(&proof, &invited, &view);
    assert_eq!(check(fine), Ok(()));
    assert_eq!(
        check(AdderView {
            now: CREATED + WEEK,
            ..fine
        }),
        Err(AddRefusal::Expired)
    );
    assert_eq!(
        check(AdderView {
            revoked: true,
            ..fine
        }),
        Err(AddRefusal::Revoked)
    );
    assert_eq!(
        check(AdderView {
            used_for: Some(&[1; 32]),
            ..fine
        }),
        Err(AddRefusal::UsedByAnother)
    );
    assert_eq!(
        check(AdderView {
            pinned: Some(&[1; 32]),
            ..fine
        }),
        Err(AddRefusal::PinnedDifferently)
    );
}

fn by_value(leaf_index: u32, kind: ProposalKind<'_>) -> Proposal<'_> {
    Proposal {
        sender: ProposalSender::Member { leaf_index },
        kind,
    }
}

// spec: group-membership/commit-authority
#[test]
fn a_proof_buys_exactly_one_add() {
    let alice = Committer {
        user: "alice@chat",
        is_admin: false,
        leaf_index: 1,
    };
    let add_bob = by_value(
        1,
        ProposalKind::Add {
            target_user: "bob@chat",
        },
    );
    let add_eve = by_value(
        1,
        ProposalKind::Add {
            target_user: "eve@chat",
        },
    );
    let remove = by_value(
        1,
        ProposalKind::Remove {
            target_user: "carol@chat",
        },
    );
    let mut lobby = Lobby::new();
    let invited = lobby.check(&proof(), &device("bob", 9)).unwrap();
    let check = |proposals: &[Proposal<'_>], invited: Option<&InvitedDevice>| {
        check_lobby_commit_authority(&alice, proposals, invited)
    };
    let refused = |index| {
        Err(CommitAuthorityError {
            index,
            violation: Violation::AddForAnotherUser,
        })
    };
    assert_eq!(check(&[add_bob], Some(&invited)), Ok(()));
    assert_eq!(check(&[add_bob], None), refused(0));
    assert_eq!(check(&[add_eve], Some(&invited)), refused(0));
    assert_eq!(check(&[add_bob, add_bob], Some(&invited)), refused(0));
    assert_eq!(check(&[add_bob, remove], Some(&invited)), refused(0));
    let someone_elses = Proposal {
        sender: ProposalSender::Member { leaf_index: 2 },
        ..add_bob
    };
    assert_eq!(check(&[someone_elses], Some(&invited)), refused(0));

    lobby.inviters = None;
    let before_the_list = lobby.check(&proof(), &device("bob", 9)).unwrap();
    assert_eq!(check(&[add_bob], Some(&before_the_list)), refused(0));
}

// spec: invite-proof/the-lobby-names-who-may-invite
#[test]
fn the_inviter_list_has_one_encoding() {
    let list = InviterList {
        inviters: ["dan@chat".to_owned(), "carol@chat".to_owned()].into(),
        removed: [("bob@chat".to_owned(), 7), ("alice@chat".to_owned(), 9)].into(),
    };
    let data = list.encode();
    assert_eq!(InviterList::parse(&data), Ok(list));
    let empty = InviterList::default();
    assert_eq!(empty.encode(), [0; 4]);
    assert_eq!(InviterList::parse(&[0; 4]), Ok(empty));
    for len in 0..data.len() {
        assert_ne!(
            InviterList::parse(&data[..len]).map(|list| list.encode()),
            Ok(data.clone())
        );
    }
    let entry = |id: &str| [&(id.len() as u32).to_be_bytes()[..], id.as_bytes()].concat();
    let left = |id: &str| [entry(id), vec![0; 8]].concat();
    for bad in [
        Vec::new(),
        vec![0, 0, 0, 1],
        [vec![0, 0, 0, 2], entry("dan@chat"), entry("carol@chat")].concat(),
        [vec![0, 0, 0, 2], entry("dan@chat"), entry("dan@chat")].concat(),
        [vec![0; 4], left("dan@chat"), left("carol@chat")].concat(),
        [vec![0; 4], left("dan@chat"), left("dan@chat")].concat(),
        [vec![0; 4], left("dan@chat"), vec![0]].concat(),
        vec![0xff; 4],
    ] {
        assert!(InviterList::parse(&bad).is_err(), "{bad:?}");
    }
}

// spec: invite-proof/every-device-checks-the-proof-itself
#[test]
fn an_invite_from_before_somebody_left_lets_nobody_in() {
    let mut lobby = Lobby::new();
    let mut left = |at| {
        let mut list = InviterList::default();
        list.remove("bob@chat", at);
        lobby.inviters = Some(list);
        lobby.check(&proof(), &device("bob", 9)).map(|_| ())
    };
    assert_eq!(left(CREATED - 1), Ok(()));
    assert_eq!(left(CREATED), Err(ProofError::RemovedSince));
    assert_eq!(left(CREATED + 1), Err(ProofError::RemovedSince));
}

// spec: invite-proof/the-lobby-names-who-may-invite
#[test]
fn a_removal_is_kept_as_long_as_an_invite_can_live() {
    let mut list = InviterList::default();
    list.remove("bob@chat", CREATED);
    list.remove("bob@chat", CREATED - 5);
    assert!(list.removed_since("bob@chat", CREATED));
    list.forget_old(CREATED + WEEK);
    assert!(list.removed_since("bob@chat", CREATED));
    list.forget_old(CREATED + 2 * WEEK);
    assert_eq!(list, InviterList::default());
}

// spec: invite-proof/safety-numbers-can-be-compared
#[test]
fn a_safety_number_has_a_fixed_vector() {
    let number = SafetyNumber::new("bob@chat", &[7; 32]);
    assert_eq!(
        number.groups().collect::<String>(),
        "501108166096143141292246634161001080848174639106579545833766"
    );
    assert_eq!(number.groups().count(), SAFETY_GROUPS);
    assert!(number.matches_scan(&number.qr_content()));
    let others = [
        SafetyNumber::new("eve@chat", &[7; 32]),
        SafetyNumber::new("bob@chat", &[8; 32]),
    ];
    for other in others {
        assert!(!number.matches_scan(&other.qr_content()));
    }
    assert!(!number.matches_scan(&number.groups().collect::<String>()));
}

// spec: invite-proof/people-without-a-valid-proof-wait-for-the-admin
#[test]
fn typed_groups_must_be_the_picked_ones() {
    let number = SafetyNumber::new("bob@chat", &[7; 32]);
    let picked = PickedGroups::new([11, 0, u32::MAX, 5]);
    let positions = picked.positions();
    assert!(positions.windows(2).all(|pair| pair[0] < pair[1]));
    assert!(positions.iter().all(|&at| at < SAFETY_GROUPS));
    let groups: Vec<&str> = number.groups().collect();
    let typed = positions.map(|at| groups[at].to_owned());
    assert!(number.matches_typed(&picked, &typed));
    for at in 0..typed.len() {
        let mut wrong = typed.clone();
        wrong[at] = "x".into();
        assert!(!number.matches_typed(&picked, &wrong));
    }
}

// spec: invite-verified-identity/paper-invite-is-typeable-and-preserves-pinned-tls
#[test]
fn a_paper_invite_reads_back_and_binds_the_owner() {
    assert_eq!(secret().to_paper(), "AAAQ-EAYE-AUDA-OCAJ-BIFQ-YDIO-B4");
    let typed = secret().to_paper().to_lowercase().replace('-', " ");
    assert!(InviteSecret::from_paper(&typed) == Some(secret()));
    assert!(InviteSecret::from_paper("AAAA").is_none());
    assert!(InviteSecret::from_paper(&format!("{typed}aa")).is_none());

    let printed = paper_fingerprint(&[9; 32], "akira@chat", &[7; 32]);
    assert_eq!(printed, "T26I-YAZH-43JN-BXS4");
    let matches = |pin: [u8; 32], owner: &str, key: [u8; 32]| {
        paper_fingerprint_matches(&pin, owner, &key, &printed.to_lowercase())
    };
    assert!(matches([9; 32], "akira@chat", [7; 32]));
    assert!(!matches([8; 32], "akira@chat", [7; 32]));
    assert!(!matches([9; 32], "eve@chat", [7; 32]));
    assert!(!matches([9; 32], "akira@chat", [6; 32]));
    assert!(!paper_fingerprint_matches(
        &[9; 32],
        "akira@chat",
        &[7; 32],
        ""
    ));
}
