//! hidden-game-groups on the server (change `service-class-referee`, owner
//! decision O9): `GameGroups.CreateGameGroup`, the stored parent link, and a
//! game group's commits decided by its parent's rule.
//!
//! Cast (crate::support::messaging::World): the admin (`akira`), Alice's laptop
//! and Bob's phone in the lobby; Dan, invited but in no group.

use tonic::Code;

use crate::support::harness::authed;
use crate::support::messaging::{GROUP_ID, World, commit_envelope_in, world};
use crate::support::pb::envelope::Kind;
use crate::support::{Check, invite_user, pb, server_external_sender};

const GAME: &[u8] = b"lobby-game-group";

async fn create(
    w: &mut World,
    which: Who,
    group_id: &[u8],
) -> Result<pb::CreateGameGroupResponse, tonic::Status> {
    let server = server_external_sender(&w.conn).await;
    let device = match which {
        Who::Admin => &mut w.admin,
        Who::Alice => &mut w.laptop,
    };
    let request = device.create_game_group(group_id, &server, &["akira@chat"], GROUP_ID);
    w.conn
        .game_groups()
        .create_game_group(authed(device.token(), request))
        .await
        .map(tonic::Response::into_inner)
}

enum Who {
    Admin,
    Alice,
}

// spec: hidden-game-groups/each-chat-has-at-most-one-hidden-game-group
// spec: hidden-game-groups/the-chat-server-sees-which-group-is-a-chats-game-group
#[tokio::test]
async fn a_chat_gets_one_hidden_game_group_from_an_admin_device() {
    let mut w = world().await;
    let refused = create(&mut w, Who::Alice, b"alices-game-grp1").await.err();
    assert_eq!(refused.check("a non-admin").code(), Code::PermissionDenied);

    let created = create(&mut w, Who::Admin, GAME)
        .await
        .check("CreateGameGroup");
    assert!(created.created);
    assert_eq!(created.group_id, GAME);
    let again = create(&mut w, Who::Admin, b"second-game-grp1")
        .await
        .check("CreateGameGroup again");
    assert!(!again.created);
    assert_eq!(
        again.group_id, GAME,
        "the caller reuses the chat's game group"
    );

    let link: (String, Vec<u8>, i64) = w
        .server
        .query(|db| {
            db.query_row(
                "SELECT kind, parent_group_id,
                        (SELECT count(*) FROM mls_groups WHERE parent_group_id IS NOT NULL)
                 FROM mls_groups WHERE group_id = ?1",
                [GAME],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
        })
        .await;
    assert_eq!(link, ("named".into(), GROUP_ID.to_vec(), 1));
}

// spec: hidden-game-groups/a-hidden-game-group-mirrors-its-chat
// spec: group-membership/commit-authority
// spec: hidden-game-groups/hidden-game-group-commit-authority-follows-its-parent
#[tokio::test]
async fn the_parents_admin_adds_a_member_but_never_an_outsider() {
    let mut w = world().await;
    let (dan, dan_device) = invite_user(&w.conn, &w.admin, "dan").await;
    let plenty = protocol::key_directory::KEY_PACKAGES_LOW_WATER_MARK + 1;
    dan_device.upload_game_key_packages(&w.conn, plenty).await;
    w.laptop.upload_game_key_packages(&w.conn, plenty).await;
    create(&mut w, Who::Admin, GAME)
        .await
        .check("CreateGameGroup");

    let fetch = |user: pb::UserId| {
        let keys = w.conn.keys();
        let token = w.admin.token().to_owned();
        async move {
            let mut keys = keys;
            keys.fetch_key_packages(authed(
                &token,
                pb::FetchKeyPackagesRequest {
                    user_id: Some(user),
                    device_ids: vec![],
                    group_id: GAME.to_vec(),
                },
            ))
            .await
            .check("fetch for the game group")
            .into_inner()
            .devices
            .into_iter()
            .map(|d| d.key_package)
            .collect::<Vec<_>>()
        }
    };
    let alice = fetch(w.alice.pb_user_id()).await;
    let dan = fetch(dan.pb_user_id()).await;

    let epoch = w.admin.epoch();
    let (commit, welcome) = w.admin.add(&dan);
    let rejected = w
        .admin_stream
        .rejected(commit_envelope_in(
            GAME,
            epoch,
            commit,
            Some((welcome, &[&dan_device])),
        ))
        .await;
    assert_eq!(
        rejected.reason,
        pb::RejectionReason::PolicyViolation as i32,
        "Dan is not in the lobby"
    );
    w.admin.abort();

    let (commit, welcome) = w.admin.add(&alice);
    w.admin_stream
        .accepted(commit_envelope_in(
            GAME,
            epoch,
            commit,
            Some((welcome, &[&w.laptop])),
        ))
        .await;
    w.admin.confirm();
    let got = w.laptop_stream.envelope().await;
    assert_eq!(got.kind, Kind::Welcome as i32);
    assert_eq!(got.group_id, GAME);
}
